//! Criterio de la 3.12: el intervalo cambia en caliente con los recolectores
//! reales, sin reiniciar el hilo del sampler.
#![cfg(windows)]

use std::time::{Duration, Instant};

use systempulse_core::engine::{Sampler, SamplerConfig, SystemSource};

/// Recibe `n` snapshots y devuelve la separación entre sus llegadas, en ms.
fn arrival_gaps(
    rx: &mut tokio::sync::broadcast::Receiver<std::sync::Arc<systempulse_core::model::Snapshot>>,
    n: usize,
) -> Vec<u128> {
    let mut times = vec![];
    for _ in 0..n {
        rx.blocking_recv().unwrap();
        times.push(Instant::now());
    }
    times
        .windows(2)
        .map(|w| (w[1] - w[0]).as_millis())
        .collect()
}

#[test]
fn the_interval_goes_from_one_to_two_seconds_and_back() {
    let sampler = Sampler::spawn(SamplerConfig::default(), SystemSource::new).unwrap();
    let mut rx = sampler.subscribe();
    rx.blocking_recv().unwrap();

    sampler.set_interval(Duration::from_secs(2));
    // El primer plazo ya estaba programado a 1 s; los siguientes van a 2 s.
    rx.blocking_recv().unwrap();
    let slow = arrival_gaps(&mut rx, 3);
    assert!(
        slow.iter().all(|&gap| (1_800..2_300).contains(&gap)),
        "{slow:?}"
    );

    sampler.set_interval(Duration::from_secs(1));
    rx.blocking_recv().unwrap();
    let fast = arrival_gaps(&mut rx, 3);
    assert!(
        fast.iter().all(|&gap| (800..1_300).contains(&gap)),
        "{fast:?}"
    );

    let stats = sampler.stats();
    assert_eq!(stats.failed, 0, "{stats:?}");
    // Sin plazos perdidos: cambiar el intervalo no hace «recuperar» muestras.
    assert_eq!(stats.skipped, 0, "{stats:?}");
    sampler.shutdown();
}
