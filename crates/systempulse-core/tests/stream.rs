//! Prueba de integración de los streams con los recolectores reales (tarea 3.11).
#![cfg(windows)]

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use systempulse_core::engine::{
    Sampler, SamplerConfig, SinkClosed, SnapshotSink, StreamHub, SystemSource, Topic,
};
use systempulse_core::model::Snapshot;

/// Sink de prueba: reenvía cada snapshot a un canal. Si el receptor se soltó,
/// responde [`SinkClosed`], como haría un canal de verdad.
struct ChannelSink(Sender<Snapshot>);

impl SnapshotSink for ChannelSink {
    fn send(&self, snapshot: &Snapshot) -> Result<(), SinkClosed> {
        self.0.send(snapshot.clone()).map_err(|_| SinkClosed)
    }
}

fn sink() -> (ChannelSink, Receiver<Snapshot>) {
    let (tx, rx) = mpsc::channel();
    (ChannelSink(tx), rx)
}

fn next(rx: &Receiver<Snapshot>) -> Snapshot {
    rx.recv_timeout(Duration::from_secs(5))
        .expect("no llegó ningún snapshot en 5 s")
}

/// Criterio de la 3.11: el stream de procesos los recibe mientras está abierto;
/// el de sistema nunca; al cerrarlo, `process_samples` deja de crecer.
#[test]
fn a_processes_stream_turns_collection_on_and_closing_it_turns_it_off() {
    let config = SamplerConfig {
        interval: Duration::from_millis(500),
        ..SamplerConfig::default()
    };
    let sampler = Sampler::spawn(config, SystemSource::new).unwrap();
    let hub = StreamHub::spawn(&sampler).unwrap();

    let (system_sink, system) = sink();
    let (processes_sink, processes) = sink();
    hub.open(&sampler, false, system_sink);
    let id = hub.open(&sampler, true, processes_sink);
    assert_eq!(sampler.subscribers(Topic::Processes), 1);

    // El primer ciclo con suscriptor crea el recolector; después llega la lista.
    let mut lists = 0;
    for _ in 0..4 {
        let snapshot = next(&processes);
        assert!(snapshot.memory.total_bytes > 0, "datos reales");
        if let Some(list) = snapshot.processes {
            assert!(list.len() > 10, "{} procesos", list.len());
            lists += 1;
        }
    }
    assert!(lists >= 2, "listas recibidas: {lists}");
    for snapshot in system.try_iter() {
        assert!(
            snapshot.processes.is_none(),
            "el stream de sistema no los pidió"
        );
    }

    assert!(hub.close(id));
    assert_eq!(sampler.subscribers(Topic::Processes), 0);
    next(&system); // el ciclo en curso pudo ver aún la suscripción
    let before = sampler.stats().process_samples;
    for _ in 0..3 {
        assert!(next(&system).processes.is_none());
    }
    assert_eq!(sampler.stats().process_samples, before);

    hub.close_all();
    sampler.shutdown();
    hub.join();
}
