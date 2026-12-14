//! Prueba de integración del sampler con los recolectores reales.
#![cfg(windows)]

use std::time::{Duration, Instant};

use systempulse_core::engine::{Sampler, SamplerConfig, SystemSource};

#[test]
fn the_sampler_publishes_real_snapshots_on_schedule() {
    let interval = Duration::from_millis(500);
    let config = SamplerConfig {
        interval,
        ring_capacity: 4,
        ..SamplerConfig::default()
    };
    let start = Instant::now();
    let sampler = Sampler::spawn(config, SystemSource::new).unwrap();
    let mut rx = sampler.subscribe();

    let mut snapshots = vec![];
    for _ in 0..5 {
        snapshots.push(rx.blocking_recv().unwrap());
    }
    let elapsed = start.elapsed();

    // Datos reales: los recolectores ya tenían su primera lectura, así que
    // desde la primera muestra hay CPU y la lista de volúmenes no está vacía.
    let first = &snapshots[0];
    assert!(first.cpu.total_pct.is_some(), "{:?}", first.cpu);
    assert!(first.memory.total_bytes > 0);
    assert!(!first.disks.is_empty());
    assert!(first.processes.is_none(), "los procesos llegan con la 2.9");
    assert!(snapshots.windows(2).all(|w| w[1].ts_ms > w[0].ts_ms));

    // 5 muestras = 5 intervalos desde el arranque (más la creación de los
    // recolectores y algo de holgura).
    assert!(elapsed >= interval * 5, "{elapsed:?}");
    assert!(
        elapsed < interval * 5 + Duration::from_secs(2),
        "{elapsed:?}"
    );

    assert_eq!(sampler.recent().len(), 4);
    let stats = sampler.stats();
    assert!(stats.cycles >= 5, "{stats:?}");
    assert_eq!(stats.failed, 0, "{stats:?}");
    // Un ciclo real cuesta ~8 ms en el equipo de desarrollo (ADR 0006);
    // holgado para el CI.
    assert!(stats.max_cycle < Duration::from_millis(300), "{stats:?}");
    sampler.shutdown();
}
