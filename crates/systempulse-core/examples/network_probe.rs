//! Muestra lo que mide el recolector de red, una vez por segundo.
//!
//! ```powershell
//! cargo run -p systempulse-core --example network_probe -- 10
//! cargo run -p systempulse-core --example network_probe -- 10 --raw
//! ```
//!
//! El primer argumento es el número de muestras (10 por defecto). Con `--raw`
//! escribe una línea `clave=valor` por interfaz y muestra, con la hora Unix en
//! ms, para `scripts/network-compare.ps1`. El nombre y el adaptador van al
//! final porque pueden tener espacios.

// Es una herramienta de consola: escribir en stdout es su propósito.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() {
    use std::thread;
    use std::time::{Duration, Instant};

    use systempulse_core::collect::{Collector, NetworkCollector, SampleContext};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let samples: u32 = args.first().and_then(|n| n.parse().ok()).unwrap_or(10);
    let raw = args.iter().any(|arg| arg == "--raw");
    let rate = |v: Option<f64>| v.map_or_else(|| "null".to_owned(), |v| format!("{v:.0}"));
    // El Administrador de tareas muestra la red en bits por segundo.
    let kbps = |v: Option<f64>| {
        v.map_or_else(
            || "--".to_owned(),
            |v| format!("{:.0} Kbps", v * 8.0 / 1000.0),
        )
    };

    let mut collector = match NetworkCollector::new() {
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
            Ok(interfaces) if interfaces.is_empty() => {
                println!("{n:>3}s  sin interfaces físicas activas")
            }
            Ok(interfaces) => {
                for i in interfaces {
                    if raw {
                        println!(
                            "ts={} id={} rx_bps={} tx_bps={} rx_total={} tx_total={} name={} adapter={}",
                            ctx.ts_ms,
                            i.id,
                            rate(i.rx_bps),
                            rate(i.tx_bps),
                            i.rx_total_bytes,
                            i.tx_total_bytes,
                            i.name.replace(' ', "_"),
                            i.adapter.replace(' ', "_"),
                        );
                    } else {
                        println!(
                            "{n:>3}s  {} ({})  recibir {}  enviar {}  totales {} / {} MB",
                            i.name,
                            i.adapter,
                            kbps(i.rx_bps),
                            kbps(i.tx_bps),
                            i.rx_total_bytes / 1_048_576,
                            i.tx_total_bytes / 1_048_576,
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
    eprintln!("network_probe solo funciona en Windows");
}
