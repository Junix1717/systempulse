//! Lectura del historial (tarea 4.5, `docs/PHASE4.md` §6).
//!
//! Cada consulta abre su conexión de **solo lectura** y la cierra al terminar: con
//! WAL no bloquea al hilo que escribe, y así no retiene su caché. Las filas llegan
//! ordenadas por `ts` y se agrupan en Rust, más rápido y con menos memoria que un
//! `GROUP BY` (medido en `docs/DATABASE.md`).

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, params};

use super::{rollup::percentile_95, schema};
use crate::error::StoreError;
use crate::model::{
    History, HistoryDisk, HistoryLevel, HistoryNetwork, HistoryRange, HistorySeries, HistoryStats,
};

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;

/// Paso más fino del rango de 1 h: 720 puntos.
const MIN_RAW_STEP_MS: i64 = 5_000;

/// Duraciones de ventana mayores que ese paso (`config::STORE_INTERVALS_MS`).
const LONG_WINDOWS_MS: [i64; 3] = [15_000, 30_000, 60_000];

/// Cuánto se lee como máximo por adelantado (ver [`read_ahead`]).
const READ_AHEAD_BYTES: u64 = 128 * 1024 * 1024;

/// Lo que se pide al historial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryQuery {
    pub range: HistoryRange,
    /// Una unidad ([`HistoryDisk::id`]), o `None` para el total.
    pub disk: Option<i64>,
    /// Una interfaz ([`HistoryNetwork::id`]), o `None` para el total.
    pub network: Option<i64>,
}

/// Rejilla de un rango: `[start, start + step·points)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Grid {
    level: HistoryLevel,
    start: i64,
    step: i64,
    points: usize,
}

impl Grid {
    /// Solo entran intervalos ya terminados: el que está en curso saldría siempre
    /// a medias o vacío.
    fn new(range: HistoryRange, window_ms: i64, now_ms: i64) -> Self {
        let (level, length, step) = match range {
            HistoryRange::Hour => (HistoryLevel::Raw, HOUR_MS, window_ms.max(MIN_RAW_STEP_MS)),
            HistoryRange::Day => (HistoryLevel::Minute, DAY_MS, MINUTE_MS),
            HistoryRange::Week => (HistoryLevel::Minute, 7 * DAY_MS, 10 * MINUTE_MS),
            HistoryRange::Month => (HistoryLevel::Hour, 30 * DAY_MS, HOUR_MS),
        };
        let end = now_ms - now_ms.rem_euclid(step);
        let points = length / step;
        Self {
            level,
            start: end - points * step,
            step,
            points: usize::try_from(points).unwrap_or(0),
        }
    }

    fn end(&self) -> i64 {
        self.start + self.step * i64::try_from(self.points).unwrap_or(0)
    }

    fn index(&self, ts: i64) -> Option<usize> {
        let index = usize::try_from((ts - self.start).div_euclid(self.step)).ok()?;
        (index < self.points).then_some(index)
    }
}

fn suffix(level: HistoryLevel) -> &'static str {
    match level {
        HistoryLevel::Raw => "raw",
        HistoryLevel::Minute => "1m",
        HistoryLevel::Hour => "1h",
    }
}

/// Lee el historial de la base de `path`.
///
/// `window` es la duración actual de las ventanas crudas (las guardadas pueden tener
/// otra, si se cambió en la última hora) y `now_ms`, la hora actual. Si la
/// base aún no existe o está sin crear del todo, el resultado sale vacío: todo son
/// huecos.
///
/// # Errors
///
/// - [`StoreError::UnsupportedVersion`] si la base es de una versión más nueva.
/// - [`StoreError::Sqlite`] si no se puede leer.
pub fn history(
    path: &Path,
    query: &HistoryQuery,
    window: Duration,
    now_ms: u64,
) -> Result<History, StoreError> {
    let window_ms = i64::try_from(window.as_millis()).unwrap_or(i64::MAX);
    let now_ms = i64::try_from(now_ms).unwrap_or(i64::MAX);
    let grid = Grid::new(query.range, window_ms, now_ms);
    if !path.exists() {
        return Ok(empty(query.range, &grid));
    }
    if matches!(query.range, HistoryRange::Week | HistoryRange::Month) {
        // Solo es una ayuda: si falla, la consulta funciona igual.
        if let Err(err) = read_ahead(path) {
            tracing::debug!(%err, "sin lectura anticipada del historial");
        }
    }
    let mut connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.busy_timeout(Duration::from_secs(1))?;
    connection.execute_batch("PRAGMA cache_size = -512;")?;
    if !schema::is_current(&connection)? {
        return Ok(empty(query.range, &grid));
    }
    // Una sola transacción: todas las lecturas ven la base en el mismo instante,
    // aunque el escritor guarde un lote entre medias.
    let transaction = connection.transaction()?;
    let grid = match query.range {
        HistoryRange::Hour => {
            let stored_ms = widest_window(&transaction, &grid)?;
            Grid::new(query.range, window_ms.max(stored_ms), now_ms)
        }
        _ => grid,
    };
    Ok(read(&transaction, query, &grid)?)
}

/// La mayor duración de las ventanas guardadas en el tramo, o 0 si son finas.
///
/// Tras pasar de 60 a 5 s, la última hora mezcla las dos. Con el paso más corto, las
/// filas de 60 s dejarían 11 huecos falsos cada una. La duración no se guarda, pero se
/// nota: tres filas seguidas separadas exactamente por una de las duraciones largas.
/// Dos huecos reales e iguales seguidos también lo parecerían; solo costaría un
/// gráfico más grueso durante una hora.
fn widest_window(connection: &Connection, grid: &Grid) -> Result<i64, rusqlite::Error> {
    let mut statement =
        connection.prepare("SELECT ts FROM system_raw WHERE ts >= ?1 AND ts < ?2 ORDER BY ts")?;
    let mut rows = statement.query([grid.start, grid.end()])?;
    let (mut last, mut last_gap, mut widest) = (None, 0, 0);
    while let Some(row) = rows.next()? {
        let ts: i64 = row.get(0)?;
        let gap = last.map_or(0, |last| ts - last);
        if gap == last_gap && LONG_WINDOWS_MS.contains(&gap) {
            widest = widest.max(gap);
        }
        (last, last_gap) = (Some(ts), gap);
    }
    Ok(widest)
}

/// Lee el archivo de corrido para que Windows lo deje en su caché.
///
/// Los rangos largos necesitan miles de páginas de 4 KB repartidas por todo el
/// archivo, porque las tablas crecen a la vez. Con el disco en frío, pedirlas una a
/// una cuesta cientos de milisegundos; leer unos 30 MB seguidos, unas decenas.
fn read_ahead(path: &Path) -> io::Result<()> {
    let mut file = File::open(path)?.take(READ_AHEAD_BYTES);
    let mut buffer = vec![0; 256 * 1024];
    while file.read(&mut buffer)? > 0 {}
    Ok(())
}

fn read(
    connection: &Connection,
    query: &HistoryQuery,
    grid: &Grid,
) -> Result<History, rusqlite::Error> {
    let stats_level = stats_level(connection, grid)?;
    let series = |table: Table, metrics: &[&str]| {
        let mut all: Vec<_> = metrics.iter().map(|_| Accumulator::new(grid)).collect();
        for level in [grid.level, stats_level] {
            let (cells, stats) = (level == grid.level, level == stats_level);
            table.scan(connection, level, grid, metrics, |row| {
                let index = grid.index(row.ts).filter(|_| cells);
                all[row.metric].add(index, stats, row.n, row.avg, row.max);
            })?;
            if stats_level == grid.level {
                break;
            }
        }
        Ok::<_, rusqlite::Error>(all.into_iter().map(|a| a.finish(grid)))
    };

    let mut system = series(Table::System, &["cpu", "mem_used"])?;
    let (cpu, memory) = (next(&mut system), next(&mut system));
    let mut disk = match query.disk {
        None => series(Table::System, &["disk_read", "disk_write"])?,
        Some(id) => series(Table::Disk(id), &["read", "write"])?,
    };
    let (disk_read, disk_write) = (next(&mut disk), next(&mut disk));
    let mut network = match query.network {
        None => series(Table::System, &["net_rx", "net_tx"])?,
        Some(id) => series(Table::Network(id), &["rx", "tx"])?,
    };
    let (network_rx, network_tx) = (next(&mut network), next(&mut network));

    Ok(History {
        stats_level,
        cpu,
        memory,
        memory_total_bytes: memory_total(connection, grid)?,
        disk_read,
        disk_write,
        network_rx,
        network_tx,
        disks: disks(connection, grid)?,
        networks: networks(connection, grid)?,
        ..empty(query.range, grid)
    })
}

/// `series` devuelve tantas como métricas se le piden.
fn next(series: &mut impl Iterator<Item = HistorySeries>) -> HistorySeries {
    series.next().unwrap_or_default()
}

/// Las estadísticas de 30 días salen de los minutos, que son 60 veces más finos que
/// la hora del gráfico. Si la retención de minutos no cubre lo mismo que la de
/// horas, se usan las horas: mejor un percentil más grueso que uno de otro tramo.
fn stats_level(connection: &Connection, grid: &Grid) -> Result<HistoryLevel, rusqlite::Error> {
    if grid.level != HistoryLevel::Hour {
        return Ok(grid.level);
    }
    let first = |suffix: &str| -> Result<Option<i64>, rusqlite::Error> {
        connection.query_row(
            &format!("SELECT min(ts) FROM system_{suffix} WHERE ts >= ?1 AND ts < ?2"),
            [grid.start, grid.end()],
            |row| row.get(0),
        )
    };
    let covered = match (first("1h")?, first("1m")?) {
        (Some(hour), Some(minute)) => minute < hour + HOUR_MS,
        (hour, _) => hour.is_none(),
    };
    Ok(if covered {
        HistoryLevel::Minute
    } else {
        HistoryLevel::Hour
    })
}

/// De qué tabla se lee.
#[derive(Debug, Clone, Copy)]
enum Table {
    System,
    Disk(i64),
    Network(i64),
}

/// Una métrica de una fila.
struct Sample {
    metric: usize,
    ts: i64,
    n: f64,
    avg: Option<f64>,
    max: Option<f64>,
}

impl Table {
    fn sql(self, level: HistoryLevel, metrics: &[&str]) -> String {
        let columns: Vec<_> = metrics
            .iter()
            .map(|metric| format!("{metric}_avg, {metric}_max"))
            .collect();
        // `?3` se compara siempre, para que las tres consultas tengan los mismos
        // parámetros.
        let (table, device) = match self {
            Self::System => ("system", "?3"),
            Self::Disk(_) => ("disk", "disk_id"),
            Self::Network(_) => ("net", "iface_id"),
        };
        format!(
            "SELECT ts, n, {} FROM {table}_{}
             WHERE {device} = ?3 AND ts >= ?1 AND ts < ?2 ORDER BY ts",
            columns.join(", "),
            suffix(level)
        )
    }

    /// Pasa a `each` cada métrica de cada fila del tramo, por orden de `ts`.
    fn scan(
        self,
        connection: &Connection,
        level: HistoryLevel,
        grid: &Grid,
        metrics: &[&str],
        mut each: impl FnMut(Sample),
    ) -> Result<(), rusqlite::Error> {
        let device = match self {
            Self::System => 0,
            Self::Disk(id) | Self::Network(id) => id,
        };
        let mut statement = connection.prepare(&self.sql(level, metrics))?;
        let mut rows = statement.query(params![grid.start, grid.end(), device])?;
        while let Some(row) = rows.next()? {
            let (ts, n) = (row.get(0)?, row.get(1)?);
            for metric in 0..metrics.len() {
                each(Sample {
                    metric,
                    ts,
                    n,
                    avg: row.get(2 + 2 * metric)?,
                    max: row.get(3 + 2 * metric)?,
                });
            }
        }
        Ok(())
    }
}

/// Media ponderada y máximo de lo que se le va dando.
#[derive(Debug, Clone, Copy, Default)]
struct Mean {
    /// Muestras de las filas, tengan o no valor.
    n: f64,
    sum: f64,
    weight: f64,
    max: Option<f64>,
}

impl Mean {
    fn add(&mut self, n: f64, avg: Option<f64>, max: Option<f64>) {
        self.n += n;
        if let Some(avg) = avg {
            self.sum += avg * n;
            self.weight += n;
        }
        if let Some(max) = max {
            self.max = Some(self.max.map_or(max, |m| m.max(max)));
        }
    }

    fn avg(&self) -> Option<f64> {
        (self.weight > 0.0).then(|| self.sum / self.weight)
    }
}

/// Construye una serie: los puntos de la rejilla y las estadísticas del tramo.
struct Accumulator {
    cells: Vec<Mean>,
    total: Mean,
    /// Medias del nivel de las estadísticas, para el percentil.
    all: Vec<f64>,
}

impl Accumulator {
    fn new(grid: &Grid) -> Self {
        Self {
            cells: vec![Mean::default(); grid.points],
            total: Mean::default(),
            all: Vec::new(),
        }
    }

    fn add(
        &mut self,
        index: Option<usize>,
        stats: bool,
        n: f64,
        avg: Option<f64>,
        max: Option<f64>,
    ) {
        if let Some(index) = index {
            self.cells[index].add(n, avg, max);
        }
        if stats {
            self.total.add(n, avg, max);
            self.all.extend(avg);
        }
    }

    fn finish(mut self, grid: &Grid) -> HistorySeries {
        if grid.level == HistoryLevel::Raw {
            fill_false_gaps(&mut self.cells);
        }
        HistorySeries {
            avg: self.cells.iter().map(|c| c.avg().map(to_f32)).collect(),
            max: self.cells.iter().map(|c| c.max.map(to_f32)).collect(),
            stats: HistoryStats {
                avg: self.total.avg(),
                max: self.total.max,
                p95: percentile_95(self.all),
            },
        }
    }
}

/// El redondeo a siete cifras es intencionado (ver [`HistorySeries`]).
#[allow(clippy::cast_possible_truncation)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

/// Con un muestreo de 5 s, cada ventana recibe una muestra. Si una se retrasa unos
/// milisegundos y cruza el límite, deja una ventana con dos muestras junto a otra
/// vacía, sin que falte ninguna medición. Esa ventana toma el valor de la que
/// guardó su muestra.
///
/// Con muestreos más rápidos no se aplica: las vecinas tienen más de dos muestras,
/// así que una ventana vacía es un hueco de verdad.
fn fill_false_gaps(cells: &mut [Mean]) {
    let is = |cell: &Mean, n: f64| (cell.n - n).abs() < 0.5;
    for i in 1..cells.len().saturating_sub(1) {
        let (before, after) = (cells[i - 1], cells[i + 1]);
        if !is(&cells[i], 0.0) {
            continue;
        }
        let double = if is(&before, 2.0) && (is(&after, 1.0) || is(&after, 2.0)) {
            before
        } else if is(&after, 2.0) && is(&before, 1.0) {
            after
        } else {
            continue;
        };
        // `n` = 1: es una sola muestra, y así no sirve para rellenar la siguiente.
        cells[i] = Mean { n: 1.0, ..double };
    }
}

/// Último total de memoria conocido del tramo.
fn memory_total(connection: &Connection, grid: &Grid) -> Result<Option<u64>, rusqlite::Error> {
    let total: Option<i64> = connection.query_row(
        &format!(
            "SELECT (SELECT mem_total FROM system_{}
              WHERE ts >= ?1 AND ts < ?2 AND mem_total IS NOT NULL ORDER BY ts DESC LIMIT 1)",
            suffix(grid.level)
        ),
        [grid.start, grid.end()],
        |row| row.get(0),
    )?;
    Ok(total.and_then(|bytes| u64::try_from(bytes).ok()))
}

fn disks(connection: &Connection, grid: &Grid) -> Result<Vec<HistoryDisk>, rusqlite::Error> {
    connection
        .prepare(&format!(
            "SELECT id, mount_point, label FROM disks WHERE EXISTS
                (SELECT 1 FROM disk_{} WHERE disk_id = id AND ts >= ?1 AND ts < ?2)
             ORDER BY mount_point, label",
            suffix(grid.level)
        ))?
        .query_map([grid.start, grid.end()], |row| {
            Ok(HistoryDisk {
                id: row.get(0)?,
                mount_point: row.get(1)?,
                label: row.get(2)?,
            })
        })?
        .collect()
}

fn networks(connection: &Connection, grid: &Grid) -> Result<Vec<HistoryNetwork>, rusqlite::Error> {
    connection
        .prepare(&format!(
            "SELECT id, name FROM interfaces WHERE EXISTS
                (SELECT 1 FROM net_{} WHERE iface_id = id AND ts >= ?1 AND ts < ?2)
             ORDER BY name, id",
            suffix(grid.level)
        ))?
        .query_map([grid.start, grid.end()], |row| {
            Ok(HistoryNetwork {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect()
}

/// Un historial sin ningún dato, con todos los puntos a `None`.
fn empty(range: HistoryRange, grid: &Grid) -> History {
    let gaps = || HistorySeries {
        avg: vec![None; grid.points],
        max: vec![None; grid.points],
        stats: HistoryStats::default(),
    };
    History {
        range,
        start_ms: u64::try_from(grid.start).unwrap_or(0),
        step_ms: u64::try_from(grid.step).unwrap_or(0),
        stats_level: grid.level,
        cpu: gaps(),
        memory: gaps(),
        memory_total_bytes: None,
        disk_read: gaps(),
        disk_write: gaps(),
        network_rx: gaps(),
        network_tx: gaps(),
        disks: Vec::new(),
        networks: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_util::TempDir;
    use super::super::{DEFAULT_WINDOW, open, rollup};
    use super::*;

    /// Una hora en punto, más 7 min y 3 s.
    const NOW: i64 = 500_000 * HOUR_MS + 7 * MINUTE_MS + 3_000;
    const RANGES: [HistoryRange; 4] = [
        HistoryRange::Hour,
        HistoryRange::Day,
        HistoryRange::Week,
        HistoryRange::Month,
    ];

    fn ask(dir: &TempDir, range: HistoryRange) -> History {
        ask_device(dir, range, None, None)
    }

    fn ask_device(
        dir: &TempDir,
        range: HistoryRange,
        disk: Option<i64>,
        network: Option<i64>,
    ) -> History {
        let query = HistoryQuery {
            range,
            disk,
            network,
        };
        history(&dir.db(), &query, DEFAULT_WINDOW, NOW.unsigned_abs()).unwrap()
    }

    /// 31 días de ventanas (una cada 45 s, para ir rápido) con huecos y `NULL`, y
    /// sus agregados hechos por el código de la app.
    fn filled() -> TempDir {
        let dir = TempDir::new();
        let mut db = open(&dir.db()).unwrap();
        db.execute_batch(&format!(
            "BEGIN;
             INSERT INTO disks VALUES (1, 'C:', 'Windows'), (2, 'E:', 'USB'), (3, 'F:', 'Vieja');
             INSERT INTO interfaces VALUES (1, 'a', 'Wi-Fi'), (2, 'b', 'Ethernet');
             CREATE TEMP TABLE t AS WITH RECURSIVE s(i) AS
                (SELECT 0 UNION ALL SELECT i + 1 FROM s WHERE i < 59520)
                SELECT {NOW} / 5000 * 5000 - i * 45000 AS ts, i, 1 + i % 5 AS n FROM s
                WHERE i % 5000 NOT BETWEEN 40 AND 340;
             INSERT INTO system_raw (ts, n, cpu_avg, cpu_max, mem_used_avg, mem_used_max,
                    mem_total, disk_read_avg, disk_read_max, net_rx_avg, net_rx_max)
                SELECT ts, n, iif(i % 7 = 0, NULL, i * 37 % 101), iif(i % 7 = 0, NULL, i * 37 % 101 + 9),
                    1e9 + i, 2000000000 + i, 16000000000,
                    i * 7919 % 100003, i * 7919 % 100003 * 2, i % 1000, i % 1000 + 1 FROM t;
             INSERT INTO disk_raw (disk_id, ts, n, read_avg, read_max, write_avg, write_max)
                SELECT id, ts, n, i % 500 * id, i % 500 * id + 1, 3, 4 FROM disks, t WHERE id < 3;
             INSERT INTO net_raw (iface_id, ts, n, rx_avg, rx_max)
                SELECT id, ts, n, i % 300 * id, i % 300 * id + 1 FROM interfaces, t;
             DROP TABLE t; COMMIT;"
        ))
        .unwrap();
        assert!(rollup::advance(&mut db, Duration::from_secs(600)).unwrap());
        dir
    }

    fn close(a: Option<f64>, b: Option<f64>, tolerance: f64) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() <= tolerance * a.abs().max(b.abs()).max(1.0),
            (a, b) => a.is_none() && b.is_none(),
        }
    }

    /// Compara una serie con SQL escrito aparte: `points` es la tabla del gráfico y
    /// `stats`, la de las estadísticas; `metric`, el nombre de la columna.
    fn check(db: &Connection, h: &History, s: &HistorySeries, tables: [&str; 2], metric: &str) {
        let (start, step) = (h.start_ms, h.step_ms);
        let end = start + step * s.avg.len() as u64;
        let filter = |table: &str| format!("FROM {table} AND ts >= {start} AND ts < {end}");
        let mut expected = vec![(None, None); s.avg.len()];
        let mut statement = db
            .prepare(&format!(
                "SELECT (ts - {start}) / {step}, sum({metric}_avg * n)
                    / sum(n) FILTER (WHERE {metric}_avg IS NOT NULL), max({metric}_max) {}
                 GROUP BY 1",
                filter(tables[0])
            ))
            .unwrap();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let index = usize::try_from(row.get::<_, i64>(0).unwrap()).unwrap();
            expected[index] = (row.get(1).unwrap(), row.get(2).unwrap());
        }
        let known = expected.iter().filter(|e| e.0.is_some()).count();
        assert!(known > 20, "{metric}: pocos datos ({known})");
        assert_eq!(s.max.len(), s.avg.len());
        for (i, (avg, max)) in expected.into_iter().enumerate() {
            assert!(close(s.avg[i].map(f64::from), avg, 1e-6), "{metric} {i}");
            assert!(close(s.max[i].map(f64::from), max, 1e-6), "{metric} {i}");
        }

        let from = filter(tables[1]);
        let one = |sql: String| -> Option<f64> { db.query_row(&sql, [], |r| r.get(0)).unwrap() };
        let avg = one(format!(
            "SELECT sum({metric}_avg * n) / sum(n) FILTER (WHERE {metric}_avg IS NOT NULL) {from}"
        ));
        let p95 = one(format!(
            "SELECT v FROM (SELECT {metric}_avg AS v, row_number() OVER (ORDER BY {metric}_avg) AS r,
                count(*) OVER () AS c {from} AND {metric}_avg IS NOT NULL)
             WHERE r * 100 >= 95 * c ORDER BY r LIMIT 1"
        ));
        assert!(close(s.stats.avg, avg, 1e-12), "{metric}");
        assert_eq!(s.stats.max, one(format!("SELECT max({metric}_max) {from}")));
        assert_eq!(s.stats.p95, p95, "{metric}");
    }

    #[test]
    fn every_range_matches_an_independent_query() {
        let dir = filled();
        let db = Connection::open(dir.db()).unwrap();
        for (range, points, level, stats) in [
            (HistoryRange::Hour, 720, "raw", "raw"),
            (HistoryRange::Day, 1440, "1m", "1m"),
            (HistoryRange::Week, 1008, "1m", "1m"),
            (HistoryRange::Month, 720, "1h", "1m"),
        ] {
            let h = ask_device(&dir, range, Some(2), Some(1));
            assert_eq!(h.cpu.avg.len(), points, "{range:?}");
            let tables = |table: &str, device: &str| {
                [level, stats].map(|suffix| format!("{table}_{suffix} WHERE {device}"))
            };
            let system = tables("system", "1");
            let system = [system[0].as_str(), system[1].as_str()];
            check(&db, &h, &h.cpu, system, "cpu");
            check(&db, &h, &h.memory, system, "mem_used");
            let disk = tables("disk", "disk_id = 2");
            check(&db, &h, &h.disk_read, [&disk[0], &disk[1]], "read");
            check(&db, &h, &h.disk_write, [&disk[0], &disk[1]], "write");
            let net = tables("net", "iface_id = 1");
            check(&db, &h, &h.network_rx, [&net[0], &net[1]], "rx");
            assert_eq!(h.network_tx.stats, HistoryStats::default());
            assert_eq!(h.memory_total_bytes, Some(16_000_000_000));

            let total = ask(&dir, range);
            check(&db, &total, &total.disk_read, system, "disk_read");
            check(&db, &total, &total.network_rx, system, "net_rx");
            assert_eq!(total.cpu, h.cpu);
            // La unidad `F:` no tiene datos: no se ofrece.
            let letters: Vec<_> = h.disks.iter().map(|d| d.mount_point.as_str()).collect();
            assert_eq!(letters, ["C:", "E:"]);
            assert_eq!(h.networks[0].name, "Ethernet");
        }
    }

    #[test]
    fn grids_are_aligned_and_stay_under_the_point_limit() {
        for seconds in [1, 5, 15, 30, 60] {
            for range in RANGES {
                let grid = Grid::new(range, seconds * 1000, NOW);
                assert!((60..=2000).contains(&grid.points), "{grid:?}");
                assert_eq!(grid.start % grid.step, 0);
                assert!(grid.end() <= NOW && NOW < grid.end() + grid.step);
                assert_eq!(grid.index(grid.start - 1), None);
                assert_eq!(grid.index(grid.start), Some(0));
                assert_eq!(grid.index(grid.end()), None);
            }
        }
    }

    fn raw(dir: &TempDir, rows: &[(i64, u32, f64)]) {
        let db = open(&dir.db()).unwrap();
        let start = Grid::new(HistoryRange::Hour, 5_000, NOW).start;
        for (index, n, cpu) in rows {
            db.execute(
                "INSERT INTO system_raw (ts, n, cpu_avg, cpu_max) VALUES (?1, ?2, ?3, ?3)",
                params![start + index * 5_000, n, cpu],
            )
            .unwrap();
        }
    }

    /// Con muestreo de 5 s, una muestra que cruza el límite no es un hueco; con
    /// muestreo de 1 s, una ventana vacía sí lo es.
    #[test]
    fn only_false_gaps_are_filled() {
        let dir = TempDir::new();
        raw(
            &dir,
            &[
                // 2: la muestra está en la 1. 5: está en la 6.
                (0, 1, 10.0),
                (1, 2, 20.0),
                (3, 1, 30.0),
                (4, 1, 40.0),
                (6, 2, 50.0),
                (7, 1, 60.0),
                // 8 falta sin que sobre ninguna muestra cerca.
                (9, 1, 70.0),
                // Hueco de dos ventanas junto a una doble.
                (10, 2, 80.0),
                (13, 1, 90.0),
                // Muestreo de 1 s.
                (20, 5, 1.0),
                (22, 5, 2.0),
            ],
        );
        let h = ask(&dir, HistoryRange::Hour);
        let some = |v: f32| Some(v);
        assert_eq!(
            h.cpu.avg[..14],
            [
                some(10.0),
                some(20.0),
                some(20.0),
                some(30.0),
                some(40.0),
                some(50.0),
                some(50.0),
                some(60.0),
                None,
                some(70.0),
                some(80.0),
                None,
                None,
                some(90.0),
            ]
        );
        assert_eq!(h.cpu.avg[20..23], [some(1.0), None, some(2.0)]);
        assert!(h.cpu.avg[23..].iter().all(Option::is_none));
    }

    /// Al cambiar de 60 a 5 s, el gráfico de 1 h no inventa huecos.
    #[test]
    fn mixed_windows_use_the_longest_as_the_step() {
        let dir = TempDir::new();
        let long: Vec<_> = (0..30).map(|i| (i * 12, 60, 10.0)).collect();
        let short: Vec<_> = (360..708).map(|i| (i, 5, 20.0)).collect();
        raw(&dir, &short);
        assert_eq!(ask(&dir, HistoryRange::Hour).step_ms, 5_000);
        // `raw` cuenta desde el inicio del tramo, que no cae en un minuto justo.
        let shift = (MINUTE_MS - Grid::new(HistoryRange::Hour, 5_000, NOW).start % MINUTE_MS)
            % MINUTE_MS
            / 5_000;
        let long: Vec<_> = long.iter().map(|&(i, n, v)| (i + shift, n, v)).collect();
        raw(&dir, &long[..29]);
        let h = ask(&dir, HistoryRange::Hour);
        assert_eq!(h.step_ms, 60_000);
        assert_eq!(h.cpu.avg.len(), 60);
        let gaps = h.cpu.avg.iter().filter(|v| v.is_none()).count();
        assert!(gaps <= 2, "{:?}", h.cpu.avg);
        assert_eq!(h.cpu.avg[50], Some(20.0));
    }

    /// Con minutos de solo 7 días, las estadísticas de 30 usan las horas.
    #[test]
    fn month_statistics_use_hours_when_minutes_do_not_cover_them() {
        let dir = filled();
        assert_eq!(
            ask(&dir, HistoryRange::Month).stats_level,
            HistoryLevel::Minute
        );
        let db = Connection::open(dir.db()).unwrap();
        db.execute("DELETE FROM system_1m WHERE ts < ?1", [NOW - 7 * DAY_MS])
            .unwrap();
        let h = ask(&dir, HistoryRange::Month);
        assert_eq!(h.stats_level, HistoryLevel::Hour);
        let max: f64 = db
            .query_row(
                "SELECT max(cpu_max) FROM system_1h WHERE ts >= ?1",
                [i64::try_from(h.start_ms).unwrap()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(h.cpu.stats.max, Some(max));
    }

    #[test]
    fn without_data_everything_is_a_gap() {
        let dir = TempDir::new();
        for range in RANGES {
            let missing = ask(&dir, range);
            assert!(missing.cpu.avg.iter().all(Option::is_none));
            assert_eq!(missing.cpu.stats, HistoryStats::default());
        }
        assert!(!dir.db().exists(), "leer no crea la base");

        // Creada, pero sin esquema todavía: la app está arrancando.
        drop(Connection::open(dir.db()).unwrap());
        std::fs::write(dir.db(), []).unwrap();
        let starting = ask(&dir, HistoryRange::Hour);
        drop(open(&dir.db()).unwrap());
        assert_eq!(ask(&dir, HistoryRange::Hour), starting);
        assert!(starting.disks.is_empty());
    }

    #[test]
    fn a_newer_database_is_an_error() {
        let dir = TempDir::new();
        let db = open(&dir.db()).unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
        drop(db);
        let query = HistoryQuery {
            range: HistoryRange::Hour,
            disk: None,
            network: None,
        };
        let err = history(&dir.db(), &query, DEFAULT_WINDOW, 0).unwrap_err();
        assert!(matches!(err, StoreError::UnsupportedVersion { .. }));
    }

    /// Se puede leer mientras el escritor tiene una transacción abierta.
    #[test]
    fn reading_does_not_wait_for_the_writer() {
        let dir = filled();
        let writer = open(&dir.db()).unwrap();
        writer
            .execute_batch("BEGIN IMMEDIATE; DELETE FROM system_raw;")
            .unwrap();
        let h = ask(&dir, HistoryRange::Hour);
        assert!(h.cpu.stats.avg.is_some(), "ve lo anterior al borrado");
    }

    #[test]
    fn queries_use_the_primary_key() {
        let dir = TempDir::new();
        let db = open(&dir.db()).unwrap();
        for level in [HistoryLevel::Raw, HistoryLevel::Minute, HistoryLevel::Hour] {
            for (table, metric) in [
                (Table::System, "cpu"),
                (Table::Disk(1), "read"),
                (Table::Network(1), "rx"),
            ] {
                let sql = table.sql(level, &[metric]);
                let plan: Vec<String> = db
                    .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                    .unwrap()
                    .query_map([0, 1, 1], |row| row.get(3))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                assert_eq!(plan.len(), 1, "{plan:?}");
                assert!(plan[0].starts_with("SEARCH"), "{plan:?}");
            }
        }
    }
}
