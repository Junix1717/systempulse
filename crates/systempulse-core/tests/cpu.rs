//! Pruebas de integración del recolector de CPU con datos **reales** del equipo
//! (criterio de aceptación de la tarea 2.3).

#![cfg(windows)]

use std::thread;
use std::time::Duration;

use systempulse_core::collect::{Collector, CpuCollector, SampleContext, static_info};

fn logical_processors() -> usize {
    thread::available_parallelism().unwrap().get()
}

#[test]
fn cpu_collector_reads_real_metrics() {
    let mut collector = CpuCollector::new().expect("contadores PDH de CPU");
    thread::sleep(Duration::from_secs(1));
    let metrics = collector.collect(&SampleContext::now()).unwrap();

    let total = metrics.total_pct.expect("uso total");
    assert!((0.0..=100.0).contains(&total), "uso total {total}");

    // PDH puede marcar como no válida la muestra de un núcleo de forma
    // transitoria (visto una vez en 2026-12-13, con la CPU en reposo); el
    // recolector la da como `None`, según la convención. Se exige que cada
    // núcleo tenga un valor válido en al menos una de tres muestras seguidas.
    let mut samples = vec![metrics.per_core_pct.clone()];
    for _ in 0..2 {
        thread::sleep(Duration::from_millis(500));
        samples.push(
            collector
                .collect(&SampleContext::now())
                .unwrap()
                .per_core_pct,
        );
    }
    for per_core in &samples {
        assert_eq!(per_core.len(), logical_processors(), "{samples:?}");
    }
    for cpu in 0..logical_processors() {
        let values: Vec<f32> = samples.iter().filter_map(|s| s[cpu]).collect();
        assert!(
            !values.is_empty(),
            "sin uso para la CPU {cpu} en 3 muestras: {samples:?}"
        );
        for pct in values {
            assert!((0.0..=100.0).contains(&pct), "CPU {cpu}: {pct}");
        }
    }

    let effective = metrics.effective_freq_mhz.expect("frecuencia efectiva");
    assert!(effective > 0, "frecuencia efectiva {effective}");
    let nominal = metrics.nominal_freq_mhz.expect("frecuencia nominal");
    assert!(nominal > 0, "frecuencia nominal {nominal}");

    // La nominal nunca supera la base mayor (puede bajar a ratos; el turbo no la sube).
    let base = static_info().unwrap().base_freq_mhz.unwrap();
    assert!(nominal <= base, "nominal {nominal} > base {base}");
}

#[test]
fn consecutive_samples_keep_producing_values() {
    let mut collector = CpuCollector::new().unwrap();
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(300));
        let metrics = collector.collect(&SampleContext::now()).unwrap();
        assert!(metrics.total_pct.is_some());
    }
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
}
