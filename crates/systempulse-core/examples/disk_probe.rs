//! Muestra lo que mide el recolector de discos, una vez por segundo.
//!
//! ```powershell
//! cargo run -p systempulse-core --example disk_probe -- 10
//! cargo run -p systempulse-core --example disk_probe -- 10 --raw
//! ```
//!
//! El primer argumento es el número de muestras (10 por defecto). Con `--raw`
//! escribe una línea `clave=valor` por volumen y muestra, con la hora Unix en
//! ms, para `scripts/disk-compare.ps1`.

// Es una herramienta de consola: escribir en stdout es su propósito.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() {
    use std::thread;
    use std::time::{Duration, Instant};

    use systempulse_core::collect::{Collector, DiskCollector, SampleContext};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let samples: u32 = args.first().and_then(|n| n.parse().ok()).unwrap_or(10);
    let raw = args.iter().any(|arg| arg == "--raw");
    let num = |v: Option<u64>| v.map_or_else(|| "null".to_owned(), |v| v.to_string());
    let rate = |v: Option<f64>| v.map_or_else(|| "null".to_owned(), |v| format!("{v:.0}"));
    let mb_s = |v: Option<f64>| {
        v.map_or_else(
            || "--".to_owned(),
            |v| format!("{:.1} MB/s", v / 1_048_576.0),
        )
    };
    let gb = |v: Option<u64>| {
        v.map_or_else(
            || "--".to_owned(),
            |v| format!("{:.1} GB", v as f64 / 1_073_741_824.0),
        )
    };

    let mut collector = match DiskCollector::new() {
        Ok(collector) => collector,
        Err(err) => {
            eprintln!("no se pudo crear el recolector: {err}");
            return;
        }
    };
    let start = Instant::now();
    for n in 1..=samples {
        let next = start + Duration::from_secs(u64::from(n));
        thread::sleep(next.saturating_duration_since(Instant::now()));
        let ctx = SampleContext::now();
        match collector.collect(&ctx) {
            Ok(disks) => {
                for d in disks {
                    if raw {
                        println!(
                            "ts={} id={} kind={:?} fs={} total={} available={} read_bps={} write_bps={}",
                            ctx.ts_ms,
                            d.id,
                            d.kind,
                            d.file_system,
                            num(d.total_bytes),
                            num(d.available_bytes),
                            rate(d.read_bps),
                            rate(d.write_bps),
                        );
                    } else {
                        println!(
                            "{n:>3}s  {:<4} {:<10} {:?} {}  libre {} de {}  lectura {}  escritura {}",
                            d.id,
                            d.label,
                            d.kind,
                            d.file_system,
                            gb(d.available_bytes),
                            gb(d.total_bytes),
                            mb_s(d.read_bps),
                            mb_s(d.write_bps),
                        );
                    }
                }
            }
            Err(err) => eprintln!("{n:>3}s  error: {err}"),
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("disk_probe solo funciona en Windows");
}
