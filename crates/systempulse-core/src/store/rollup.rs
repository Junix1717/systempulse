//! Agregados de 1 minuto y 1 hora (tarea 4.3, `docs/PHASE4.md` §5).
//!
//! El minuto sale del nivel crudo y la hora, del minuto. `rollup_state` guarda
//! hasta dónde llegó cada nivel (exclusivo) y avanza en la misma transacción que
//! las filas: si la app muere a mitad, al volver sigue donde estaba.
//!
//! Un minuto se agrega cuando ya hay una ventana posterior, no cuando lo dice el
//! reloj: así no se cierra antes de que lleguen sus últimas ventanas.

use std::collections::BTreeSet;
use std::ops::Range;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, Row, Statement, Transaction, TransactionBehavior};

/// Cómo se obtiene una columna del nivel superior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// Media ponderada por `n`.
    Mean,
    Min,
    Max,
    /// Percentil 95 de las **medias** por minuto. Solo existe en el nivel de hora.
    P95,
    /// Último valor conocido: capacidades, que casi nunca cambian.
    Last,
}

struct Table {
    name: &'static str,
    /// Columna del dispositivo y tabla que los enumera.
    device: Option<(&'static str, &'static str)>,
    /// Columnas del nivel de hora. El de minuto tiene las mismas sin [`Rule::P95`].
    columns: &'static [(&'static str, Rule)],
}

const TABLES: [Table; 3] = [
    Table {
        name: "system",
        device: None,
        columns: &[
            ("cpu_avg", Rule::Mean),
            ("cpu_min", Rule::Min),
            ("cpu_max", Rule::Max),
            ("cpu_p95", Rule::P95),
            ("freq_avg", Rule::Mean),
            ("mem_used_avg", Rule::Mean),
            ("mem_used_min", Rule::Min),
            ("mem_used_max", Rule::Max),
            ("mem_used_p95", Rule::P95),
            ("mem_total", Rule::Last),
            ("commit_avg", Rule::Mean),
            ("commit_limit", Rule::Last),
            ("disk_read_avg", Rule::Mean),
            ("disk_read_max", Rule::Max),
            ("disk_read_p95", Rule::P95),
            ("disk_write_avg", Rule::Mean),
            ("disk_write_max", Rule::Max),
            ("disk_write_p95", Rule::P95),
            ("net_rx_avg", Rule::Mean),
            ("net_rx_max", Rule::Max),
            ("net_rx_p95", Rule::P95),
            ("net_tx_avg", Rule::Mean),
            ("net_tx_max", Rule::Max),
            ("net_tx_p95", Rule::P95),
        ],
    },
    Table {
        name: "disk",
        device: Some(("disk_id", "disks")),
        columns: &[
            ("read_avg", Rule::Mean),
            ("read_max", Rule::Max),
            ("read_p95", Rule::P95),
            ("write_avg", Rule::Mean),
            ("write_max", Rule::Max),
            ("write_p95", Rule::P95),
            ("used_bytes", Rule::Last),
            ("total_bytes", Rule::Last),
        ],
    },
    Table {
        name: "net",
        device: Some(("iface_id", "interfaces")),
        columns: &[
            ("rx_avg", Rule::Mean),
            ("rx_max", Rule::Max),
            ("rx_p95", Rule::P95),
            ("tx_avg", Rule::Mean),
            ("tx_max", Rule::Max),
            ("tx_p95", Rule::P95),
        ],
    },
];

/// Un nivel agregado y el nivel del que sale.
pub(super) struct Level {
    name: &'static str,
    source: &'static str,
    width_ms: i64,
    /// Cuánto se agrega como máximo en una transacción.
    chunk_ms: i64,
}

const HOUR_MS: i64 = 3_600_000;

pub(super) const MINUTE: Level = Level {
    name: "1m",
    source: "raw",
    width_ms: 60_000,
    chunk_ms: 6 * HOUR_MS,
};
pub(super) const HOUR: Level = Level {
    name: "1h",
    source: "1m",
    width_ms: HOUR_MS,
    chunk_ms: 72 * HOUR_MS,
};

impl Level {
    /// Inicio del intervalo de este nivel que contiene a `ts`.
    pub(super) fn floor(&self, ts: i64) -> i64 {
        ts - ts.rem_euclid(self.width_ms)
    }

    /// Columna del nivel de origen que alimenta a `column`.
    fn source_column(&self, column: &str, rule: Rule) -> String {
        let from_mean = match rule {
            Rule::P95 => column.strip_suffix("_p95"),
            // El nivel crudo no guarda mínimos: sale de la menor de sus medias.
            Rule::Min if self.source == "raw" => column.strip_suffix("_min"),
            _ => None,
        };
        from_mean.map_or_else(|| column.to_owned(), |metric| format!("{metric}_avg"))
    }

    fn columns(&self, table: &Table) -> Vec<(&'static str, Rule)> {
        let has_p95 = self.source != "raw";
        let all = table.columns.iter().copied();
        all.filter(|(_, rule)| has_p95 || *rule != Rule::P95)
            .collect()
    }
}

/// Agrega lo pendiente hasta terminar o agotar `budget`; el resto queda para la
/// próxima llamada, y devuelve `false`. Cada tramo es una transacción.
pub(super) fn advance(
    connection: &mut Connection,
    budget: Duration,
) -> Result<bool, rusqlite::Error> {
    let start = Instant::now();
    for level in [&MINUTE, &HOUR] {
        while advance_chunk(connection, level)? {
            if start.elapsed() >= budget {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Agrega un tramo de `level`. Devuelve `false` si no había nada pendiente.
fn advance_chunk(connection: &mut Connection, level: &Level) -> Result<bool, rusqlite::Error> {
    // Comprobación previa sin transacción: casi siempre no hay nada que hacer.
    if pending(connection, level)?.is_none() {
        return Ok(false);
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some((from, target)) = pending(&transaction, level)? else {
        return Ok(false);
    };
    let to = target.min(from + level.chunk_ms);
    aggregate(&transaction, level, from..to)?;
    transaction.execute(
        "INSERT INTO rollup_state (level, until_ts) VALUES (?1, ?2)
         ON CONFLICT DO UPDATE SET until_ts = excluded.until_ts",
        rusqlite::params![level.name, to],
    )?;
    transaction.commit()?;
    Ok(true)
}

/// Tramo pendiente de `level`: desde la primera fila sin agregar (se saltan los
/// huecos) hasta el último intervalo que ya está completo en el origen.
fn pending(connection: &Connection, level: &Level) -> Result<Option<(i64, i64)>, rusqlite::Error> {
    let complete = if level.source == "raw" {
        connection.query_row("SELECT max(ts) FROM system_raw", [], |row| row.get(0))?
    } else {
        until(connection, &MINUTE)?
    };
    let Some(target) = complete.map(|ts| level.floor(ts)) else {
        return Ok(None);
    };
    let done = until(connection, level)?.unwrap_or(i64::MIN);
    if target <= done {
        return Ok(None);
    }
    let first: Option<i64> = connection.query_row(
        &format!(
            "SELECT min(ts) FROM system_{} WHERE ts >= ?1 AND ts < ?2",
            level.source
        ),
        [done, target],
        |row| row.get(0),
    )?;
    Ok(first.map(|ts| (level.floor(ts), target)))
}

/// Hasta dónde se ha agregado `level` (exclusivo).
pub(super) fn until(
    connection: &Connection,
    level: &Level,
) -> Result<Option<i64>, rusqlite::Error> {
    connection
        .query_row(
            "SELECT until_ts FROM rollup_state WHERE level = ?1",
            [level.name],
            |row| row.get(0),
        )
        .optional()
}

/// Rehace los minutos y horas ya agregados a los que han llegado ventanas nuevas
/// (`added`), porque el reloj retrocedió. Va en la transacción que las guarda.
pub(super) fn refresh_late(
    transaction: &Transaction<'_>,
    added: &[i64],
) -> Result<(), rusqlite::Error> {
    for level in [&MINUTE, &HOUR] {
        let Some(until) = until(transaction, level)? else {
            return Ok(());
        };
        let late: BTreeSet<i64> = added
            .iter()
            .filter(|ts| **ts < until)
            .map(|ts| level.floor(*ts))
            .collect();
        for from in late {
            aggregate(transaction, level, from..from + level.width_ms)?;
        }
    }
    Ok(())
}

/// Calcula y guarda las filas de `level` con inicio en `range`, cuyos extremos
/// deben ser múltiplos de su duración.
fn aggregate(
    connection: &Connection,
    level: &Level,
    range: Range<i64>,
) -> Result<(), rusqlite::Error> {
    for table in &TABLES {
        let columns = level.columns(table);
        let mut select = connection.prepare(&select_sql(level, table, &columns))?;
        let mut upsert = connection.prepare(&upsert_sql(level, table, &columns))?;
        let mut rows = select.query([range.start, range.end])?;
        let mut open: Option<Group> = None;
        // Las filas llegan por dispositivo y hora: cada grupo es un tramo seguido.
        while let Some(row) = rows.next()? {
            let (device, ts): (i64, i64) = (row.get(0)?, row.get(1)?);
            let key = (device, level.floor(ts));
            let mut group = match open.take() {
                Some(group) if group.key == key => group,
                previous => {
                    if let Some(done) = previous {
                        done.save(&mut upsert)?;
                    }
                    Group::new(key, &columns)
                }
            };
            group.add(row)?;
            open = Some(group);
        }
        if let Some(done) = open {
            done.save(&mut upsert)?;
        }
    }
    Ok(())
}

/// Filas de origen: dispositivo, `ts`, `n` y una columna por cada una de destino.
fn select_sql(level: &Level, table: &Table, columns: &[(&'static str, Rule)]) -> String {
    let sources: Vec<_> = columns
        .iter()
        .map(|(name, rule)| level.source_column(name, *rule))
        .collect();
    let sources = sources.join(", ");
    let (name, source) = (table.name, level.source);
    match table.device {
        None => format!(
            "SELECT 0, ts, n, {sources} FROM {name}_{source}
             WHERE ts >= ?1 AND ts < ?2 ORDER BY ts"
        ),
        // La clave es (dispositivo, ts): sin enumerar los dispositivos, SQLite
        // recorrería la tabla entera cada minuto.
        Some((device, list)) => format!(
            "SELECT {device}, ts, n, {sources} FROM {name}_{source}
             WHERE {device} IN (SELECT id FROM {list}) AND ts >= ?1 AND ts < ?2
             ORDER BY {device}, ts"
        ),
    }
}

/// Si la fila ya existe solo se sustituye por otra con las mismas muestras o más:
/// rehacer un agregado cuyo origen ya borró la retención no debe empeorarlo.
fn upsert_sql(level: &Level, table: &Table, columns: &[(&'static str, Rule)]) -> String {
    let target = format!("{}_{}", table.name, level.name);
    let device = table.device.map(|(column, _)| column);
    let names: Vec<_> = columns.iter().map(|(name, _)| *name).collect();
    let updates: Vec<_> = names
        .iter()
        .map(|name| format!("{name} = excluded.{name}"))
        .collect();
    let values: Vec<_> = (0..names.len()).map(|i| format!("?{}", i + 4)).collect();
    format!(
        "INSERT INTO {target} ({}ts, n, {}) VALUES ({}?2, ?3, {})
         ON CONFLICT DO UPDATE SET n = excluded.n, {} WHERE excluded.n >= n",
        device.map(|d| format!("{d}, ")).unwrap_or_default(),
        names.join(", "),
        device.map_or("", |_| "?1, "),
        values.join(", "),
        updates.join(", "),
    )
}

/// Las filas de origen de un minuto o una hora de un dispositivo.
struct Group {
    key: (i64, i64),
    n: i64,
    columns: Vec<Column>,
}

impl Group {
    fn new(key: (i64, i64), columns: &[(&'static str, Rule)]) -> Self {
        Self {
            key,
            n: 0,
            columns: columns.iter().map(|(_, rule)| Column::new(*rule)).collect(),
        }
    }

    fn add(&mut self, row: &Row<'_>) -> Result<(), rusqlite::Error> {
        let n: i64 = row.get(2)?;
        self.n += n;
        for (index, column) in self.columns.iter_mut().enumerate() {
            // `NULL` no participa: ni cuenta como 0 ni pesa en la media.
            if let Some(value) = row.get(index + 3)? {
                column.add(value, n as f64);
            }
        }
        Ok(())
    }

    fn save(self, upsert: &mut Statement<'_>) -> Result<(), rusqlite::Error> {
        let (device, ts) = self.key;
        // En una tabla sin dispositivo ?1 no aparece, pero SQLite cuenta los
        // parámetros por el número más alto, así que se puede enlazar igual.
        upsert.raw_bind_parameter(1, device)?;
        upsert.raw_bind_parameter(2, ts)?;
        upsert.raw_bind_parameter(3, self.n)?;
        for (index, column) in self.columns.into_iter().enumerate() {
            upsert.raw_bind_parameter(index + 4, column.result())?;
        }
        upsert.raw_execute()?;
        Ok(())
    }
}

/// Acumulador de una columna. Los bytes caben exactos en `f64` hasta 8 PiB.
struct Column {
    rule: Rule,
    sum: f64,
    weight: f64,
    /// Mínimo, máximo o último, según la regla.
    value: Option<f64>,
    /// Todos los valores: solo para el percentil.
    all: Vec<f64>,
}

impl Column {
    fn new(rule: Rule) -> Self {
        Self {
            rule,
            sum: 0.0,
            weight: 0.0,
            value: None,
            all: Vec::new(),
        }
    }

    fn add(&mut self, value: f64, n: f64) {
        match self.rule {
            Rule::Mean => {
                self.sum += value * n;
                self.weight += n;
            }
            Rule::Min => self.value = Some(self.value.map_or(value, |v| v.min(value))),
            Rule::Max => self.value = Some(self.value.map_or(value, |v| v.max(value))),
            Rule::Last => self.value = Some(value),
            Rule::P95 => self.all.push(value),
        }
    }

    fn result(self) -> Option<f64> {
        match self.rule {
            Rule::Mean => (self.weight > 0.0).then(|| self.sum / self.weight),
            Rule::P95 => percentile_95(self.all),
            Rule::Min | Rule::Max | Rule::Last => self.value,
        }
    }
}

/// Percentil 95 por rango más cercano: el menor de los datos que es mayor o igual
/// que al menos el 95 % de ellos. Siempre es uno de los datos, nunca uno interpolado.
pub(super) fn percentile_95(mut values: Vec<f64>) -> Option<f64> {
    let index = (values.len() * 95).div_ceil(100).checked_sub(1)?;
    // Coloca solo ese elemento en su sitio, sin ordenar el resto.
    let (_, value, _) = values.select_nth_unstable_by(index, f64::total_cmp);
    Some(*value)
}

#[cfg(test)]
mod tests {
    use super::super::open;
    use super::super::test_util::TempDir;
    use super::*;

    const NO_LIMIT: Duration = Duration::from_secs(600);

    /// Todo el contenido de una consulta, como texto.
    fn dump(db: &Connection, sql: &str) -> Vec<String> {
        let mut statement = db.prepare(sql).unwrap();
        let columns = statement.column_count();
        let rows = statement.query_map([], |row| {
            let values: Result<Vec<_>, _> = (0..columns)
                .map(|i| {
                    row.get::<_, Option<f64>>(i)
                        .map(|value| value.map_or("null".to_owned(), |v| v.to_string()))
                })
                .collect();
            values.map(|values| values.join(" "))
        });
        rows.unwrap().map(Result::unwrap).collect()
    }

    const AGGREGATES: [&str; 6] = [
        "system_1m",
        "disk_1m",
        "net_1m",
        "system_1h",
        "disk_1h",
        "net_1h",
    ];

    fn dump_aggregates(db: &Connection) -> Vec<Vec<String>> {
        AGGREGATES
            .iter()
            .map(|table| dump(db, &format!("SELECT * FROM {table} ORDER BY 1, 2")))
            .collect()
    }

    /// Generador pseudoaleatorio con semilla fija: los fallos se repiten.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % limit
        }

        /// Un valor, o `NULL` una de cada cinco veces.
        fn value(&mut self) -> Option<f64> {
            (self.below(5) > 0).then(|| self.below(1_000_000) as f64 / 7.0)
        }
    }

    /// Unas 30 h de ventanas de 5 s con `NULL`, ventanas sueltas que faltan
    /// (minutos incompletos), minutos sin ningún dato, tramos con la app cerrada y
    /// un dispositivo que aparece y desaparece.
    fn fill(db: &mut Connection) {
        let mut random = Random(42);
        let tx = db.transaction().unwrap();
        tx.execute_batch(
            "INSERT INTO disks VALUES (1, 'C:', ''), (2, 'E:', 'USB');
             INSERT INTO interfaces VALUES (1, 'a', 'Wi-Fi'), (2, 'b', 'Ethernet');",
        )
        .unwrap();
        // No empieza en una hora en punto.
        let mut ts: i64 = 1_800_000_000_000 + 17 * 60_000 + 35_000;
        for _ in 0..20_000 {
            ts += match random.below(4_000) {
                0 => 5_000 * 1_500, // cerrada unas dos horas
                1..=20 => 5_000 * 30,
                21..=400 => 10_000,
                _ => 5_000,
            };
            let n = 1 + random.below(5) as i64;
            let silent = ts / 60_000 % 11 == 0;
            let v = |random: &mut Random| random.value().filter(|_| !silent);
            tx.prepare_cached(
                "INSERT INTO system_raw VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                    ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            )
            .unwrap()
            .execute(rusqlite::params![
                ts,
                n,
                v(&mut random),
                v(&mut random),
                v(&mut random),
                v(&mut random),
                v(&mut random).map(f64::trunc),
                v(&mut random).map(f64::trunc),
                v(&mut random),
                v(&mut random).map(f64::trunc),
                v(&mut random),
                v(&mut random),
                v(&mut random),
                v(&mut random),
                v(&mut random),
                v(&mut random),
                v(&mut random),
                v(&mut random),
            ])
            .unwrap();
            for id in 1..=2 {
                if id == 2 && ts / HOUR_MS % 3 == 0 {
                    continue;
                }
                tx.prepare_cached(
                    "INSERT INTO disk_raw VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .unwrap()
                .execute(rusqlite::params![
                    id,
                    ts,
                    n,
                    v(&mut random),
                    v(&mut random),
                    v(&mut random),
                    v(&mut random),
                    v(&mut random).map(f64::trunc),
                    v(&mut random).map(f64::trunc),
                ])
                .unwrap();
                tx.prepare_cached("INSERT INTO net_raw VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")
                    .unwrap()
                    .execute(rusqlite::params![
                        id,
                        ts,
                        n,
                        v(&mut random),
                        v(&mut random),
                        v(&mut random),
                        v(&mut random),
                    ])
                    .unwrap();
            }
        }
        tx.commit().unwrap();
    }

    fn filled() -> (TempDir, Connection) {
        let dir = TempDir::new();
        let mut db = open(&dir.db()).unwrap();
        fill(&mut db);
        (dir, db)
    }

    // Cálculo de referencia (criterio de la 4.3, riesgo F4-6): SQL escrito a mano,
    // columna a columna, sin usar `TABLES` ni nada del código que se prueba.

    fn mean(column: &str) -> String {
        format!("sum({column} * n) / sum(n) FILTER (WHERE {column} IS NOT NULL)")
    }

    /// Último valor no nulo del grupo `g` de la consulta exterior.
    fn last(table: &str, column: &str, width: i64, device: &str) -> String {
        format!(
            "(SELECT i.{column} FROM {table} i WHERE i.ts >= g AND i.ts < g + {width}
                {device} AND i.{column} IS NOT NULL ORDER BY i.ts DESC LIMIT 1)"
        )
    }

    /// Definición literal: el menor valor con al menos el 95 % en él o por debajo.
    fn p95(table: &str, column: &str, device: &str) -> String {
        let group = format!(
            "FROM {table} i WHERE i.ts >= g AND i.ts < g + 3600000 {device}
                AND i.{column} IS NOT NULL"
        );
        format!(
            "(SELECT min(c.v) FROM (SELECT i.{column} AS v {group}) c
              WHERE (SELECT count(*) {group} AND i.{column} <= c.v) * 100
                    >= 95 * (SELECT count(*) {group}))"
        )
    }

    fn check(db: &Connection, saved: &str, reference: &str) {
        let (saved, reference) = (dump(db, saved), dump(db, reference));
        assert!(reference.len() > 20, "pocos datos: {}", reference.len());
        assert_eq!(saved.len(), reference.len());
        for (row, (saved, reference)) in saved.iter().zip(&reference).enumerate() {
            // Sumar en otro orden puede cambiar la última cifra.
            let equal = |(a, b): (&str, &str)| match (a.parse::<f64>(), b.parse::<f64>()) {
                (Ok(a), Ok(b)) => (a - b).abs() <= 1e-12 * a.abs().max(b.abs()),
                _ => a == b,
            };
            let mut pairs = saved.split(' ').zip(reference.split(' '));
            assert!(pairs.all(equal), "fila {row}:\n{saved}\n{reference}");
        }
    }

    #[test]
    fn minutes_match_an_independent_calculation() {
        let (_dir, mut db) = filled();
        advance(&mut db, NO_LIMIT).unwrap();
        let end = "(SELECT max(ts) / 60000 * 60000 FROM system_raw)";
        let m = mean;
        let l = |column| last("system_raw", column, 60_000, "");
        check(
            &db,
            "SELECT * FROM system_1m ORDER BY ts",
            &format!(
                "SELECT g, sum(n), {}, min(cpu_avg), max(cpu_max), {},
                    {}, min(mem_used_avg), max(mem_used_max), {}, {}, {},
                    {}, max(disk_read_max), {}, max(disk_write_max),
                    {}, max(net_rx_max), {}, max(net_tx_max)
                 FROM (SELECT *, ts / 60000 * 60000 AS g FROM system_raw) o
                 WHERE ts < {end} GROUP BY g ORDER BY g",
                m("cpu_avg"),
                m("freq_avg"),
                m("mem_used_avg"),
                l("mem_total"),
                m("commit_avg"),
                l("commit_limit"),
                m("disk_read_avg"),
                m("disk_write_avg"),
                m("net_rx_avg"),
                m("net_tx_avg"),
            ),
        );
        let l = |column| last("disk_raw", column, 60_000, "AND i.disk_id = o.disk_id");
        check(
            &db,
            "SELECT * FROM disk_1m ORDER BY disk_id, ts",
            &format!(
                "SELECT disk_id, g, sum(n), {}, max(read_max),
                    {}, max(write_max), {}, {}
                 FROM (SELECT *, ts / 60000 * 60000 AS g FROM disk_raw) o
                 WHERE ts < {end} GROUP BY disk_id, g ORDER BY disk_id, g",
                m("read_avg"),
                m("write_avg"),
                l("used_bytes"),
                l("total_bytes"),
            ),
        );
        check(
            &db,
            "SELECT * FROM net_1m ORDER BY iface_id, ts",
            &format!(
                "SELECT iface_id, g, sum(n), {}, max(rx_max),
                    {}, max(tx_max)
                 FROM (SELECT *, ts / 60000 * 60000 AS g FROM net_raw) o
                 WHERE ts < {end} GROUP BY iface_id, g ORDER BY iface_id, g",
                m("rx_avg"),
                m("tx_avg"),
            ),
        );
    }

    #[test]
    fn hours_match_an_independent_calculation() {
        let (_dir, mut db) = filled();
        advance(&mut db, NO_LIMIT).unwrap();
        let end = "(SELECT max(ts) / 3600000 * 3600000 FROM system_raw)";
        let m = mean;
        let l = |column| last("system_1m", column, HOUR_MS, "");
        let p = |column| p95("system_1m", column, "");
        check(
            &db,
            "SELECT * FROM system_1h ORDER BY ts",
            &format!(
                "SELECT g, sum(n),
                    {}, min(cpu_min), max(cpu_max), {}, {},
                    {}, min(mem_used_min), max(mem_used_max), {}, {}, {}, {},
                    {}, max(disk_read_max), {}, {}, max(disk_write_max), {},
                    {}, max(net_rx_max), {}, {}, max(net_tx_max), {}
                 FROM (SELECT *, ts / 3600000 * 3600000 AS g FROM system_1m) o
                 WHERE ts < {end} GROUP BY g ORDER BY g",
                m("cpu_avg"),
                p("cpu_avg"),
                m("freq_avg"),
                m("mem_used_avg"),
                p("mem_used_avg"),
                l("mem_total"),
                m("commit_avg"),
                l("commit_limit"),
                m("disk_read_avg"),
                p("disk_read_avg"),
                m("disk_write_avg"),
                p("disk_write_avg"),
                m("net_rx_avg"),
                p("net_rx_avg"),
                m("net_tx_avg"),
                p("net_tx_avg"),
            ),
        );
        let same = "AND i.disk_id = o.disk_id";
        let l = |column| last("disk_1m", column, HOUR_MS, same);
        let p = |column| p95("disk_1m", column, same);
        check(
            &db,
            "SELECT * FROM disk_1h ORDER BY disk_id, ts",
            &format!(
                "SELECT disk_id, g, sum(n), {}, max(read_max), {},
                    {}, max(write_max), {}, {}, {}
                 FROM (SELECT *, ts / 3600000 * 3600000 AS g FROM disk_1m) o
                 WHERE ts < {end} GROUP BY disk_id, g ORDER BY disk_id, g",
                m("read_avg"),
                p("read_avg"),
                m("write_avg"),
                p("write_avg"),
                l("used_bytes"),
                l("total_bytes"),
            ),
        );
        let p = |column| p95("net_1m", column, "AND i.iface_id = o.iface_id");
        check(
            &db,
            "SELECT * FROM net_1h ORDER BY iface_id, ts",
            &format!(
                "SELECT iface_id, g, sum(n), {}, max(rx_max), {},
                    {}, max(tx_max), {}
                 FROM (SELECT *, ts / 3600000 * 3600000 AS g FROM net_1m) o
                 WHERE ts < {end} GROUP BY iface_id, g ORDER BY iface_id, g",
                m("rx_avg"),
                p("rx_avg"),
                m("tx_avg"),
                p("tx_avg"),
            ),
        );
    }

    /// Con números a mano, por si el código y la referencia se equivocaran igual.
    #[test]
    fn means_are_weighted_and_nulls_do_not_count() {
        let dir = TempDir::new();
        let mut db = open(&dir.db()).unwrap();
        db.execute_batch(
            "INSERT INTO system_raw (ts, n, cpu_avg, cpu_max, mem_used_avg) VALUES
                (60000, 1, 10.0, 15.0, NULL),
                (65000, 4, 20.0, 90.0, NULL),
                (70000, 5, NULL, NULL, NULL),
                (120000, 5, 50.0, 50.0, 1.0);",
        )
        .unwrap();
        advance(&mut db, NO_LIMIT).unwrap();
        // (10·1 + 20·4) / 5 = 18. El minuto 120000 sigue abierto.
        let expected: Vec<_> = [Some(60_000.0), Some(10.0), Some(18.0), Some(10.0)]
            .into_iter()
            .chain([Some(90.0), None])
            .map(|v: Option<f64>| v.map_or("null".to_owned(), |v| v.to_string()))
            .collect();
        assert_eq!(
            dump(
                &db,
                "SELECT ts, n, cpu_avg, cpu_min, cpu_max, mem_used_avg FROM system_1m"
            ),
            [expected.join(" ")]
        );
    }

    #[test]
    fn the_95th_percentile_is_the_nearest_rank() {
        let up_to = |n: u32| (1..=n).rev().map(f64::from).collect::<Vec<_>>();
        assert_eq!(percentile_95(vec![]), None);
        assert_eq!(percentile_95(up_to(1)), Some(1.0));
        assert_eq!(percentile_95(up_to(20)), Some(19.0));
        assert_eq!(percentile_95(up_to(60)), Some(57.0));
        assert_eq!(percentile_95(up_to(100)), Some(95.0));
    }

    /// Criterio de la 4.3: interrumpir y repetir da el mismo resultado.
    #[test]
    fn interrupting_and_repeating_gives_the_same_result() {
        let (_dir, mut db) = filled();
        // Falla a mitad de un tramo, con filas ya escritas en la transacción.
        db.execute_batch(
            "CREATE TEMP TRIGGER cut BEFORE INSERT ON net_1m WHEN NEW.iface_id = 2
             BEGIN SELECT RAISE(ABORT, 'corte'); END;",
        )
        .unwrap();
        assert!(advance(&mut db, NO_LIMIT).is_err());
        assert!(dump_aggregates(&db).iter().all(Vec::is_empty), "a medias");
        assert!(dump(&db, "SELECT until_ts FROM rollup_state").is_empty());
        db.execute_batch("DROP TRIGGER cut").unwrap();

        // De tramo en tramo, alternando los niveles.
        let mut chunks = 0;
        while advance_chunk(&mut db, &MINUTE).unwrap() | advance_chunk(&mut db, &HOUR).unwrap() {
            chunks += 1;
        }
        assert!(chunks > 3, "{chunks}");
        let by_chunks = dump_aggregates(&db);

        // Repetirlo todo encima de lo que ya hay.
        db.execute_batch("DELETE FROM rollup_state").unwrap();
        advance(&mut db, NO_LIMIT).unwrap();
        assert!(dump_aggregates(&db) == by_chunks, "al repetir cambió");

        // Y desde cero, de una vez.
        for table in AGGREGATES {
            db.execute_batch(&format!("DELETE FROM {table}")).unwrap();
        }
        db.execute_batch("DELETE FROM rollup_state").unwrap();
        advance(&mut db, NO_LIMIT).unwrap();
        assert!(dump_aggregates(&db) == by_chunks, "desde cero cambió");
    }

    /// La retención borra el origen antes que el agregado: rehacerlo con lo poco
    /// que quede no debe sustituirlo.
    #[test]
    fn an_aggregate_is_never_replaced_by_a_poorer_one() {
        let (_dir, mut db) = filled();
        advance(&mut db, NO_LIMIT).unwrap();
        let before = dump_aggregates(&db);
        db.execute_batch(
            "DELETE FROM system_raw WHERE ts % 60000 >= 10000;
             DELETE FROM disk_raw WHERE ts % 60000 >= 10000;
             DELETE FROM net_raw WHERE ts % 60000 >= 10000;
             DELETE FROM rollup_state;",
        )
        .unwrap();
        advance(&mut db, NO_LIMIT).unwrap();
        for (table, (before, after)) in before.iter().zip(dump_aggregates(&db)).enumerate() {
            let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
            // Solo pueden cambiar los minutos que ya tenían esas mismas muestras.
            let n = |rows: &[String]| -> Vec<String> {
                let index = if AGGREGATES[table].starts_with("system") {
                    1
                } else {
                    2
                };
                let field = |row: &String| row.split(' ').nth(index).unwrap().to_owned();
                rows.iter().map(field).collect()
            };
            assert_eq!(before.len(), after.len());
            assert_eq!(n(before), n(&after));
            assert_eq!(changed, 0, "{}", AGGREGATES[table]);
        }
    }

    /// Sin el dispositivo en la condición, cada minuto recorrería 48 h de filas.
    #[test]
    fn devices_are_read_by_primary_key() {
        let dir = TempDir::new();
        let db = open(&dir.db()).unwrap();
        for level in [&MINUTE, &HOUR] {
            for table in &TABLES {
                let sql = select_sql(level, table, &level.columns(table));
                let plan: Vec<String> = db
                    .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                    .unwrap()
                    .query_map([0, 1], |row| row.get(3))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                let search = format!("SEARCH {}_{}", table.name, level.source);
                assert!(plan.iter().any(|s| s.starts_with(&search)), "{plan:?}");
                assert!(plan.iter().all(|s| !s.contains("TEMP B-TREE")), "{plan:?}");
            }
        }
    }
}
