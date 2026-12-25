//! Historial de métricas en SQLite (Fase 4, ADR 0008).
//!
//! [`Store`] guarda en su propio hilo lo que publica el sampler (tarea 4.2): lo
//! agrupa en ventanas (5 s por defecto), escribe un lote cada 30 s y calcula los agregados de
//! 1 minuto y 1 hora (tarea 4.3). Cada hora borra lo que supera la [`Retention`]
//! (tarea 4.4). Si el historial falla, la app sigue funcionando en tiempo real y
//! [`Store::status`] dice por qué. La ventana y la retención se cambian en caliente con
//! [`Store::configure`] (tarea 4.7).
//!
//! [`history`] lee un tramo con su propia conexión (tarea 4.5). El esquema se describe en `docs/DATABASE.md`.

mod query;
mod retention;
mod rollup;
mod schema;
#[cfg(test)]
mod test_util;
mod window;
mod writer;

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rusqlite::Connection;
use serde::Serialize;
use tokio::sync::watch;
use tracing::error;
use ts_rs::TS;

use crate::engine::Sampler;
use crate::error::StoreError;
pub use query::{HistoryQuery, history};
use writer::{SharedStatus, Writer};

/// Duración de una ventana del nivel crudo por defecto (ADR 0006).
pub const DEFAULT_WINDOW: Duration = Duration::from_secs(5);
/// Cada cuánto se escribe un lote por defecto (`docs/PHASE4.md` §3).
pub const DEFAULT_BATCH: Duration = Duration::from_secs(30);
/// Cuánto se conserva en memoria lo que no se puede guardar.
const MAX_PENDING: Duration = Duration::from_secs(3600);

/// Cuánto tiempo se conserva cada nivel. Por defecto, 48 horas, 30 días y 365 días
/// (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    /// Ventanas crudas.
    pub raw: Duration,
    /// Agregados de 1 minuto.
    pub minute: Duration,
    /// Agregados de 1 hora.
    pub hour: Duration,
}

impl Default for Retention {
    fn default() -> Self {
        const DAY: u64 = 24 * 3600;
        Self {
            raw: Duration::from_secs(2 * DAY),
            minute: Duration::from_secs(30 * DAY),
            hour: Duration::from_secs(365 * DAY),
        }
    }
}

/// Lo que se puede cambiar con el historial en marcha (tarea 4.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreOptions {
    /// Duración de cada ventana. Debe dividir un minuto.
    pub window: Duration,
    /// Cuánto se conserva.
    pub retention: Retention,
}

impl Default for StoreOptions {
    fn default() -> Self {
        Self {
            window: DEFAULT_WINDOW,
            retention: Retention::default(),
        }
    }
}

/// Configuración del [`Store`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    /// Archivo de la base de datos.
    pub path: PathBuf,
    /// Tiempo entre lotes.
    pub batch: Duration,
    /// Valores iniciales de lo que se puede cambiar en marcha.
    pub options: StoreOptions,
}

impl StoreConfig {
    /// Los valores por defecto sobre la base de `path`.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            batch: DEFAULT_BATCH,
            options: StoreOptions::default(),
        }
    }

    /// Ventanas que caben en [`MAX_PENDING`].
    fn max_pending(&self) -> usize {
        let windows = MAX_PENDING.as_millis() / self.options.window.as_millis().max(1);
        usize::try_from(windows).unwrap_or(usize::MAX).max(1)
    }
}

/// Qué está haciendo el historial. En JSON, `kind` dice la variante.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum StoreState {
    /// Aún no ha abierto la base.
    #[default]
    Starting,
    /// Guardando con normalidad.
    Recording,
    /// Otra instancia de la app ya lo guarda. Si se cierra, esta toma el relevo.
    OtherInstance,
    /// El último intento falló. Los datos esperan en memoria y se reintenta.
    Failing { reason: String },
    /// No se guardará nada en esta sesión.
    Disabled { reason: String },
}

/// Estado y contadores del historial. Nada se pierde sin quedar aquí.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StoreStatus {
    pub state: StoreState,
    /// Ventanas guardadas en esta sesión.
    pub saved_windows: u64,
    /// Ventanas descartadas porque ya había otra a la misma hora.
    pub conflicts: u64,
    /// Ventanas perdidas por no poder guardarlas a tiempo.
    pub lost_windows: u64,
    /// Snapshots perdidos por un retraso mayor que el *ring buffer*.
    pub lost_samples: u64,
    /// Dónde quedó la base anterior, si estaba dañada y se sustituyó.
    pub corrupt_copy: Option<PathBuf>,
}

/// El historial en marcha: un hilo dueño de la base de datos.
///
/// Termina solo cuando se apaga el [`Sampler`], porque se cierra el canal del que
/// lee. Orden de apagado: [`Sampler::shutdown`] y después [`Store::join`].
#[derive(Debug)]
pub struct Store {
    status: Arc<SharedStatus>,
    options: watch::Sender<StoreOptions>,
    thread: JoinHandle<()>,
}

impl Store {
    /// Arranca el hilo. La base se abre dentro de él, así que esta función no
    /// espera al disco; un problema al abrirla se ve en [`Store::status`].
    ///
    /// # Errors
    ///
    /// [`StoreError::Thread`] si no se puede crear el hilo.
    pub fn spawn(sampler: &Sampler, config: StoreConfig) -> Result<Self, StoreError> {
        let status = Arc::new(SharedStatus::default());
        let (options, changes) = watch::channel(config.options);
        let writer = Writer::new(config, Arc::clone(&status));
        let snapshots = sampler.subscribe();
        let ring = sampler.recent_handle();
        let thread = thread::Builder::new()
            .name("systempulse-store".to_owned())
            .spawn(move || writer::run(snapshots, || ring.to_vec(), changes, writer))
            .map_err(StoreError::Thread)?;
        Ok(Self {
            status,
            options,
            thread,
        })
    }

    /// Cambia la ventana y la retención sin reiniciar el hilo. Se aplican con la
    /// siguiente muestra. **Reducir la retención borra** lo que deje de caber.
    ///
    /// Devuelve `false` si ya eran esas.
    pub fn configure(&self, options: StoreOptions) -> bool {
        self.options.send_if_modified(|current| {
            let changed = *current != options;
            *current = options;
            changed
        })
    }

    #[must_use]
    pub fn status(&self) -> StoreStatus {
        self.status.lock().clone()
    }

    /// Espera a que el hilo guarde lo pendiente y devuelve el estado final.
    ///
    /// Hay que apagar antes el sampler: si no, esperaría para siempre.
    pub fn join(self) -> StoreStatus {
        if self.thread.join().is_err() {
            error!("el hilo del historial terminó con un pánico");
        }
        self.status.lock().clone()
    }
}

/// Lo que ocupa en disco la base de `path`, con su WAL. Si aún no existe, 0.
///
/// # Errors
///
/// El error de Windows si no se puede leer el tamaño.
pub fn disk_usage(path: &Path) -> io::Result<u64> {
    let mut wal = OsString::from(path);
    wal.push("-wal");
    [path, Path::new(&wal)]
        .into_iter()
        .map(|file| match fs::metadata(file) {
            Ok(metadata) => Ok(metadata.len()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(0),
            Err(err) => Err(err),
        })
        .sum()
}

/// Cuánto espera una operación si otra conexión tiene la base bloqueada.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Abre la base de `path` para leer y escribir, y aplica las migraciones que
/// falten. Crea la carpeta y el archivo si no existen.
///
/// # Errors
///
/// - [`StoreError::CreateDir`] si no se puede crear la carpeta.
/// - [`StoreError::UnsupportedVersion`] si la base es de una versión más nueva
///   de la app. En ese caso no se modifica.
/// - [`StoreError::Migration`] si falla una migración; sus cambios se deshacen.
/// - [`StoreError::Sqlite`] ante otro error, como un archivo que no es una base.
pub fn open(path: &Path) -> Result<Connection, StoreError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|source| StoreError::CreateDir {
            path: dir.display().to_string(),
            source,
        })?;
    }
    let mut connection = Connection::open(path)?;
    connection.busy_timeout(BUSY_TIMEOUT)?;
    // Antes de configurar nada: cambiar el modo de journal ya escribe en el archivo.
    schema::check_version(&connection)?;
    configure(&connection)?;
    schema::migrate(&mut connection)?;
    Ok(connection)
}

/// Configuración de SQLite (`docs/DATABASE.md`).
///
/// El orden importa: `auto_vacuum` solo tiene efecto en una base sin nada
/// escrito, y activar WAL ya escribe la primera página.
fn configure(connection: &Connection) -> Result<(), StoreError> {
    connection.execute_batch(
        "PRAGMA auto_vacuum = INCREMENTAL;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -512;",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::test_util::TempDir;
    use super::*;

    fn pragma<T: rusqlite::types::FromSql>(connection: &Connection, name: &str) -> T {
        connection
            .pragma_query_value(None, name, |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn disk_usage_adds_the_database_and_its_wal() {
        let dir = TempDir::new();
        assert_eq!(disk_usage(&dir.db()).unwrap(), 0, "aún no existe");
        fs::write(dir.db(), [0; 100]).unwrap();
        fs::write(dir.0.join("systempulse.db-wal"), [0; 23]).unwrap();
        fs::write(dir.0.join("systempulse.lock"), [0; 5]).unwrap();
        assert_eq!(disk_usage(&dir.db()).unwrap(), 123);
    }

    fn insert_sample(connection: &Connection, ts: i64) {
        connection
            .execute(
                "INSERT INTO system_raw (ts, n, cpu_avg, cpu_max) VALUES (?1, 5, 20.0, 100.0)",
                [ts],
            )
            .unwrap();
    }

    #[test]
    fn a_new_database_is_created_with_its_folder_and_configuration() {
        let dir = TempDir::new();
        let path = dir.0.join("nueva").join("systempulse.db");
        let connection = open(&path).unwrap();
        assert!(path.exists());
        assert_eq!(pragma::<String>(&connection, "journal_mode"), "wal");
        assert_eq!(pragma::<i64>(&connection, "auto_vacuum"), 2, "incremental");
        assert_eq!(pragma::<i64>(&connection, "synchronous"), 1, "normal");
        assert_eq!(pragma::<i64>(&connection, "foreign_keys"), 1);
        assert_eq!(pragma::<i64>(&connection, "temp_store"), 2, "memoria");
        assert_eq!(pragma::<i64>(&connection, "cache_size"), -512);
        assert_eq!(pragma::<String>(&connection, "integrity_check"), "ok");
    }

    #[test]
    fn reopening_keeps_the_data_and_the_version() {
        let dir = TempDir::new();
        let connection = open(&dir.db()).unwrap();
        let version: i64 = pragma(&connection, "user_version");
        insert_sample(&connection, 5_000);
        drop(connection);

        let connection = open(&dir.db()).unwrap();
        assert_eq!(pragma::<i64>(&connection, "user_version"), version);
        assert_eq!(pragma::<i64>(&connection, "auto_vacuum"), 2);
        let max: f64 = connection
            .query_row("SELECT cpu_max FROM system_raw WHERE ts = 5000", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!((max - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_newer_database_is_rejected_without_touching_it() {
        let dir = TempDir::new();
        let connection = open(&dir.db()).unwrap();
        insert_sample(&connection, 5_000);
        connection.pragma_update(None, "user_version", 99).unwrap();
        drop(connection);
        let before = fs::read(dir.db()).unwrap();

        let err = open(&dir.db()).unwrap_err();
        assert!(
            matches!(err, StoreError::UnsupportedVersion { found: 99, .. }),
            "{err}"
        );
        assert!(fs::read(dir.db()).unwrap() == before, "la base cambió");
    }

    #[test]
    fn a_file_that_is_not_a_database_is_an_error_and_is_left_alone() {
        let dir = TempDir::new();
        let content = b"esto no es una base de datos de SQLite\n".repeat(50);
        fs::write(dir.db(), &content).unwrap();
        let err = open(&dir.db()).unwrap_err();
        assert!(matches!(err, StoreError::Sqlite(_)), "{err}");
        assert!(fs::read(dir.db()).unwrap() == content, "el archivo cambió");
    }

    /// Dos instancias de la app que arrancan a la vez sobre una base nueva.
    #[test]
    fn opening_at_the_same_time_migrates_once() {
        let dir = TempDir::new();
        let path = dir.db();
        let barrier = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        open(&path).map(drop)
                    })
                })
                .collect();
            for handle in handles {
                handle.join().unwrap().unwrap();
            }
        });
        let connection = open(&path).unwrap();
        assert_eq!(pragma::<String>(&connection, "integrity_check"), "ok");
    }
}
