//! Muestra lo que mide el recolector de procesos.
//!
//! ```powershell
//! cargo run -p systempulse-core --example process_probe -- 5
//! cargo run -p systempulse-core --example process_probe -- 3 --raw
//! cargo run -p systempulse-core --example process_probe -- --detail
//! ```
//!
//! - Por defecto: cada segundo, los 8 procesos con más CPU y la suma de todos
//!   frente al CPU total de PDH.
//! - `--raw`: por cada muestra, una línea `sample` con la suma y el total; en la
//!   última, además, una línea `clave=valor` por proceso, para
//!   `scripts/process-compare.ps1`. El nombre va al final (puede tener espacios).
//! - `--detail`: pide el detalle de todos los procesos y cuenta cuántos llegan
//!   incompletos por falta de permisos.

// Es una herramienta de consola: escribir en stdout es su propósito.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() {
    use std::thread;
    use std::time::{Duration, Instant};

    use systempulse_core::collect::{
        Collector, CpuCollector, ProcessCollector, SampleContext, process_detail,
    };

    let args: Vec<String> = std::env::args().skip(1).collect();
    let samples: u32 = args.first().and_then(|n| n.parse().ok()).unwrap_or(5);
    let raw = args.iter().any(|arg| arg == "--raw");

    let mut processes = match ProcessCollector::new() {
        Ok(collector) => collector,
        Err(err) => {
            eprintln!("no se pudo crear el recolector: {err}");
            return;
        }
    };

    if args.iter().any(|arg| arg == "--detail") {
        let list = processes.collect(&SampleContext::now()).unwrap_or_default();
        let start = Instant::now();
        let details: Vec<_> = list
            .iter()
            .filter_map(|p| process_detail(p.pid).ok().flatten())
            .collect();
        let partial: Vec<String> = details
            .iter()
            .filter(|d| d.partial)
            .map(|d| d.name.clone())
            .collect();
        println!(
            "{} procesos, {} detalles en {:?}; {} incompletos (sin ruta o usuario)",
            list.len(),
            details.len(),
            start.elapsed(),
            partial.len()
        );
        println!(
            "con ruta: {}, con usuario: {}, con padre vivo: {}, con hora de inicio: {}",
            details.iter().filter(|d| d.exe_path.is_some()).count(),
            details.iter().filter(|d| d.user.is_some()).count(),
            details.iter().filter(|d| d.parent_pid.is_some()).count(),
            details.iter().filter(|d| d.start_time_ms.is_some()).count(),
        );
        let mut names = partial;
        names.sort();
        names.dedup();
        println!("incompletos: {}", names.join(", "));
        return;
    }

    let mut cpu = CpuCollector::new().ok();
    if let Some(cpu) = cpu.as_mut() {
        let _ = cpu.collect(&SampleContext::now());
    }
    let start = Instant::now();
    for n in 1..=samples {
        let next = start + Duration::from_secs(u64::from(n));
        thread::sleep(next.saturating_duration_since(Instant::now()));
        let ctx = SampleContext::now();
        let started = Instant::now();
        let list = match processes.collect(&ctx) {
            Ok(list) => list,
            Err(err) => {
                eprintln!("{n:>3}s  error: {err}");
                continue;
            }
        };
        let took = started.elapsed();
        let total = cpu
            .as_mut()
            .and_then(|cpu| cpu.collect(&SampleContext::now()).ok())
            .and_then(|m| m.total_pct);
        let sum: f32 = list.iter().filter_map(|p| p.cpu_pct).sum();
        if raw {
            let total = total.map_or_else(|| "null".to_owned(), |t| format!("{t:.2}"));
            println!(
                "sample ts={} count={} sum={sum:.2} total={total} ms={}",
                ctx.ts_ms,
                list.len(),
                took.as_millis()
            );
            if n == samples {
                for p in &list {
                    let cpu = p
                        .cpu_pct
                        .map_or_else(|| "null".to_owned(), |c| format!("{c:.2}"));
                    println!(
                        "ts={} pid={} cpu={cpu} mem={} name={}",
                        ctx.ts_ms, p.pid, p.memory_bytes, p.name
                    );
                }
            }
            continue;
        }
        let total = total.map_or_else(|| "--".to_owned(), |t| format!("{t:.1} %"));
        println!(
            "{n:>3}s  {} procesos en {took:?}; suma CPU {sum:.1} % (total PDH {total})",
            list.len()
        );
        let mut top: Vec<_> = list.iter().filter(|p| p.cpu_pct.is_some()).collect();
        top.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for p in top.iter().take(8) {
            println!(
                "       {:>6}  {:<32} {:>5.1} %  {:>8.1} MB",
                p.pid,
                p.name,
                p.cpu_pct.unwrap_or_default(),
                p.memory_bytes as f64 / 1_048_576.0
            );
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("process_probe solo funciona en Windows");
}
