//! El historial completo, con su hilo y archivos reales (tarea 4.2).
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use systempulse_core::collect::{Collector, SampleContext};
use systempulse_core::engine::{Sampler, SamplerConfig, SystemSource};
use systempulse_core::error::CollectError;
use systempulse_core::model::{DiskKind, DiskMetrics, Snapshot};
use systempulse_core::store::{Retention, Store, StoreConfig, StoreOptions, StoreState};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("systempulse-{name}-{}", std::process::id()));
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

fn number(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn integrity(db: &Connection) -> String {
    db.query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap()
}

/// Métricas reales durante ~3 s y cierre ordenado: todas las muestras acaban en
/// la base, también las de la última ventana, y en menos de 1 s.
#[test]
fn real_metrics_are_saved_and_the_last_window_is_flushed_on_close() {
    let dir = TempDir::new("store-real");
    let config = SamplerConfig {
        interval: Duration::from_millis(500),
        ..SamplerConfig::default()
    };
    let sampler = Sampler::spawn(config, SystemSource::new).unwrap();
    let store = Store::spawn(&sampler, StoreConfig::new(dir.db())).unwrap();
    thread::sleep(Duration::from_millis(3200));
    assert_eq!(store.status().state, StoreState::Recording);

    let cycles = sampler.stats().cycles;
    sampler.shutdown();
    let start = Instant::now();
    let status = store.join();
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(1), "tardó {elapsed:?}");
    assert_eq!((status.lost_windows, status.lost_samples), (0, 0));

    let db = Connection::open(dir.db()).unwrap();
    let samples = number(&db, "SELECT sum(n) FROM system_raw");
    assert!(samples >= i64::try_from(cycles).unwrap(), "{samples}");
    assert!(number(&db, "SELECT min(mem_total) FROM system_raw") > 1 << 30);
    assert!(number(&db, "SELECT count(*) FROM disk_raw") > 0);
    assert_eq!(
        number(&db, "SELECT count(*) FROM system_raw WHERE ts % 5000 <> 0"),
        0
    );
}

/// Variable con la que la prueba se lanza a sí misma como proceso hijo.
const CHILD_ENV: &str = "SYSTEMPULSE_TEST_STORE_CHILD";

const STEP_MS: u64 = 150_000;

/// Fuente de prueba: cada muestra avanza 150 s, para llegar a completar horas, y
/// lleva una unidad.
struct FastSource {
    inner: SystemSource,
    n: u64,
}

impl Collector for FastSource {
    type Output = Snapshot;

    fn collect(&mut self, ctx: &SampleContext) -> Result<Snapshot, CollectError> {
        self.n += 1;
        let mut snapshot = self.inner.collect(ctx)?;
        snapshot.ts_ms = self.n * STEP_MS;
        snapshot.networks.clear();
        snapshot.disks = vec![DiskMetrics {
            id: "C:".to_owned(),
            mount_point: "C:\\".to_owned(),
            label: String::new(),
            file_system: String::new(),
            kind: DiskKind::Unknown,
            total_bytes: None,
            available_bytes: None,
            read_bps: None,
            write_bps: None,
        }];
        Ok(snapshot)
    }
}

/// Lo que ejecuta el hijo: escribir sin parar hasta que lo maten.
fn write_forever(path: &Path) {
    // Sigue donde lo dejó la ronda anterior; en la primera no hay tabla.
    let last: Option<i64> = Connection::open(path)
        .unwrap()
        .query_row("SELECT max(ts) FROM system_raw", [], |row| row.get(0))
        .unwrap_or_default();
    let written = u64::try_from(last.unwrap_or_default()).unwrap() / STEP_MS;
    let config = SamplerConfig {
        interval: Duration::from_millis(1),
        ..SamplerConfig::default()
    };
    let sampler = Sampler::spawn(config, move || {
        Ok(FastSource {
            inner: SystemSource::new()?,
            n: written,
        })
    })
    .unwrap();
    let config = StoreConfig {
        batch: Duration::ZERO, // un lote por muestra: casi siempre está escribiendo
        // Sin borrar nada: la prueba compara los agregados con todo lo crudo.
        options: StoreOptions {
            retention: Retention {
                raw: Duration::MAX,
                ..Retention::default()
            },
            ..StoreOptions::default()
        },
        ..StoreConfig::new(path.to_owned())
    };
    let _store = Store::spawn(&sampler, config).unwrap();
    // Si el padre muriera, este proceso no se queda para siempre.
    thread::sleep(Duration::from_secs(30));
}

/// La app termina a la fuerza mientras escribe: la base queda coherente, sin
/// ventanas a medias, y el bloqueo de instancia desaparece con el proceso.
#[test]
fn a_killed_process_leaves_a_consistent_database() {
    if let Some(path) = std::env::var_os(CHILD_ENV) {
        write_forever(Path::new(&path));
        return;
    }
    let dir = TempDir::new("store-kill");
    for round in 1..=3 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_killed_process_leaves_a_consistent_database"])
            .env(CHILD_ENV, dir.db())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_millis(1500));
        child.kill().unwrap();
        child.wait().unwrap();

        let db = Connection::open(dir.db()).unwrap();
        assert_eq!(integrity(&db), "ok", "ronda {round}");
        let system = number(&db, "SELECT count(*) FROM system_raw");
        assert!(system > 0, "ronda {round}: el hijo no llegó a escribir");
        assert_eq!(system, number(&db, "SELECT count(*) FROM disk_raw"));
        // Agregados (4.3): cada muestra anterior a `until_ts` está en ellos una vez.
        for (level, source, target) in [("1m", "raw", "1m"), ("1h", "1m", "1h")] {
            let until = format!("(SELECT until_ts FROM rollup_state WHERE level = '{level}')");
            for table in ["system", "disk"] {
                let aggregated = number(
                    &db,
                    &format!("SELECT ifnull(sum(n), 0) FROM {table}_{target}"),
                );
                let sql =
                    format!("SELECT ifnull(sum(n), 0) FROM {table}_{source} WHERE ts < {until}");
                assert_eq!(
                    aggregated,
                    number(&db, &sql),
                    "ronda {round}, {table}_{target}"
                );
            }
        }
    }

    let db = Connection::open(dir.db()).unwrap();
    assert!(number(&db, "SELECT count(*) FROM system_1h") > 0);
    drop(db);

    let sampler = Sampler::spawn(SamplerConfig::default(), SystemSource::new).unwrap();
    let store = Store::spawn(&sampler, StoreConfig::new(dir.db())).unwrap();
    thread::sleep(Duration::from_millis(1200));
    sampler.shutdown();
    assert_eq!(store.join().state, StoreState::Recording);
}
