//! Muestra en la consola lo que mide el recolector de CPU, una vez por segundo,
//! para compararlo a ojo con el Administrador de tareas (pestaña Rendimiento → CPU).
//! La «Velocidad» del Administrador de tareas es la nominal; la efectiva es una
//! estimación que refleja el turbo y el throttling. Para una comparación
//! segundo a segundo, `scripts/cpu-compare.ps1` (ver `docs/TESTING.md`).
//!
//! ```powershell
//! cargo run -p systempulse-core --example cpu_probe -- 30
//! ```
//!
//! El primer argumento es el número de muestras (30 por defecto) y el segundo,
//! opcional, el intervalo en milisegundos (1000 por defecto; con 300 se
//! reproducen más a menudo los fallos de PDH con batería). Al final resume de
//! dónde salió el uso total: PDH, el respaldo `GetSystemTimes` (tarea 3.10) o
//! ninguno.

// Es una herramienta de consola: escribir en stdout es su propósito.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() {
    use std::time::{Duration, Instant};

    use systempulse_core::collect::{Collector, CpuCollector, SampleContext, static_info};
    use systempulse_core::model::CpuUsageSource;

    let seconds: u32 = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse().ok())
        .unwrap_or(30);
    let interval = Duration::from_millis(
        std::env::args()
            .nth(2)
            .and_then(|arg| arg.parse().ok())
            .filter(|&ms| ms > 0)
            .unwrap_or(1000),
    );

    match static_info() {
        Ok(info) => {
            println!("CPU:        {}", info.cpu_model);
            println!(
                "Núcleos:    {} físicos, {} lógicos",
                show(info.physical_cores),
                info.logical_cores
            );
            println!("Base:       {} MHz", show(info.base_freq_mhz));
            println!("Base/CPU:   {:?}", info.per_core_base_mhz);
            println!("Windows:    {}", show(info.os_version));
            println!();
        }
        Err(err) => eprintln!("static_info: {err}"),
    }

    let mut collector = match CpuCollector::new() {
        Ok(collector) => collector,
        Err(err) => {
            eprintln!("CpuCollector::new: {err}");
            std::process::exit(1);
        }
    };

    let (mut from_pdh, mut from_fallback, mut missing, mut errors) = (0u32, 0u32, 0u32, 0u32);

    // Temporización por deadline, como hará el sampler: t0 + N·intervalo.
    let start = Instant::now();
    for n in 1..=seconds {
        let deadline = start + interval * n;
        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        match collector.collect(&SampleContext::now()) {
            Ok(m) => {
                let cores: Vec<String> = m
                    .per_core_pct
                    .iter()
                    .map(|pct| pct.map_or_else(|| "--".to_owned(), |pct| format!("{pct:.0}")))
                    .collect();
                let source = match m.total_source {
                    Some(CpuUsageSource::Pdh) => {
                        from_pdh += 1;
                        "pdh     "
                    }
                    Some(CpuUsageSource::SystemTimes) => {
                        from_fallback += 1;
                        "respaldo"
                    }
                    None => {
                        missing += 1;
                        "--      "
                    }
                };
                println!(
                    "{n:>3}s  uso {:>5} % ({source})  velocidad nominal {:>5} MHz  efectiva (estimada) {:>5} MHz  por núcleo [{}]",
                    m.total_pct
                        .map_or_else(|| "--".to_owned(), |pct| format!("{pct:.1}")),
                    show(m.nominal_freq_mhz),
                    show(m.effective_freq_mhz),
                    cores.join(" ")
                );
            }
            Err(err) => {
                errors += 1;
                eprintln!("{n:>3}s  error: {err}");
            }
        }
    }
    println!(
        "\nresumen: {seconds} muestras; uso total de PDH {from_pdh}, del respaldo GetSystemTimes {from_fallback}, sin valor {missing}; errores {errors}"
    );
}

#[cfg(windows)]
fn show<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "no disponible".to_owned(), |value| value.to_string())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("cpu_probe solo funciona en Windows");
}
