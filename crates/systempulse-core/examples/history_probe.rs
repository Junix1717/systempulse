//! Mide cuánto tarda cada rango del historial con la base llena, en caliente y en
//! frío (criterio de la tarea 4.5: < 200 ms).
//!
//! ```powershell
//! cargo run --release -p systempulse-core --example history_probe -- <carpeta>
//! ```
//!
//! Crea en la carpeta una base sintética con toda la retención por defecto (48 h,
//! 30 días y 365 días, con 2 unidades y 2 interfaces) si no existe. Con `--only-read`
//! no purga nada y hace una sola pasada: para medir justo después de reiniciar. En ese
//! caso solo la primera consulta, la de 30 días, encuentra el disco frío.
//!
//! «En frío» = se abre antes el archivo con `FILE_FLAG_NO_BUFFERING`, que hace que
//! Windows suelte sus páginas de la caché del sistema.

// Es una herramienta de consola: escribir en stdout es su propósito.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::PathBuf;
    use std::time::Duration;

    use systempulse_core::model::HistoryRange;

    let mut args = std::env::args().skip(1);
    // Sin la carpeta, `--only-read` no debe tomarse por una.
    let dir = args.next().filter(|arg| !arg.starts_with('-'));
    let Some(dir) = dir.map(PathBuf::from) else {
        eprintln!("uso: history_probe <carpeta> [--only-read]");
        std::process::exit(2);
    };
    let only_read = args.next().as_deref() == Some("--only-read");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("history-probe.db");
    // Hora fija: la base sirve también otro día.
    let now: u64 = 1_800_000_000_000;
    if !path.exists() {
        fill(&path, now)?;
    }
    println!(
        "base: {:.1} MB",
        std::fs::metadata(&path)?.len() as f64 / 1e6
    );

    let ranges = [
        HistoryRange::Hour,
        HistoryRange::Day,
        HistoryRange::Week,
        HistoryRange::Month,
    ];
    if only_read {
        // Primero el rango que más lee: deja el archivo en la caché para los demás.
        for range in ranges.into_iter().rev() {
            let (ms, bytes) = run(&path, range, now)?;
            println!("{range:?}: {ms:.1} ms, {} KB de JSON", bytes / 1024);
        }
        return Ok(());
    }
    for range in ranges {
        let mut cold = Vec::new();
        let mut warm = Vec::new();
        let mut bytes = 0;
        for _ in 0..10 {
            purge(&path)?;
            cold.push(run(&path, range, now)?.0);
            let (ms, size) = run(&path, range, now)?;
            warm.push(ms);
            bytes = size;
            std::thread::sleep(Duration::from_millis(50));
        }
        for times in [&mut cold, &mut warm] {
            times.sort_by(f64::total_cmp);
        }
        println!(
            "{range:?}: frío {:.1} ms (peor {:.1}), caliente {:.1} ms (peor {:.1}), {} KB de JSON",
            cold[5],
            cold[9],
            warm[5],
            warm[9],
            bytes / 1024
        );
    }
    Ok(())
}

/// Una consulta con una unidad y una interfaz elegidas, el caso que más tablas lee.
/// Devuelve los milisegundos y el tamaño del JSON.
#[cfg(windows)]
fn run(
    path: &std::path::Path,
    range: systempulse_core::model::HistoryRange,
    now: u64,
) -> Result<(f64, usize), Box<dyn std::error::Error>> {
    use systempulse_core::store::{DEFAULT_WINDOW, HistoryQuery, history};

    let query = HistoryQuery {
        range,
        disk: Some(1),
        network: Some(1),
    };
    let start = std::time::Instant::now();
    let result = history(path, &query, DEFAULT_WINDOW, now)?;
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    assert!(result.cpu.stats.p95.is_some(), "sin datos");
    Ok((ms, serde_json::to_string(&result)?.len()))
}

/// Saca el archivo de la caché de Windows.
#[cfg(windows)]
fn purge(path: &std::path::Path) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_NO_BUFFERING)
        .open(path)
        .map(drop)
}

/// Llena la base hora a hora, de la más vieja a la más nueva y en todas las tablas
/// a la vez, como la app: así las páginas quedan igual de repartidas por el archivo,
/// que es lo que cuesta leer en frío.
#[cfg(windows)]
fn fill(path: &std::path::Path, now: u64) -> Result<(), Box<dyn std::error::Error>> {
    const HOUR: u64 = 3_600_000;
    // (nivel, paso, horas que se conservan)
    let levels = [
        ("raw", 5_000, 48),
        ("1m", 60_000, 30 * 24),
        ("1h", HOUR, 365 * 24),
    ];
    let mut db = systempulse_core::store::open(path)?;
    db.execute_batch(
        "INSERT INTO disks VALUES (1, 'C:', 'Windows'), (2, 'D:', 'Datos');
         INSERT INTO interfaces VALUES (1, 'a', 'Wi-Fi'), (2, 'b', 'Ethernet');",
    )?;
    let mut statements = Vec::new();
    for (level, step, hours) in levels {
        for (table, device, metrics) in [
            (
                "system",
                None,
                &[
                    "cpu",
                    "mem_used",
                    "disk_read",
                    "disk_write",
                    "net_rx",
                    "net_tx",
                ][..],
            ),
            ("disk", Some("disk_id"), &["read", "write"][..]),
            ("net", Some("iface_id"), &["rx", "tx"][..]),
        ] {
            // Las mismas columnas que escribe la app: el tamaño de la fila cuenta.
            let mut columns = Vec::new();
            for metric in metrics {
                columns.extend([format!("{metric}_avg"), format!("{metric}_max")]);
                if level != "raw" && ["cpu", "mem_used"].contains(metric) {
                    columns.push(format!("{metric}_min"));
                }
                if level == "1h" {
                    columns.push(format!("{metric}_p95"));
                }
            }
            if table == "system" {
                let rest = ["freq_avg", "mem_total", "commit_avg", "commit_limit"];
                columns.extend(rest.map(str::to_owned));
            }
            let values = columns.iter().map(|column| match column.as_str() {
                "mem_used_max" | "mem_total" | "commit_limit" => "abs(random() % 16000000000)",
                _ => "abs(random() % 100000000) / 7.0",
            });
            let (key, id, from) = match device {
                None => (String::new(), "", ""),
                Some(name) => (format!("{name}, "), "id, ", "disks, "),
            };
            let sql = format!(
                "WITH RECURSIVE s(ts) AS
                    (SELECT ?1 UNION ALL SELECT ts + {step} FROM s WHERE ts + {step} < ?1 + {HOUR})
                 INSERT INTO {table}_{level} ({key}ts, n, {})
                 SELECT {id}ts, 5, {} FROM {from}s",
                columns.join(", "),
                values.collect::<Vec<_>>().join(", "),
            );
            statements.push((hours, sql));
        }
    }
    let transaction = db.transaction()?;
    for hours_ago in (1..=365 * 24).rev() {
        let start = i64::try_from(now / HOUR * HOUR - hours_ago * HOUR)?;
        for (hours, sql) in &statements {
            if hours_ago <= *hours {
                transaction.prepare_cached(sql)?.execute([start])?;
            }
        }
    }
    transaction.commit()?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
