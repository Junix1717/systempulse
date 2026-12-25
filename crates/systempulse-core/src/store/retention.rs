//! Retención y vacuum incremental (tarea 4.4, `docs/PHASE4.md` §5).
//!
//! Borra de cada nivel lo que supera su plazo, **nunca** algo que el nivel
//! siguiente aún no haya agregado, y devuelve al disco el espacio que sobra. Todo
//! por tramos pequeños y con un tiempo máximo, para no retrasar la escritura.

use std::time::{Duration, Instant};

use rusqlite::{Connection, TransactionBehavior};
use tracing::info;

use super::Retention;
use super::rollup::{self, Level};

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;

/// Páginas libres que se dejan en el archivo (1 MB). La retención de cada hora
/// libera menos y las escrituras siguientes las reutilizan: devolverlas al disco
/// para volver a pedirlas solo lo desgastaría.
const SPARE_PAGES: i64 = 256;
/// Páginas que se devuelven en cada paso.
const VACUUM_STEP: i64 = 256;

/// Las tres tablas de un nivel, y el nivel que se calcula a partir de ellas.
struct Tier {
    suffix: &'static str,
    next: Option<&'static Level>,
    /// Cuánto se borra como máximo en una transacción.
    chunk_ms: i64,
}

const RAW: Tier = Tier {
    suffix: "raw",
    next: Some(&rollup::MINUTE),
    chunk_ms: 6 * HOUR_MS,
};
const MINUTE: Tier = Tier {
    suffix: "1m",
    next: Some(&rollup::HOUR),
    chunk_ms: 3 * DAY_MS,
};
const HOUR: Tier = Tier {
    suffix: "1h",
    next: None,
    chunk_ms: 90 * DAY_MS,
};

/// Aplica la retención y después el vacuum. Devuelve `false` si se agotó
/// `budget` antes de terminar: hay que volver a llamar.
///
/// `now_ms` es la hora de Windows.
pub(super) fn clean(
    connection: &mut Connection,
    keep: &Retention,
    now_ms: i64,
    budget: Duration,
) -> Result<bool, rusqlite::Error> {
    let start = Instant::now();
    let Some(now) = trusted_now(connection, now_ms)? else {
        return Ok(true); // Base vacía.
    };
    for (tier, keep) in [(&RAW, keep.raw), (&MINUTE, keep.minute), (&HOUR, keep.hour)] {
        let keep_ms = i64::try_from(keep.as_millis()).unwrap_or(i64::MAX);
        let Some(cutoff) = cutoff(connection, tier, now.saturating_sub(keep_ms))? else {
            continue;
        };
        let mut deleted = 0;
        let mut done = false;
        while !done && start.elapsed() < budget {
            match delete_chunk(connection, tier, cutoff)? {
                Some(rows) => deleted += rows,
                None => done = true,
            }
        }
        if deleted > 0 {
            info!(level = tier.suffix, deleted, "retención del historial");
        }
        if !done {
            return Ok(false);
        }
    }
    vacuum(connection, start, budget)
}

/// La hora con la que se decide qué ha caducado (riesgo F4-3).
///
/// Si el reloj se adelanta por error, todo parecería caducado. Por eso, mientras
/// el último hueco de más de un día tenga menos de un día de datos detrás, se usa
/// la hora anterior al hueco. También pasa al volver tras unos días sin abrir la
/// app: entonces solo se borra algo más tarde. Y nunca se va por delante del reloj,
/// por si quedaron filas de cuando estuvo adelantado.
fn trusted_now(connection: &Connection, now_ms: i64) -> Result<Option<i64>, rusqlite::Error> {
    let time = |sql: &str, ts: i64| -> Result<Option<i64>, rusqlite::Error> {
        connection.query_row(sql, [ts], |row| row.get(0))
    };
    let Some(newest) = time("SELECT max(ts) FROM system_raw WHERE ts <= ?1", i64::MAX)? else {
        return Ok(None);
    };
    let day_before = newest.saturating_sub(DAY_MS);
    let first = time("SELECT min(ts) FROM system_raw WHERE ts > ?1", day_before)?;
    let previous = time("SELECT max(ts) FROM system_raw WHERE ts <= ?1", day_before)?;
    let trusted = match (previous, first) {
        (Some(previous), Some(first)) if first - previous > DAY_MS => previous,
        (Some(_), _) => newest,
        // Menos de un día de datos: no hay nada con qué contrastar el reloj.
        (None, first) => first.unwrap_or(newest),
    };
    Ok(Some(trusted.min(now_ms)))
}

/// Hasta dónde se puede borrar de `tier` (exclusivo), o `None` si aún no se ha
/// agregado nada. Es un límite entre intervalos del nivel siguiente, para no dejar
/// minutos u horas a medias.
fn cutoff(
    connection: &Connection,
    tier: &Tier,
    expired: i64,
) -> Result<Option<i64>, rusqlite::Error> {
    let Some(next) = tier.next else {
        return Ok(Some(expired));
    };
    let aggregated = rollup::until(connection, next)?;
    Ok(aggregated.map(|until| next.floor(expired.min(until))))
}

/// Borra un tramo de las filas más antiguas, anteriores a `cutoff`. Devuelve
/// cuántas, o `None` si no quedaba ninguna.
fn delete_chunk(
    connection: &mut Connection,
    tier: &Tier,
    cutoff: i64,
) -> Result<Option<usize>, rusqlite::Error> {
    let suffix = tier.suffix;
    let oldest: Option<i64> = connection.query_row(
        &format!("SELECT min(ts) FROM system_{suffix} WHERE ts < ?1"),
        [cutoff],
        |row| row.get(0),
    )?;
    let Some(oldest) = oldest else {
        return Ok(None);
    };
    let to = cutoff.min(oldest.saturating_add(tier.chunk_ms));
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut deleted = 0;
    for sql in delete_sql(suffix) {
        deleted += transaction.execute(&sql, [to])?;
    }
    transaction.commit()?;
    Ok(Some(deleted))
}

/// Los dispositivos se enumeran para usar la clave (dispositivo, `ts`): sin ellos,
/// SQLite recorrería la tabla entera.
fn delete_sql(suffix: &str) -> [String; 3] {
    [
        format!("DELETE FROM system_{suffix} WHERE ts < ?1"),
        format!("DELETE FROM disk_{suffix} WHERE disk_id IN (SELECT id FROM disks) AND ts < ?1"),
        format!(
            "DELETE FROM net_{suffix} WHERE iface_id IN (SELECT id FROM interfaces) AND ts < ?1"
        ),
    ]
}

/// Devuelve al disco las páginas libres que pasen de [`SPARE_PAGES`], por pasos.
fn vacuum(
    connection: &Connection,
    start: Instant,
    budget: Duration,
) -> Result<bool, rusqlite::Error> {
    let free = || connection.pragma_query_value(None, "freelist_count", |row| row.get::<_, i64>(0));
    let before = free()?;
    let mut now = before;
    while now > SPARE_PAGES {
        if start.elapsed() >= budget {
            return Ok(false);
        }
        let pages = VACUUM_STEP.min(now - SPARE_PAGES);
        // SQLite libera una página por cada paso de la sentencia: hay que agotarla.
        let mut statement = connection.prepare(&format!("PRAGMA incremental_vacuum({pages})"))?;
        let mut rows = statement.query([])?;
        while rows.next()?.is_some() {}
        let left = free()?;
        if left >= now {
            break; // No avanza: insistir no serviría de nada.
        }
        now = left;
    }
    if now < before {
        info!(
            pages = before - now,
            "espacio del historial devuelto al disco"
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::super::open;
    use super::super::test_util::TempDir;
    use super::*;

    const NO_LIMIT: Duration = Duration::from_secs(600);
    const MINUTE_MS: i64 = 60_000;
    /// Una hora en punto cualquiera, para que las cuentas sean legibles.
    const NOW: i64 = 500_000 * HOUR_MS;

    fn keep(raw_hours: u64, minute_days: u64, hour_days: u64) -> Retention {
        let hours = |n| Duration::from_secs(n * 3600);
        Retention {
            raw: hours(raw_hours),
            minute: hours(minute_days * 24),
            hour: hours(hour_days * 24),
        }
    }

    /// Una fila en las tres tablas de `suffix` cada `step` ms, en `[from, to)`.
    fn fill(db: &Connection, suffix: &str, from: i64, to: i64, step: i64) {
        db.execute_batch(&format!(
            "BEGIN;
             INSERT OR IGNORE INTO disks VALUES (1, 'C:', ''), (2, 'D:', '');
             INSERT OR IGNORE INTO interfaces VALUES (1, 'a', 'Wi-Fi');
             CREATE TEMP TABLE t AS WITH RECURSIVE s(ts) AS
                (SELECT {from} UNION ALL SELECT ts + {step} FROM s WHERE ts + {step} < {to})
                SELECT ts FROM s;
             INSERT INTO system_{suffix} (ts, n, cpu_avg, mem_used_avg)
                SELECT ts, 5, 10.5, 1e9 FROM t;
             INSERT INTO disk_{suffix} (disk_id, ts, n, read_avg)
                SELECT id, ts, 5, 1.5 FROM disks, t;
             INSERT INTO net_{suffix} (iface_id, ts, n, rx_avg) SELECT 1, ts, 5, 1.5 FROM t;
             DROP TABLE t;
             COMMIT;"
        ))
        .unwrap();
    }

    fn set_until(db: &Connection, minute: i64, hour: i64) {
        db.execute(
            "INSERT OR REPLACE INTO rollup_state VALUES ('1m', ?1), ('1h', ?2)",
            [minute, hour],
        )
        .unwrap();
    }

    fn value(db: &Connection, sql: &str) -> Option<i64> {
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// `min(ts)` de las tres tablas de un nivel; deben coincidir.
    fn oldest(db: &Connection, suffix: &str) -> Option<i64> {
        let min = |table: &str| value(db, &format!("SELECT min(ts) FROM {table}_{suffix}"));
        let system = min("system");
        assert_eq!((min("disk"), min("net")), (system, system), "{suffix}");
        system
    }

    /// 100 h de ventanas crudas (cada minuto, para ir rápido), 60 días de minutos
    /// (cada 10) y 500 días de horas, todo agregado.
    fn filled(dir: &TempDir) -> Connection {
        let db = open(&dir.db()).unwrap();
        fill(&db, "raw", NOW - 100 * HOUR_MS, NOW, MINUTE_MS);
        fill(&db, "1m", NOW - 60 * DAY_MS, NOW, 10 * MINUTE_MS);
        fill(&db, "1h", NOW - 500 * DAY_MS, NOW, HOUR_MS);
        set_until(&db, NOW, NOW);
        db
    }

    /// Criterio de la 4.4: borra lo que está fuera de plazo y nada más.
    #[test]
    fn each_level_keeps_exactly_its_retention() {
        let dir = TempDir::new();
        let mut db = filled(&dir);
        assert!(clean(&mut db, &Retention::default(), NOW, NO_LIMIT).unwrap());
        // La última ventana es de hace un minuto, y el corte baja al minuto o a la
        // hora completa.
        assert_eq!(oldest(&db, "raw"), Some(NOW - 48 * HOUR_MS - MINUTE_MS));
        assert_eq!(
            oldest(&db, "1m"),
            Some(NOW - 30 * DAY_MS - HOUR_MS),
            "no deja horas a medias"
        );
        assert_eq!(oldest(&db, "1h"), Some(NOW - 365 * DAY_MS));
        let count = |sql: &str| value(&db, sql).unwrap();
        assert_eq!(count("SELECT count(*) FROM system_raw"), 48 * 60 + 1);
        assert_eq!(count("SELECT count(*) FROM disk_raw"), 2 * (48 * 60 + 1));
        assert_eq!(count("SELECT count(*) FROM system_1h"), 365 * 24);

        let changes = db.total_changes();
        assert!(clean(&mut db, &Retention::default(), NOW, NO_LIMIT).unwrap());
        assert_eq!(db.total_changes(), changes, "la segunda vez no hay nada");
    }

    /// Criterio de la 4.4: nada sin agregar, aunque esté fuera de plazo.
    #[test]
    fn rows_that_are_not_aggregated_yet_are_never_deleted() {
        let dir = TempDir::new();
        let mut db = filled(&dir);
        let (minute, hour) = (NOW - 90 * HOUR_MS, NOW - 50 * DAY_MS);
        set_until(&db, minute, hour);
        assert!(clean(&mut db, &Retention::default(), NOW, NO_LIMIT).unwrap());
        assert_eq!(oldest(&db, "raw"), Some(minute));
        assert_eq!(oldest(&db, "1m"), Some(hour));

        let dir = TempDir::new();
        let mut db = filled(&dir);
        db.execute_batch("DELETE FROM rollup_state").unwrap();
        assert!(clean(&mut db, &Retention::default(), NOW, NO_LIMIT).unwrap());
        assert_eq!(oldest(&db, "raw"), Some(NOW - 100 * HOUR_MS));
        assert_eq!(oldest(&db, "1m"), Some(NOW - 60 * DAY_MS));
    }

    /// Criterio de la 4.4: el archivo se reduce tras el vacuum.
    #[test]
    fn the_file_shrinks_and_stays_healthy() {
        let dir = TempDir::new();
        let db = filled(&dir);
        drop(db); // Cerrar vuelca el WAL: el tamaño es el real.
        let size = || std::fs::metadata(dir.db()).unwrap().len();
        let before = size();
        let mut db = open(&dir.db()).unwrap();
        assert!(clean(&mut db, &keep(24, 7, 90), NOW, NO_LIMIT).unwrap());
        let pragma = |db: &Connection, name: &str| value(db, &format!("PRAGMA {name}")).unwrap();
        assert!(pragma(&db, "freelist_count") <= SPARE_PAGES);
        let used = pragma(&db, "page_count") * pragma(&db, "page_size");
        let check: String = db
            .pragma_query_value(None, "integrity_check", |row| row.get(0))
            .unwrap();
        assert_eq!(check, "ok");
        drop(db);
        assert_eq!(i64::try_from(size()).unwrap(), used);
        assert!(size() < before / 2, "de {before} a {}", size());
    }

    /// Sin tiempo no se borra nada, y por partes se llega al mismo sitio.
    #[test]
    fn the_work_is_split_and_resumed() {
        let dir = TempDir::new();
        let mut db = filled(&dir);
        assert!(!clean(&mut db, &Retention::default(), NOW, Duration::ZERO).unwrap());
        assert_eq!(oldest(&db, "raw"), Some(NOW - 100 * HOUR_MS));
        let mut rounds = 0;
        while !clean(
            &mut db,
            &Retention::default(),
            NOW,
            Duration::from_millis(20),
        )
        .unwrap()
        {
            rounds += 1;
            assert!(rounds < 1000, "no avanza");
        }
        assert_eq!(oldest(&db, "raw"), Some(NOW - 48 * HOUR_MS - MINUTE_MS));
        assert_eq!(oldest(&db, "1h"), Some(NOW - 365 * DAY_MS));
    }

    /// Riesgo F4-3: un reloj adelantado un año no borra el historial.
    #[test]
    fn a_clock_ahead_does_not_delete_valid_data() {
        let dir = TempDir::new();
        let mut db = filled(&dir);
        let ahead = NOW + 365 * DAY_MS;
        fill(&db, "raw", ahead, ahead + 23 * HOUR_MS, MINUTE_MS);
        set_until(&db, ahead + 23 * HOUR_MS, ahead + 23 * HOUR_MS);
        let wrong = ahead + 23 * HOUR_MS;
        assert!(clean(&mut db, &Retention::default(), wrong, NO_LIMIT).unwrap());
        assert_eq!(oldest(&db, "raw"), Some(NOW - 48 * HOUR_MS - MINUTE_MS));

        // Corregido el reloj, la hora de Windows manda sobre las filas del futuro,
        // aunque sean más de un día.
        fill(&db, "raw", wrong, ahead + 60 * HOUR_MS, MINUTE_MS);
        fill(&db, "raw", NOW, NOW + 2 * HOUR_MS, MINUTE_MS);
        let right = NOW + 2 * HOUR_MS;
        assert!(clean(&mut db, &Retention::default(), right, NO_LIMIT).unwrap());
        assert_eq!(oldest(&db, "raw"), Some(right - 48 * HOUR_MS));
    }

    /// Usar la app un rato cada semana también acaba borrando lo antiguo.
    #[test]
    fn short_weekly_sessions_do_not_grow_forever() {
        let dir = TempDir::new();
        let mut db = open(&dir.db()).unwrap();
        for week in 0..10 {
            let start = NOW + week * 7 * DAY_MS;
            let end = start + 2 * HOUR_MS;
            fill(&db, "raw", start, end, MINUTE_MS);
            set_until(&db, end, end);
            assert!(clean(&mut db, &Retention::default(), end, NO_LIMIT).unwrap());
            let rows = value(&db, "SELECT count(*) FROM system_raw").unwrap();
            assert!(rows <= 240, "semana {week}: {rows}");
        }
    }

    #[test]
    fn an_empty_database_needs_no_cleaning() {
        let dir = TempDir::new();
        let mut db = open(&dir.db()).unwrap();
        assert!(clean(&mut db, &Retention::default(), NOW, NO_LIMIT).unwrap());
    }

    #[test]
    fn deletes_use_the_primary_key() {
        let dir = TempDir::new();
        let db = open(&dir.db()).unwrap();
        for tier in [&RAW, &MINUTE, &HOUR] {
            for (table, sql) in ["system", "disk", "net"]
                .iter()
                .zip(delete_sql(tier.suffix))
            {
                let plan: Vec<String> = db
                    .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                    .unwrap()
                    .query_map([0], |row| row.get(3))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                let search = format!("SEARCH {table}_{}", tier.suffix);
                assert!(plan.iter().any(|s| s.starts_with(&search)), "{plan:?}");
            }
        }
    }
}
