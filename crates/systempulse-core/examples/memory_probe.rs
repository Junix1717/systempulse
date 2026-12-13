//! Muestra lo que mide el recolector de memoria, una vez por segundo.
//!
//! ```powershell
//! cargo run -p systempulse-core --example memory_probe -- 5
//! cargo run -p systempulse-core --example memory_probe -- 1 --raw
//! ```
//!
//! El primer argumento es el número de muestras (5 por defecto). Con `--raw`
//! escribe `clave=bytes` en una línea, para `scripts/memory-compare.ps1`.

// Es una herramienta de consola: escribir en stdout es su propósito.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() {
    use std::thread;
    use std::time::{Duration, Instant};

    use systempulse_core::collect::{Collector, MemoryCollector, SampleContext};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let samples: u32 = args.first().and_then(|n| n.parse().ok()).unwrap_or(5);
    let raw = args.iter().any(|arg| arg == "--raw");
    let gb = |bytes: u64| format!("{:.2} GB", bytes as f64 / f64::from(1u32 << 30));
    let opt = |bytes: Option<u64>| bytes.map_or_else(|| "--".to_owned(), gb);

    let mut collector = MemoryCollector::new();
    let start = Instant::now();
    for n in 1..=samples {
        match collector.collect(&SampleContext::now()) {
            Ok(m) if raw => println!(
                "total={} available={} used={} commit={} commit_limit={} pagefile_used={} pagefile_total={}",
                m.total_bytes,
                m.available_bytes,
                m.used_bytes,
                m.commit_used_bytes,
                m.commit_limit_bytes,
                m.pagefile_used_bytes
                    .map_or_else(|| "null".to_owned(), |b| b.to_string()),
                m.pagefile_total_bytes
                    .map_or_else(|| "null".to_owned(), |b| b.to_string()),
            ),
            Ok(m) => println!(
                "{n:>3}  en uso {} / {}  disponible {}  confirmada {} / {}  paginación {} / {}",
                gb(m.used_bytes),
                gb(m.total_bytes),
                gb(m.available_bytes),
                gb(m.commit_used_bytes),
                gb(m.commit_limit_bytes),
                opt(m.pagefile_used_bytes),
                opt(m.pagefile_total_bytes),
            ),
            Err(err) => eprintln!("{n:>3}  error: {err}"),
        }
        if n < samples {
            // Temporización por deadline, como el sampler.
            let next = start + Duration::from_secs(u64::from(n));
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("memory_probe solo funciona en Windows");
}
