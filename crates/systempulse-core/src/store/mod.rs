//! Historial de métricas en SQLite (Fase 4, ADR 0008).
//!
//! De momento solo abre la base y deja su esquema al día (tarea 4.1). El hilo
//! escritor, los agregados y las consultas llegan en las tareas siguientes
//! (`docs/PHASE4.md` §8). El esquema se describe en `docs/DATABASE.md`.

mod schema;

use std::fs;
use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::error::StoreError;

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
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// Carpeta temporal propia de cada prueba; se borra al soltarla.
    ///
    /// Estas pruebas usan archivos y no `:memory:`: WAL, los bloqueos y reabrir
    /// la base no existen en memoria.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "systempulse-store-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn db(&self) -> PathBuf {
            self.0.join("systempulse.db")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn pragma<T: rusqlite::types::FromSql>(connection: &Connection, name: &str) -> T {
        connection
            .pragma_query_value(None, name, |row| row.get(0))
            .unwrap()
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
