//! Pruebas de integración del recolector de memoria con lecturas reales.
//!
//! Se contrasta con `sysinfo`, que lee `GlobalMemoryStatusEx`: una API distinta
//! de `GetPerformanceInfo`, la que usa el recolector.
#![cfg(windows)]

use std::thread;
use std::time::Duration;

use sysinfo::{MemoryRefreshKind, RefreshKind, System};
use systempulse_core::collect::{Collector, MemoryCollector, SampleContext};

/// Margen para la memoria disponible, que cambia entre dos lecturas seguidas.
const AVAILABLE_TOLERANCE: u64 = 256 * 1024 * 1024;

#[test]
fn memory_matches_an_independent_windows_api() {
    let metrics = MemoryCollector::new()
        .collect(&SampleContext::now())
        .unwrap();
    let sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
    .unwrap();

    // El total no cambia: debe coincidir al byte.
    assert_eq!(metrics.total_bytes, sys.total_memory());
    let diff = metrics.available_bytes.abs_diff(sys.available_memory());
    assert!(
        diff <= AVAILABLE_TOLERANCE,
        "disponible {} frente a {} (diferencia {diff})",
        metrics.available_bytes,
        sys.available_memory()
    );
}

#[test]
fn memory_invariants_hold_over_several_samples() {
    let mut collector = MemoryCollector::new();
    for _ in 0..3 {
        let m = collector.collect(&SampleContext::now()).unwrap();
        assert!(m.used_bytes <= m.total_bytes);
        assert_eq!(m.used_bytes + m.available_bytes, m.total_bytes);
        assert!(m.commit_used_bytes <= m.commit_limit_bytes);
        // El límite de commit es la RAM más los archivos de paginación.
        assert!(m.commit_limit_bytes >= m.total_bytes);
        let (used, total) = (
            m.pagefile_used_bytes.unwrap(),
            m.pagefile_total_bytes.unwrap(),
        );
        assert!(used <= total);
        assert!(total <= m.commit_limit_bytes);
        thread::sleep(Duration::from_millis(200));
    }
}
