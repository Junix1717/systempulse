//! Vigila la lista de volúmenes con el sampler real a 1 Hz y avisa cuando
//! aparece o desaparece uno (prueba del pendrive USB, tarea 2.5).
//!
//! ```powershell
//! cargo run --release -p systempulse-core --example disk_watch -- 90
//! ```
//!
//! Durante los N segundos (90 por defecto): conectar el pendrive, esperar unos
//! segundos y quitarlo. Termina antes si ya vio el volumen aparecer y
//! desaparecer. No escribe nada en ningún volumen. Termina con código 1
//! si no vio un volumen aparecer **y** desaparecer, si algún ciclo falló o si
//! se saltó algún plazo.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(windows)]
fn main() {
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use systempulse_core::engine::{Sampler, SamplerConfig, SystemSource};
    use systempulse_core::model::DiskMetrics;

    fn gb(bytes: Option<u64>) -> String {
        bytes.map_or_else(|| "?".to_owned(), |b| format!("{:.1} GB", b as f64 / 1e9))
    }

    fn describe(disk: &DiskMetrics) -> String {
        format!(
            "{} etiqueta {:?}, {:?}, {}, {} libres de {}",
            disk.mount_point,
            disk.label,
            disk.kind,
            disk.file_system,
            gb(disk.available_bytes),
            gb(disk.total_bytes),
        )
    }

    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse().ok())
        .unwrap_or(90);
    let sampler = Sampler::spawn(SamplerConfig::default(), SystemSource::new)
        .expect("no se pudo arrancar el sampler");
    let mut rx = sampler.subscribe();
    let start = Instant::now();

    let mut known: BTreeMap<String, DiskMetrics> = BTreeMap::new();
    let (mut appeared, mut disappeared) = (0u32, 0u32);
    let mut first = true;
    let mut settle = 0u32;
    println!("vigilando volúmenes durante {seconds} s: conecta el pendrive, espera y quítalo");

    while start.elapsed() < Duration::from_secs(seconds) {
        let snapshot = match rx.blocking_recv() {
            Ok(snapshot) => snapshot,
            Err(err) => {
                eprintln!("receptor: {err}");
                continue;
            }
        };
        let t = start.elapsed().as_secs_f64();
        let current: BTreeMap<String, DiskMetrics> = snapshot
            .disks
            .iter()
            .map(|disk| (disk.id.clone(), disk.clone()))
            .collect();
        if first {
            for disk in current.values() {
                println!("{t:6.1} s  inicial      {}", describe(disk));
            }
            first = false;
        } else {
            for (id, disk) in &current {
                if !known.contains_key(id) {
                    appeared += 1;
                    println!("{t:6.1} s  APARECE      {}", describe(disk));
                }
            }
            for (id, disk) in &known {
                if !current.contains_key(id) {
                    disappeared += 1;
                    println!("{t:6.1} s  DESAPARECE   {}", disk.mount_point);
                }
            }
            // Las tasas de un volumen nuevo empiezan en `None` y llegan al ciclo siguiente.
            for (id, disk) in &current {
                if let Some(previous) = known.get(id)
                    && previous.read_bps.is_none()
                    && disk.read_bps.is_some()
                    && id != "C:"
                {
                    println!(
                        "{t:6.1} s  tasas de E/S de {} disponibles (lectura {:.0} B/s)",
                        disk.mount_point,
                        disk.read_bps.unwrap_or_default()
                    );
                }
            }
        }
        known = current;
        // Visto el ciclo completo, se observan 3 s más y se termina.
        if appeared >= 1 && disappeared >= 1 {
            settle += 1;
            if settle > 3 {
                break;
            }
        }
    }

    let stats = sampler.stats();
    sampler.shutdown();
    println!(
        "fin: {} ciclos, {} fallidos, {} plazos saltados; volúmenes aparecidos {appeared}, desaparecidos {disappeared}",
        stats.cycles, stats.failed, stats.skipped
    );
    println!(
        "ciclo más lento {:.1} ms",
        stats.max_cycle.as_secs_f64() * 1e3
    );
    let ok = appeared >= 1 && disappeared >= 1 && stats.failed == 0 && stats.skipped == 0;
    println!(
        "{}",
        if ok {
            "OK: el volumen apareció y desapareció sin fallos"
        } else {
            "FALLO: revisa la salida"
        }
    );
    std::process::exit(i32::from(!ok));
}

#[cfg(not(windows))]
fn main() {}
