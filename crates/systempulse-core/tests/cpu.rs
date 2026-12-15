//! Pruebas de integración del recolector de CPU con datos **reales** del equipo
//! (criterio de aceptación de la tarea 2.3).

#![cfg(windows)]

use std::thread;
use std::time::Duration;

use systempulse_core::collect::{Collector, CpuCollector, SampleContext, static_info};

fn logical_processors() -> usize {
    thread::available_parallelism().unwrap().get()
}

/// PDH a veces no puede calcular `% Processor Time`: devuelve
/// `PDH_CALC_NEGATIVE_DENOMINATOR` (0x800007D6) en todas las consultas a la vez,
/// también con el objeto `Processor`, mientras `GetSystemTimes` no muestra
/// ninguna anomalía. Visto el 2026-12-14 en el 4–8 % de las lecturas con el
/// equipo funcionando con batería, y en ninguna de 300 enchufado. El recolector da esa muestra como `None`,
/// según la convención; las pruebas toleran huecos aislados, pero no frecuentes.
const MAX_INVALID_SHARE: f64 = 0.25;

#[test]
fn cpu_collector_reads_real_metrics() {
    let mut collector = CpuCollector::new().expect("contadores PDH de CPU");
    let mut samples = vec![];
    for _ in 0..6 {
        thread::sleep(Duration::from_millis(500));
        samples.push(collector.collect(&SampleContext::now()).unwrap());
    }

    let totals: Vec<f32> = samples.iter().filter_map(|m| m.total_pct).collect();
    assert!(!totals.is_empty(), "sin uso total en 6 muestras");
    for total in &totals {
        assert!((0.0..=100.0).contains(total), "uso total {total}");
    }

    // Una muestra no válida llega sin lista por núcleo; las demás traen un
    // valor por procesador lógico. Con batería, un núcleo concreto puede pasar
    // segundos sin valor válido (visto: la CPU 3 en 6 muestras seguidas), así
    // que se exige un valor a la mayoría de los núcleos, no a todos.
    let per_core: Vec<&Vec<Option<f32>>> = samples
        .iter()
        .map(|m| &m.per_core_pct)
        .filter(|cores| !cores.is_empty())
        .collect();
    assert!(!per_core.is_empty(), "sin uso por núcleo en 6 muestras");
    for cores in &per_core {
        assert_eq!(cores.len(), logical_processors(), "{cores:?}");
    }
    let mut cores_with_value = 0;
    for cpu in 0..logical_processors() {
        let values: Vec<f32> = per_core.iter().filter_map(|cores| cores[cpu]).collect();
        if !values.is_empty() {
            cores_with_value += 1;
        }
        for pct in values {
            assert!((0.0..=100.0).contains(&pct), "CPU {cpu}: {pct}");
        }
    }
    assert!(
        cores_with_value * 2 >= logical_processors(),
        "solo {cores_with_value} núcleos con valor: {per_core:?}"
    );

    let effective = samples
        .iter()
        .find_map(|m| m.effective_freq_mhz)
        .expect("frecuencia efectiva");
    assert!(effective > 0, "frecuencia efectiva {effective}");
    let nominal = samples
        .iter()
        .find_map(|m| m.nominal_freq_mhz)
        .expect("frecuencia nominal");
    assert!(nominal > 0, "frecuencia nominal {nominal}");

    // La nominal nunca supera la base mayor (puede bajar a ratos; el turbo no la sube).
    let base = static_info().unwrap().base_freq_mhz.unwrap();
    assert!(nominal <= base, "nominal {nominal} > base {base}");
}

#[test]
fn consecutive_samples_keep_producing_values() {
    let mut collector = CpuCollector::new().unwrap();
    let rounds = 20;
    let mut invalid = 0;
    for _ in 0..rounds {
        thread::sleep(Duration::from_millis(300));
        // Una muestra no válida no es un `Err`: el ciclo sigue produciendo.
        let metrics = collector.collect(&SampleContext::now()).unwrap();
        if metrics.total_pct.is_none() {
            invalid += 1;
        }
    }
    assert!(
        f64::from(invalid) <= f64::from(rounds) * MAX_INVALID_SHARE,
        "{invalid} de {rounds} muestras sin uso total"
    );
}

#[test]
fn static_info_describes_this_machine() {
    let info = static_info().unwrap();
    let logical = logical_processors();

    assert!(!info.cpu_model.is_empty());
    assert_eq!(info.logical_cores as usize, logical);
    let physical = info.physical_cores.expect("núcleos físicos");
    assert!(physical >= 1 && physical as usize <= logical, "{physical}");

    assert_eq!(info.per_core_base_mhz.len(), logical);
    assert_eq!(
        info.base_freq_mhz,
        info.per_core_base_mhz.iter().copied().max()
    );
    assert!(info.base_freq_mhz.is_some_and(|mhz| mhz > 0));

    let os = info.os_version.expect("versión de Windows");
    assert!(os.starts_with("Windows"), "{os}");
    assert!(info.hostname.is_some_and(|name| !name.is_empty()));
    assert!(info.total_memory_bytes > 0);

    // El arranque está en el pasado, y el equipo lleva encendido menos de un año.
    let boot = info.boot_time_ms.expect("hora de arranque");
    let now = systempulse_core::collect::SampleContext::now().ts_ms;
    assert!(boot < now, "{boot} >= {now}");
    assert!(
        now - boot < 365 * 24 * 3_600_000,
        "uptime de {} ms",
        now - boot
    );
}
