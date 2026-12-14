//! Ejecuta el sampler con los recolectores reales y mide su temporización
//! (criterio de aceptación de la tarea 2.8: 10 min a 1 Hz sin retraso
//! **acumulado** > 50 ms).
//!
//! ```powershell
//! cargo run --release -p systempulse-core --example sampler_probe -- 600
//! ```
//!
//! El argumento son los segundos (60 por defecto). Cada minuto escribe los
//! contadores, y cada ciclo de más de 100 ms en cuanto ocurre. Al final:
//!
//! - **deriva** = retraso medio del último minuto − el del primero. Es lo que
//!   pide el criterio: si la temporización arrastrara retrasos, crecería sin
//!   parar. Termina con código 1 si pasa de 50 ms o se saltó algún plazo.
//! - **fluctuación máxima**: el peor despertar de un ciclo aislado (planificador
//!   de Windows, temporizador de ~15,6 ms). Solo se informa.

// Es una herramienta de consola: escribir en stdout es su propósito.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() {
    use std::time::{Duration, Instant};

    use systempulse_core::engine::{Sampler, SamplerConfig, SystemSource};

    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let config = SamplerConfig::default();
    let sampler = match Sampler::spawn(config, SystemSource::new) {
        Ok(sampler) => sampler,
        Err(err) => {
            eprintln!("no se pudo arrancar el sampler: {err}");
            std::process::exit(2);
        }
    };
    let start = Instant::now();
    let mut rx = sampler.subscribe();
    // Retraso de cada ciclo respecto a su plazo, en ms.
    let mut lateness: Vec<f64> = Vec::new();
    let mut last_report = Instant::now();
    println!(
        "sampler a {} ms durante {seconds} s",
        config.interval.as_millis()
    );
    while start.elapsed() < Duration::from_secs(seconds) {
        let Ok(snapshot) = rx.blocking_recv() else {
            break;
        };
        let stats = sampler.stats();
        lateness.push(stats.last_lateness.as_secs_f64() * 1e3);
        if stats.last_cycle > Duration::from_millis(100) {
            println!(
                "  ciclo {} lento: {:.1} ms",
                lateness.len(),
                stats.last_cycle.as_secs_f64() * 1e3
            );
        }
        if last_report.elapsed() >= Duration::from_secs(60) {
            last_report = Instant::now();
            println!(
                "{:>4} s  ciclos {}  saltados {}  fallidos {}  retraso último {:.1} ms (máx {:.1})  ciclo máx {:.1} ms  CPU {:?} %",
                start.elapsed().as_secs(),
                stats.cycles,
                stats.skipped,
                stats.failed,
                stats.last_lateness.as_secs_f64() * 1e3,
                stats.max_lateness.as_secs_f64() * 1e3,
                stats.max_cycle.as_secs_f64() * 1e3,
                snapshot.cpu.total_pct.map(|c| (c * 10.0).round() / 10.0),
            );
        }
    }
    let stats = sampler.stats();
    let elapsed = start.elapsed();
    sampler.shutdown();

    let window = lateness.len().clamp(1, 60);
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len().max(1) as f64;
    let first = mean(&lateness[..window.min(lateness.len())]);
    let last = mean(&lateness[lateness.len().saturating_sub(window)..]);
    let drift = last - first;
    println!(
        "fin: {} snapshots en {:.1} s; saltados {}; fallidos {}",
        lateness.len(),
        elapsed.as_secs_f64(),
        stats.skipped,
        stats.failed
    );
    println!(
        "retraso medio: primer minuto {first:.1} ms, último minuto {last:.1} ms -> deriva {drift:+.1} ms"
    );
    println!(
        "fluctuación máxima de un ciclo {:.1} ms; ciclo más lento {:.1} ms",
        stats.max_lateness.as_secs_f64() * 1e3,
        stats.max_cycle.as_secs_f64() * 1e3
    );
    let ok = drift < 50.0 && stats.skipped == 0;
    println!(
        "{}",
        if ok {
            "OK: sin retraso acumulado > 50 ms ni plazos saltados"
        } else {
            "FALLO: deriva > 50 ms o plazos saltados"
        }
    );
    if !ok {
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("sampler_probe solo funciona en Windows");
}
