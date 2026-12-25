//! El hilo que guarda las métricas (tarea 4.2, D17).
//!
//! [`run`] recibe los snapshots del sampler y se los pasa a [`Writer`], que los
//! agrupa en ventanas y las escribe por lotes. Si algo falla, las ventanas
//! esperan en memoria y se reintenta en el siguiente lote: lo que se pierde se
//! cuenta en [`StoreStatus`] y queda en el log (`docs/PHASE4.md` §5).

use std::collections::VecDeque;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::watch;
use tracing::{debug, error, info, warn};

use super::window::{DiskStats, NetStats, Window, WindowBuilder};
use super::{StoreConfig, StoreOptions, StoreState, StoreStatus, open, retention, rollup};
use crate::collect::unix_millis;
use crate::error::StoreError;
use crate::model::Snapshot;

/// Espera máxima por una base bloqueada al escribir. Es corta porque hay
/// reintento en el siguiente lote, y porque al cerrar la app no se puede esperar.
const WRITE_BUSY_TIMEOUT: Duration = Duration::from_millis(250);

/// Tiempo dedicado a los agregados en cada lote. En marcha sobran unos
/// milisegundos; el límite reparte el trabajo atrasado al arrancar y evita que
/// retrase el cierre.
const ROLLUP_BUDGET: Duration = Duration::from_millis(200);

/// Cada cuánto se aplica la retención, y cuánto puede durar en un lote. Si no
/// termina, sigue en el siguiente.
const CLEAN_INTERVAL: Duration = Duration::from_secs(3600);
const CLEAN_BUDGET: Duration = Duration::from_millis(200);

/// Estado compartido con [`Store`](super::Store), que lo lee.
#[derive(Debug, Default)]
pub(super) struct SharedStatus(Mutex<StoreStatus>);

impl SharedStatus {
    pub fn lock(&self) -> MutexGuard<'_, StoreStatus> {
        // Cada cambio es una asignación o una suma: un pánico no lo deja a medias.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Bucle del hilo. Termina cuando el sampler se detiene (`Closed`), después de
/// guardar lo pendiente, o antes si la base no se puede usar.
///
/// `recent` devuelve el *ring buffer* del sampler, para recuperar lo perdido si
/// este hilo se retrasa más de lo que cabe en el canal. `options` trae los cambios de
/// configuración, que se miran con cada muestra.
pub(super) fn run(
    mut snapshots: broadcast::Receiver<Arc<Snapshot>>,
    recent: impl Fn() -> Vec<Arc<Snapshot>>,
    mut options: watch::Receiver<StoreOptions>,
    mut writer: Writer,
) {
    // Abre ya la base, para que un problema se vea al arrancar.
    if !writer.save(Instant::now()) {
        return;
    }
    let mut last: Option<u64> = None;
    // Tras recuperar del ring, el canal aún contiene muestras ya procesadas:
    // se ignoran hasta la última que se recuperó, incluida.
    let mut skip_until: Option<u64> = None;
    loop {
        match snapshots.blocking_recv() {
            Ok(snapshot) => {
                if let Some(end) = skip_until {
                    if snapshot.ts_ms == end {
                        skip_until = None;
                    }
                    continue;
                }
                last = Some(snapshot.ts_ms);
                if options.has_changed().unwrap_or(false) {
                    writer.apply(*options.borrow_and_update());
                }
                if !writer.push(&snapshot, Instant::now()) {
                    return;
                }
            }
            Err(RecvError::Lagged(missed)) => {
                let ring = recent();
                let seen = ring.iter().rposition(|s| Some(s.ts_ms) == last);
                let unseen = &ring[seen.map_or(0, |index| index + 1)..];
                let lost = if seen.is_some() {
                    0
                } else {
                    // De las que faltan por procesar, unas siguen en el canal y
                    // el resto son las perdidas que se han podido recuperar.
                    let recovered = unseen.len().saturating_sub(snapshots.len());
                    missed.saturating_sub(recovered as u64)
                };
                if lost > 0 {
                    writer.status.lock().lost_samples += lost;
                    warn!(missed, lost, "el historial se retrasó y perdió muestras");
                } else {
                    debug!(missed, "el historial se retrasó: recuperado sin pérdidas");
                }
                for snapshot in unseen {
                    if !writer.push(snapshot, Instant::now()) {
                        return;
                    }
                }
                if let Some(newest) = unseen.last() {
                    last = Some(newest.ts_ms);
                    skip_until = last;
                }
            }
            Err(RecvError::Closed) => break,
        }
    }
    writer.finish();
}

/// Agrupa, guarda por lotes y se recupera de los fallos.
#[derive(Debug)]
pub(super) struct Writer {
    config: StoreConfig,
    status: Arc<SharedStatus>,
    windows: WindowBuilder,
    /// Ventanas completas que aún no están en la base.
    pending: VecDeque<Window>,
    last_attempt: Option<Instant>,
    /// Última vez que terminó la retención.
    last_clean: Option<Instant>,
    /// Ya se apartó una base dañada en esta sesión. Solo se hace una vez, para
    /// no llenar la carpeta de copias si el problema es del disco.
    replaced: bool,
    // Los campos se sueltan en este orden: primero la conexión, después el bloqueo.
    connection: Option<Connection>,
    lock: Option<File>,
}

impl Writer {
    pub fn new(config: StoreConfig, status: Arc<SharedStatus>) -> Self {
        let width_ms = width_ms(&config.options);
        Self {
            config,
            status,
            windows: WindowBuilder::new(width_ms),
            pending: VecDeque::new(),
            last_attempt: None,
            last_clean: None,
            replaced: false,
            connection: None,
            lock: None,
        }
    }

    /// Usa otra ventana y otra retención desde la siguiente muestra. Si cambia la
    /// retención, se aplica ya, sin esperar al lote ni a la hora siguiente.
    fn apply(&mut self, options: StoreOptions) {
        info!(?options, "configuración del historial cambiada");
        self.windows.set_width(width_ms(&options));
        if options.retention != self.config.options.retention {
            self.last_clean = None;
            self.last_attempt = None;
        }
        self.config.options = options;
    }

    /// Añade una muestra y guarda si toca. Devuelve `false` si no tiene sentido
    /// seguir (ver [`Self::save`]).
    fn push(&mut self, snapshot: &Snapshot, now: Instant) -> bool {
        if let Some(window) = self.windows.push(snapshot) {
            self.pending.push_back(window);
            self.drop_oldest();
        }
        let due = self
            .last_attempt
            .is_none_or(|last| now.saturating_duration_since(last) >= self.config.batch);
        if due { self.save(now) } else { true }
    }

    /// Guarda la ventana abierta y las pendientes. Es lo último que hace el hilo.
    fn finish(&mut self) {
        let start = Instant::now();
        self.pending.extend(self.windows.finish());
        self.save(start);
        let lost = self.pending.len() as u64;
        if lost > 0 {
            self.status.lock().lost_windows += lost;
            error!(
                lost,
                "al cerrar quedaron ventanas del historial sin guardar"
            );
        }
        self.pending.clear();
        // Al cerrar la última conexión, SQLite vuelca el WAL en la base.
        self.connection = None;
        let status = self.status.lock();
        info!(
            windows = status.saved_windows,
            conflicts = status.conflicts,
            lost_windows = status.lost_windows,
            lost_samples = status.lost_samples,
            elapsed_ms = start.elapsed().as_millis(),
            "historial cerrado"
        );
    }

    /// Escribe las ventanas pendientes. Si falla, siguen pendientes para el
    /// próximo intento.
    ///
    /// Devuelve `false` solo ante un problema que no se arregla esperando: la
    /// base es de una versión más nueva de la app.
    fn save(&mut self, now: Instant) -> bool {
        self.last_attempt = Some(now);
        let state = match self.try_save() {
            Ok(()) => StoreState::Recording,
            Err(StoreError::InUse) => {
                // La otra instancia ya guarda estas mismas horas.
                self.pending.clear();
                StoreState::OtherInstance
            }
            Err(err @ StoreError::UnsupportedVersion { .. }) => {
                self.pending.clear();
                StoreState::Disabled {
                    reason: err.to_string(),
                }
            }
            Err(err) => StoreState::Failing {
                reason: err.to_string(),
            },
        };
        let go_on = !matches!(state, StoreState::Disabled { .. });
        self.set_state(state);
        go_on
    }

    fn try_save(&mut self) -> Result<(), StoreError> {
        match self.write_pending() {
            Err(err) if is_corrupt(&err) && !self.replaced => {
                warn!(%err, "la base del historial está dañada");
                self.connection = None; // Windows no deja renombrar un archivo abierto.
                let copy = set_aside(&self.config.path)?;
                self.replaced = true;
                warn!(copy = %copy.display(), "base dañada apartada; se crea una nueva");
                self.status.lock().corrupt_copy = Some(copy);
                self.write_pending()
            }
            result => result,
        }
    }

    /// Escribe las ventanas pendientes, pone al día los agregados y, cada hora,
    /// aplica la retención.
    fn write_pending(&mut self) -> Result<(), StoreError> {
        if self.lock.is_none() {
            self.lock = Some(lock_file(&self.config.path)?);
        }
        let connection = match &mut self.connection {
            Some(connection) => connection,
            empty => {
                let connection = open(&self.config.path)?;
                connection.busy_timeout(WRITE_BUSY_TIMEOUT)?;
                empty.insert(connection)
            }
        };
        if !self.pending.is_empty() {
            let conflicts = write_batch(connection, &self.pending)?;
            let written = self.pending.len() as u64;
            self.pending.clear();
            count_saved(&self.status, written, conflicts);
        }
        // Después de guardar y en otras transacciones: un fallo aquí no pierde
        // ventanas, y se reintenta en el siguiente lote.
        let up_to_date = rollup::advance(connection, ROLLUP_BUDGET)?;
        let clean_due = self
            .last_clean
            .is_none_or(|last| last.elapsed() >= CLEAN_INTERVAL);
        // Con agregados atrasados se espera: la retención no podría borrar lo que
        // falta por agregar y habría que repetirla.
        if up_to_date && clean_due {
            let now = int(unix_millis(SystemTime::now()));
            if retention::clean(
                connection,
                &self.config.options.retention,
                now,
                CLEAN_BUDGET,
            )? {
                self.last_clean = Some(Instant::now());
            }
        }
        Ok(())
    }

    /// Descarta las ventanas más antiguas si llevan demasiado sin poder guardarse.
    fn drop_oldest(&mut self) {
        let max = self.config.max_pending();
        if self.pending.len() <= max {
            return;
        }
        let lost = self.pending.len() - max;
        self.pending.drain(..lost);
        let mut status = self.status.lock();
        // Un aviso por episodio, no uno por ventana. El total sale al cerrar.
        if status.lost_windows == 0 {
            error!("historial sin guardar demasiado tiempo: se descarta lo más antiguo");
        }
        status.lost_windows += lost as u64;
    }

    /// Publica el estado y lo registra solo cuando cambia.
    fn set_state(&self, state: StoreState) {
        let mut status = self.status.lock();
        if status.state == state {
            return;
        }
        match &state {
            StoreState::Starting => {}
            StoreState::Recording => info!("guardando el historial"),
            StoreState::OtherInstance => {
                info!("otra instancia de SystemPulse ya guarda el historial");
            }
            StoreState::Failing { reason } => {
                warn!(%reason, "no se pudo guardar el historial; se reintentará");
            }
            StoreState::Disabled { reason } => warn!(%reason, "historial desactivado"),
        }
        status.state = state;
    }
}

fn width_ms(options: &StoreOptions) -> u64 {
    u64::try_from(options.window.as_millis()).unwrap_or(u64::MAX)
}

/// Suma un lote guardado a los contadores.
fn count_saved(status: &SharedStatus, written: u64, conflicts: u64) {
    let mut status = status.lock();
    status.saved_windows += written - conflicts;
    if status.state == StoreState::OtherInstance {
        // Relevo: la otra instancia guardó parte de estas ventanas antes de
        // cerrarse. Es lo esperado, y las demás tapan el hueco del cambio.
        debug!(conflicts, "relevo de la otra instancia");
        return;
    }
    status.conflicts += conflicts;
    drop(status);
    if conflicts > 0 {
        // El reloj retrocedió, o la app se reabrió en la misma ventana.
        warn!(conflicts, "ventanas ya guardadas: se conserva la anterior");
    }
    debug!(written, "lote del historial guardado");
}

/// Toma el bloqueo que permite escribir a una sola instancia de la app.
///
/// Es un archivo aparte que se queda vacío en la carpeta: lo que cuenta es el
/// bloqueo de Windows, que desaparece con el proceso, también si termina mal.
fn lock_file(database: &Path) -> Result<File, StoreError> {
    let path = database.with_extension("lock");
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|source| StoreError::CreateDir {
            path: dir.display().to_string(),
            source,
        })?;
    }
    let error = |source: io::Error| StoreError::File {
        path: path.display().to_string(),
        source,
    };
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(error)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(StoreError::InUse),
        Err(TryLockError::Error(source)) => Err(error(source)),
    }
}

/// `true` si SQLite dice que el archivo está dañado o no es una base.
fn is_corrupt(err: &StoreError) -> bool {
    let (StoreError::Sqlite(source) | StoreError::Migration { source, .. }) = err else {
        return false;
    };
    matches!(
        source.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

/// Renombra la base dañada (y sus archivos `-wal` y `-shm`) a
/// `<nombre>.corrupt-<fecha>`. No borra ni sustituye nada.
fn set_aside(database: &Path) -> Result<PathBuf, StoreError> {
    // La biblioteca estándar no da formato a fechas; SQLite, sí.
    let date: String = Connection::open_in_memory()?.query_row(
        "SELECT strftime('%Y%m%d-%H%M%S', 'now')",
        [],
        |row| row.get(0),
    )?;
    let base = suffixed(database, &format!(".corrupt-{date}"));
    let copy = (0..)
        .map(|n| match n {
            0 => base.clone(),
            n => suffixed(&base, &format!("-{n}")),
        })
        .find(|path| !path.exists())
        .unwrap_or(base);
    // El WAL va primero: si la app muriera a mitad, un WAL viejo junto a una base
    // nueva haría que SQLite mezclara las dos.
    for extra in ["-wal", "-shm", ""] {
        let from = suffixed(database, extra);
        match fs::rename(&from, suffixed(&copy, extra)) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            result => result.map_err(|source| StoreError::File {
                path: from.display().to_string(),
                source,
            })?,
        }
    }
    Ok(copy)
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Guarda las ventanas en una transacción: o todas, o ninguna. Devuelve cuántas
/// ya existían; de esas se conserva la fila anterior.
fn write_batch(
    connection: &mut Connection,
    windows: &VecDeque<Window>,
) -> Result<u64, rusqlite::Error> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut conflicts = 0;
    let mut added = Vec::with_capacity(windows.len());
    for window in windows {
        if insert_system(&transaction, window)? == 0 {
            conflicts += 1;
            continue;
        }
        added.push(int(window.ts));
        for disk in &window.disks {
            insert_disk(&transaction, window.ts, disk)?;
        }
        for network in &window.networks {
            insert_network(&transaction, window.ts, network)?;
        }
    }
    rollup::refresh_late(&transaction, &added)?;
    transaction.commit()?;
    Ok(conflicts)
}

/// SQLite guarda enteros con signo de 64 bits.
fn int(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

// `ON CONFLICT DO NOTHING` y no `INSERT OR IGNORE`: este último callaría también
// los errores de `NOT NULL` y `CHECK`.

fn insert_system(transaction: &Transaction<'_>, window: &Window) -> rusqlite::Result<usize> {
    let s = &window.system;
    transaction
        .prepare_cached(
            "INSERT INTO system_raw (ts, n, cpu_avg, cpu_max, freq_avg,
                mem_used_avg, mem_used_max, mem_total, commit_avg, commit_limit,
                disk_read_avg, disk_read_max, disk_write_avg, disk_write_max,
                net_rx_avg, net_rx_max, net_tx_avg, net_tx_max)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18)
             ON CONFLICT DO NOTHING",
        )?
        .execute(rusqlite::params![
            int(window.ts),
            s.n,
            s.cpu.avg(),
            s.cpu.max(),
            s.freq.avg(),
            s.mem_used.avg(),
            s.mem_used.max().map(|bytes| bytes as i64),
            int(s.mem_total),
            s.commit.avg(),
            int(s.commit_limit),
            s.disk_read.avg(),
            s.disk_read.max(),
            s.disk_write.avg(),
            s.disk_write.max(),
            s.net_rx.avg(),
            s.net_rx.max(),
            s.net_tx.avg(),
            s.net_tx.max(),
        ])
}

fn insert_disk(transaction: &Transaction<'_>, ts: u64, disk: &DiskStats) -> rusqlite::Result<()> {
    let key = [&disk.mount_point, &disk.label];
    let known = transaction
        .prepare_cached("SELECT id FROM disks WHERE mount_point = ?1 AND label = ?2")?
        .query_row(key, |row| row.get::<_, i64>(0))
        .optional()?;
    let id = match known {
        Some(id) => id,
        None => {
            transaction.execute(
                "INSERT INTO disks (mount_point, label) VALUES (?1, ?2)",
                key,
            )?;
            transaction.last_insert_rowid()
        }
    };
    transaction
        .prepare_cached(
            "INSERT INTO disk_raw (disk_id, ts, n, read_avg, read_max, write_avg,
                write_max, used_bytes, total_bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?
        .execute(rusqlite::params![
            id,
            int(ts),
            disk.n,
            disk.read.avg(),
            disk.read.max(),
            disk.write.avg(),
            disk.write.max(),
            disk.used_bytes.map(int),
            disk.total_bytes.map(int),
        ])?;
    Ok(())
}

fn insert_network(
    transaction: &Transaction<'_>,
    ts: u64,
    network: &NetStats,
) -> rusqlite::Result<()> {
    let known = transaction
        .prepare_cached("SELECT id, name FROM interfaces WHERE guid = ?1")?
        .query_row([&network.guid], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .optional()?;
    let id = match known {
        Some((id, name)) => {
            if name != network.name {
                transaction.execute(
                    "UPDATE interfaces SET name = ?1 WHERE id = ?2",
                    rusqlite::params![network.name, id],
                )?;
            }
            id
        }
        None => {
            transaction.execute(
                "INSERT INTO interfaces (guid, name) VALUES (?1, ?2)",
                [&network.guid, &network.name],
            )?;
            transaction.last_insert_rowid()
        }
    };
    transaction
        .prepare_cached(
            "INSERT INTO net_raw (iface_id, ts, n, rx_avg, rx_max, tx_avg, tx_max)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?
        .execute(rusqlite::params![
            id,
            int(ts),
            network.n,
            network.rx.avg(),
            network.rx.max(),
            network.tx.avg(),
            network.tx.max(),
        ])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::test_util::{TempDir, disk, network, snapshot};
    use super::*;

    fn writer(dir: &TempDir) -> Writer {
        Writer::new(StoreConfig::new(dir.db()), Arc::default())
    }

    /// Muestras de 5 s: cada una llena una ventana.
    fn feed(writer: &mut Writer, range: std::ops::Range<u64>) {
        let now = Instant::now();
        writer.last_attempt = Some(now); // sin guardar entre medias
        for i in range {
            assert!(writer.push(&snapshot(i * 5_000, Some(10.0)), now));
        }
    }

    fn count(dir: &TempDir, table: &str) -> i64 {
        Connection::open(dir.db())
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    fn status(writer: &Writer) -> StoreStatus {
        writer.status.lock().clone()
    }

    /// Criterio de la 4.2.
    #[test]
    fn an_hour_of_five_second_samples_makes_720_rows() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        feed(&mut writer, 0..720);
        writer.finish();
        assert_eq!(count(&dir, "system_raw"), 720);
        assert_eq!(status(&writer).saved_windows, 720);
        assert_eq!(status(&writer).lost_windows, 0);
    }

    #[test]
    fn every_column_is_saved_with_its_value() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        let mut sample = snapshot(5_000, Some(25.0));
        sample.cpu.effective_freq_mhz = Some(3_000);
        sample.disks = vec![disk("C:\\", "Windows", Some(100.0))];
        sample.disks[0].write_bps = Some(50.0);
        sample.networks = vec![network("guid-1", "Wi-Fi", Some(7.0))];
        writer.push(&sample, Instant::now());
        // La interfaz cambia de nombre: misma serie, nombre nuevo.
        sample.ts_ms = 10_000;
        sample.networks[0].name = "Casa".to_owned();
        writer.push(&sample, Instant::now());
        writer.finish();

        let db = Connection::open(dir.db()).unwrap();
        let text = |sql: &str| -> String { db.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(
            text(
                "SELECT concat_ws('|', ts, n, cpu_avg, cpu_max, freq_avg, mem_used_avg,
                    mem_used_max, mem_total, commit_avg, commit_limit, disk_read_avg,
                    disk_read_max, disk_write_avg, disk_write_max, net_rx_avg, net_rx_max,
                    ifnull(net_tx_avg, 'null'), ifnull(net_tx_max, 'null'))
                 FROM system_raw WHERE ts = 5000"
            ),
            "5000|1|25.0|25.0|3000.0|6000.0|6000|16000|8000.0|20000|100.0|100.0|50.0|50.0|7.0|7.0|null|null"
        );
        assert_eq!(
            text(
                "SELECT concat_ws('|', mount_point, label, ts, n, read_avg, read_max,
                    write_avg, write_max, used_bytes, total_bytes)
                 FROM disk_raw JOIN disks ON disks.id = disk_id WHERE ts = 5000"
            ),
            "C:\\|Windows|5000|1|100.0|100.0|50.0|50.0|600|1000"
        );
        assert_eq!(
            text(
                "SELECT concat_ws('|', guid, name, count(*), max(rx_avg))
                 FROM net_raw JOIN interfaces ON interfaces.id = iface_id"
            ),
            "guid-1|Casa|2|7.0"
        );
        drop(db);
        assert_eq!(count(&dir, "disks"), 1);
    }

    #[test]
    fn windows_are_written_in_batches() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        let start = Instant::now();
        assert!(writer.save(start));
        for second in 0..30 {
            let now = start + Duration::from_secs(second);
            writer.push(&snapshot(second * 1000, Some(1.0)), now);
        }
        assert_eq!(count(&dir, "system_raw"), 0, "aún no toca");
        writer.push(
            &snapshot(30_000, Some(1.0)),
            start + Duration::from_secs(30),
        );
        assert_eq!(count(&dir, "system_raw"), 6, "el lote de 30 s");
    }

    #[test]
    fn a_full_disk_keeps_the_windows_and_saves_them_later() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        assert!(writer.save(Instant::now()));
        let limit = |writer: &Writer, pages: i64| {
            let connection = writer.connection.as_ref().unwrap();
            connection
                .query_row(&format!("PRAGMA max_page_count = {pages}"), [], |_| Ok(()))
                .unwrap();
        };
        limit(&writer, 1); // SQLite lo sube al tamaño actual: ni una página más.
        feed(&mut writer, 0..301);
        assert!(writer.save(Instant::now()), "se sigue intentando");
        let StoreState::Failing { reason } = status(&writer).state else {
            panic!("{:?}", status(&writer));
        };
        assert!(reason.contains("full"), "{reason}");
        assert_eq!(count(&dir, "system_raw"), 0, "el lote entero se deshizo");
        assert_eq!(writer.pending.len(), 300);

        limit(&writer, 1_000_000);
        assert!(writer.save(Instant::now()));
        assert_eq!(count(&dir, "system_raw"), 300);
        assert_eq!(status(&writer).state, StoreState::Recording);
        assert_eq!(status(&writer).lost_windows, 0);
    }

    #[test]
    fn a_locked_database_is_retried_and_does_not_block_for_long() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        assert!(writer.save(Instant::now()));
        let other = Connection::open(dir.db()).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        feed(&mut writer, 0..11);
        let start = Instant::now();
        assert!(writer.save(start));
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(matches!(status(&writer).state, StoreState::Failing { .. }));

        other.execute_batch("COMMIT").unwrap();
        assert!(writer.save(Instant::now()));
        assert_eq!(count(&dir, "system_raw"), 10);
    }

    #[test]
    fn after_an_hour_without_saving_the_oldest_windows_are_dropped_and_counted() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        assert!(writer.save(Instant::now()));
        feed(&mut writer, 0..731); // 730 ventanas completas y una abierta
        assert_eq!(writer.pending.len(), 720);
        assert_eq!(status(&writer).lost_windows, 10);
        writer.finish();
        let first: i64 = Connection::open(dir.db())
            .unwrap()
            .query_row("SELECT min(ts) FROM system_raw", [], |r| r.get(0))
            .unwrap();
        assert_eq!(first, 50_000);
    }

    #[test]
    fn a_corrupt_database_is_set_aside_and_replaced() {
        let dir = TempDir::new();
        let garbage = b"esto no es una base de datos de SQLite\n".repeat(50);
        fs::write(dir.db(), &garbage).unwrap();
        let mut writer = writer(&dir);
        feed(&mut writer, 0..3);
        writer.finish();
        assert_eq!(count(&dir, "system_raw"), 3);
        let copy = status(&writer).corrupt_copy.expect("ruta de la copia");
        assert!(copy.to_string_lossy().contains("systempulse.db.corrupt-"));
        assert!(fs::read(copy).unwrap() == garbage, "la copia cambió");
    }

    /// La base se daña con la app abierta: no se pierde lo pendiente.
    #[test]
    fn corruption_found_while_writing_is_also_recovered() {
        let dir = TempDir::new();
        let mut first = writer(&dir);
        feed(&mut first, 0..200);
        first.finish();
        drop(first);
        // Se conserva la cabecera (la base abre) y se estropea todo lo demás.
        let mut bytes = fs::read(dir.db()).unwrap();
        bytes[4096..].fill(0xA5);
        fs::write(dir.db(), &bytes).unwrap();

        let mut writer = writer(&dir);
        feed(&mut writer, 200..210);
        writer.finish();
        assert!(status(&writer).corrupt_copy.is_some());
        assert_eq!(count(&dir, "system_raw"), 10);
    }

    #[test]
    fn copies_of_corrupt_databases_are_never_overwritten() {
        let dir = TempDir::new();
        for content in ["uno", "dos", "tres"] {
            fs::write(dir.db(), content).unwrap();
            fs::write(suffixed(&dir.db(), "-wal"), content).unwrap();
            let copy = set_aside(&dir.db()).unwrap();
            assert_eq!(fs::read_to_string(&copy).unwrap(), content);
            let wal = suffixed(&copy, "-wal");
            assert_eq!(fs::read_to_string(wal).unwrap(), content);
        }
        assert_eq!(dir.files().len(), 6, "{:?}", dir.files());
    }

    #[test]
    fn a_newer_database_turns_the_history_off_without_touching_it() {
        let dir = TempDir::new();
        let connection = open(&dir.db()).unwrap();
        connection.pragma_update(None, "user_version", 99).unwrap();
        drop(connection);
        let before = fs::read(dir.db()).unwrap();
        let mut writer = writer(&dir);
        assert!(!writer.save(Instant::now()), "no tiene sentido seguir");
        assert!(matches!(status(&writer).state, StoreState::Disabled { .. }));
        assert!(fs::read(dir.db()).unwrap() == before, "la base cambió");
        assert!(status(&writer).corrupt_copy.is_none());
    }

    #[test]
    fn only_one_instance_writes_and_the_other_takes_over_when_it_closes() {
        let dir = TempDir::new();
        let mut first = writer(&dir);
        let mut second = writer(&dir);
        feed(&mut first, 0..3);
        assert!(first.save(Instant::now()));
        feed(&mut second, 0..3);
        assert!(second.save(Instant::now()));
        assert_eq!(status(&second).state, StoreState::OtherInstance);

        // Las dos ven las mismas ventanas hasta que la primera se cierra.
        feed(&mut first, 3..6);
        feed(&mut second, 3..8);
        first.finish();
        drop(first);
        second.finish();
        assert_eq!(status(&second).state, StoreState::Recording);
        assert_eq!(status(&second).lost_windows, 0);
        assert_eq!(status(&second).conflicts, 0, "el solape es normal");
        assert_eq!(count(&dir, "system_raw"), 8, "sin hueco en el relevo");
    }

    #[test]
    fn a_clock_that_goes_back_keeps_the_existing_rows() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        feed(&mut writer, 100..110);
        let now = Instant::now();
        // Una hora distinta para las mismas ventanas, y otras nuevas.
        for i in 95..105 {
            writer.push(&snapshot(i * 5_000, Some(99.0)), now);
        }
        writer.finish();
        assert_eq!(count(&dir, "system_raw"), 15);
        assert_eq!(status(&writer).conflicts, 5);
        let kept: f64 = Connection::open(dir.db())
            .unwrap()
            .query_row(
                "SELECT cpu_avg FROM system_raw WHERE ts = 500000",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!((kept - 10.0).abs() < f64::EPSILON, "{kept}");
    }

    fn rows(dir: &TempDir, sql: &str) -> Vec<(i64, i64, f64)> {
        let db = Connection::open(dir.db()).unwrap();
        let mut statement = db.prepare(sql).unwrap();
        let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)));
        rows.unwrap().map(Result::unwrap).collect()
    }

    /// Los agregados se calculan lote a lote, también tras reiniciar en mitad de
    /// un minuto, y el que está en curso espera a completarse.
    #[test]
    fn minutes_and_hours_are_aggregated_as_they_complete() {
        let dir = TempDir::new();
        let mut first = writer(&dir);
        let start = Instant::now();
        // 1 h y 30 s de muestras de 5 s, un lote cada 30 s, desde las 00:59:00.
        let sample = |i: u64| snapshot(3_540_000 + i * 5_000, Some((i % 12) as f32));
        for i in 0..726 {
            first.push(&sample(i), start + Duration::from_secs(i * 5));
        }
        first.finish();
        drop(first);
        let minutes = "SELECT ts, n, cpu_avg FROM system_1m ORDER BY ts";
        assert_eq!(rows(&dir, minutes).len(), 60);
        let hours = "SELECT ts, n, cpu_avg FROM system_1h ORDER BY ts";
        assert_eq!(rows(&dir, hours), [(0, 12, 5.5)], "la 01:00 sigue abierta");

        let mut second = writer(&dir);
        for i in 726..750 {
            second.push(&sample(i), start + Duration::from_secs(i * 5));
        }
        second.finish();
        let saved = rows(&dir, minutes);
        assert_eq!(saved.len(), 62);
        for (i, row) in (0..).zip(saved) {
            assert_eq!(row, (3_540_000 + i * 60_000, 12, 5.5));
        }
        let expected = [(0, 12, 5.5), (3_600_000, 720, 5.5)];
        assert_eq!(rows(&dir, hours), expected);
    }

    /// Ventanas que llegan a un minuto ya agregado porque el reloj retrocedió.
    #[test]
    fn windows_added_to_an_aggregated_hour_update_it() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        let now = Instant::now();
        // Falta la segunda mitad del primer minuto; después, dos horas más tarde.
        feed(&mut writer, 0..6);
        feed(&mut writer, 1_440..1_442);
        assert!(writer.save(now));
        let minute = "SELECT ts, n, cpu_avg FROM system_1m WHERE ts = 0";
        let hour = "SELECT ts, n, cpu_avg FROM system_1h WHERE ts = 0";
        assert_eq!(rows(&dir, minute), [(0, 6, 10.0)]);
        assert_eq!(rows(&dir, hour), [(0, 6, 10.0)]);

        for i in 6..13 {
            writer.push(&snapshot(i * 5_000, Some(40.0)), now);
        }
        assert!(writer.save(now));
        assert_eq!(rows(&dir, minute), [(0, 12, 25.0)]);
        assert_eq!(rows(&dir, hour), [(0, 12, 25.0)]);
        assert_eq!(status(&writer).state, StoreState::Recording);
    }

    /// La retención se aplica al arrancar, sobre lo que dejó otra sesión, y no se
    /// repite en cada lote.
    #[test]
    fn retention_runs_at_startup_and_then_waits() {
        let dir = TempDir::new();
        let mut first = writer(&dir);
        // Dos días y medio, con una ventana cada 5 minutos.
        first.config.options.retention.raw = Duration::from_secs(100 * 24 * 3600);
        for i in 0..720 {
            let now = Instant::now();
            first.push(&snapshot(i * 300_000, Some(10.0)), now);
        }
        first.finish();
        drop(first);
        assert_eq!(count(&dir, "system_raw"), 720);

        let mut second = writer(&dir);
        assert!(second.save(Instant::now()));
        // 60 h de datos: quedan las últimas 48 y la ventana que cierra la cuenta.
        assert_eq!(count(&dir, "system_raw"), 577);
        assert_eq!(count(&dir, "system_1m"), 719, "los minutos se conservan");

        second.config.options.retention.raw = Duration::from_secs(24 * 3600);
        assert!(second.save(Instant::now()));
        assert_eq!(count(&dir, "system_raw"), 577, "hasta dentro de una hora");
        assert_eq!(status(&second).state, StoreState::Recording);
    }

    /// Criterio de la 4.7: reducir la retención borra al momento; cambiar solo la
    /// ventana, no.
    #[test]
    fn a_shorter_retention_is_applied_with_the_next_sample() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        let now = Instant::now();
        // Dos días, con una ventana cada 5 minutos.
        for i in 0..576 {
            writer.push(&snapshot(i * 300_000, Some(10.0)), now);
        }
        assert!(writer.save(now));
        assert_eq!(count(&dir, "system_raw"), 575);

        let mut options = writer.config.options;
        options.window = Duration::from_secs(60);
        writer.apply(options);
        writer.push(&snapshot(576 * 300_000, Some(10.0)), now);
        assert_eq!(count(&dir, "system_raw"), 575, "aún no toca guardar");

        options.retention.raw = Duration::from_secs(24 * 3600);
        writer.apply(options);
        writer.push(&snapshot(577 * 300_000, Some(10.0)), now);
        // Las últimas 24 h: 288 intervalos y la ventana que cierra la cuenta.
        assert_eq!(count(&dir, "system_raw"), 289);
        assert_eq!(count(&dir, "system_1m"), 576, "los minutos se conservan");
    }

    /// Un fallo al agregar no pierde las ventanas ni las cuenta dos veces.
    #[test]
    fn a_failed_rollup_is_retried_without_losing_windows() {
        let dir = TempDir::new();
        let mut writer = writer(&dir);
        assert!(writer.save(Instant::now()));
        let run = |writer: &Writer, sql: &str| {
            let connection = writer.connection.as_ref().unwrap();
            connection.execute_batch(sql).unwrap();
        };
        run(
            &writer,
            "CREATE TEMP TRIGGER cut BEFORE INSERT ON system_1m
             BEGIN SELECT RAISE(ABORT, 'corte'); END;",
        );
        feed(&mut writer, 0..14);
        assert!(writer.save(Instant::now()));
        assert!(matches!(status(&writer).state, StoreState::Failing { .. }));
        assert_eq!(count(&dir, "system_raw"), 13);
        assert_eq!(count(&dir, "system_1m"), 0);

        run(&writer, "DROP TRIGGER cut");
        assert!(writer.save(Instant::now()));
        assert_eq!(status(&writer).state, StoreState::Recording);
        assert_eq!(count(&dir, "system_1m"), 1);
        assert_eq!(
            (status(&writer).saved_windows, status(&writer).conflicts),
            (13, 0)
        );
    }

    /// Ejecuta el bucle con `sent` muestras ya enviadas a un canal de 16 y un
    /// ring que conserva las últimas `ring`.
    fn run_late(dir: &TempDir, sent: u64, ring: usize) -> StoreStatus {
        let (tx, rx) = broadcast::channel(16);
        let samples: Vec<_> = (0..sent)
            .map(|i| Arc::new(snapshot(i * 5_000, Some(10.0))))
            .collect();
        for sample in &samples {
            tx.send(Arc::clone(sample)).unwrap();
        }
        drop(tx);
        let kept = samples[samples.len() - ring..].to_vec();
        let writer = writer(dir);
        let status = Arc::clone(&writer.status);
        let (_options, changes) = watch::channel(StoreOptions::default());
        run(rx, || kept.clone(), changes, writer);
        status.lock().clone()
    }

    #[test]
    fn a_late_writer_recovers_from_the_ring_without_duplicates() {
        let dir = TempDir::new();
        let status = run_late(&dir, 100, 100);
        assert_eq!(count(&dir, "system_raw"), 100);
        assert_eq!((status.lost_samples, status.conflicts), (0, 0));
    }

    #[test]
    fn samples_that_left_the_ring_are_counted_as_lost() {
        let dir = TempDir::new();
        let status = run_late(&dir, 100, 40);
        assert_eq!(count(&dir, "system_raw"), 40);
        assert_eq!((status.lost_samples, status.conflicts), (60, 0));
    }
}
