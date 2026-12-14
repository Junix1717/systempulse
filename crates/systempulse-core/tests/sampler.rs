//! Prueba de integración del sampler con los recolectores reales.
#![cfg(windows)]

use std::time::{Duration, Instant};

use systempulse_core::engine::{Sampler, SamplerConfig, SystemSource, Topic};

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
    assert!(
        first.processes.is_none(),
        "sin suscriptores no hay procesos"
    );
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
    assert_eq!(stats.process_samples, 0, "{stats:?}");
    sampler.shutdown();
}

/// Criterio de la 2.9: sin suscriptores, el recolector de procesos no se
/// ejecuta, verificado con el contador interno `process_samples`.
#[test]
fn processes_are_collected_only_while_subscribed() {
    let config = SamplerConfig {
        interval: Duration::from_millis(500),
        ..SamplerConfig::default()
    };
    let sampler = Sampler::spawn(config, SystemSource::new).unwrap();
    let mut rx = sampler.subscribe();

    // Sin suscriptores.
    for _ in 0..2 {
        assert!(rx.blocking_recv().unwrap().processes.is_none());
    }
    assert_eq!(sampler.stats().process_samples, 0);

    // Con un suscriptor: el ciclo que lo ve crea el recolector (sin lista
    // aún); a partir del siguiente llega la lista, ya con % de CPU.
    let subscription = sampler.subscribe_topic(Topic::Processes);
    let mut lists = vec![];
    for _ in 0..4 {
        if let Some(list) = rx.blocking_recv().unwrap().processes.clone() {
            lists.push(list);
        }
    }
    assert!(lists.len() >= 2, "listas recibidas: {}", lists.len());
    let last = lists.last().unwrap();
    assert!(last.len() > 10, "{} procesos", last.len());
    assert!(last.iter().any(|p| p.cpu_pct.is_some()));
    assert!(last.iter().all(|p| p.pid != 0));
    assert!(sampler.recent().iter().all(|s| s.processes.is_none()));

    // Se cancela: el contador deja de crecer.
    drop(subscription);
    rx.blocking_recv().unwrap(); // el ciclo en curso pudo ver aún la suscripción
    let before = sampler.stats().process_samples;
    for _ in 0..3 {
        assert!(rx.blocking_recv().unwrap().processes.is_none());
    }
    assert_eq!(sampler.stats().process_samples, before);
    sampler.shutdown();
}
