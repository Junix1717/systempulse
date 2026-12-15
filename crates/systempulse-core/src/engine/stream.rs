//! Streams de snapshots hacia la UI (tarea 3.11).
//!
//! El [`StreamHub`] tiene **un solo hilo de reparto** que recibe cada snapshot
//! del [`Sampler`] y lo envía a todos los streams abiertos. Cada stream escribe
//! en un [`SnapshotSink`]: en la app, un `tauri::ipc::Channel` (lo implementa
//! `src-tauri`); en las pruebas, un vector. Así la lógica se prueba sin Tauri
//! (ADR 0001).
//!
//! **Cancelación explícita.** Después de recargar la página, `Channel::send`
//! sigue devolviendo `Ok` aunque nadie escuche (comprobado en la tarea 1.7), así
//! que un envío que funciona no prueba que el frontend siga ahí. Cada stream se
//! cierra con [`StreamHub::close`] (el `unsubscribe` de la UI) o con
//! [`StreamHub::close_all`] (al recargar la página). Si el sink sí detecta que su
//! receptor no existe ([`SinkClosed`]), el stream se cierra solo.
//!
//! **Procesos solo para quien los pide.** Un stream abierto con procesos guarda
//! una [`TopicSubscription`]: mientras exista, el sampler los recolecta (tarea
//! 2.9). A los demás streams se les envía una copia sin la lista. Al cerrar el
//! stream, la suscripción se suelta en ese mismo momento.
//!
//! **Solo importa el último snapshot.** Si el hilo de reparto se retrasa, el
//! broadcast salta a los más recientes (`Lagged`) y se sigue sin error.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use tokio::sync::broadcast::{self, error::RecvError};
use tracing::{debug, info, warn};

use super::sampler::{Sampler, TopicSubscription, without_processes};
use crate::collect::Topic;
use crate::error::CollectError;
use crate::model::Snapshot;

/// Destino de un stream de snapshots.
///
/// `Send + 'static` porque el sink vive en el hilo de reparto.
pub trait SnapshotSink: Send + 'static {
    /// Envía un snapshot.
    ///
    /// # Errors
    ///
    /// [`SinkClosed`] si el receptor ya no existe: el stream se cierra.
    fn send(&self, snapshot: &Snapshot) -> Result<(), SinkClosed>;
}

/// El receptor de un stream ya no existe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("el receptor del stream ya no existe")]
pub struct SinkClosed;

/// Identificador de un stream abierto. En el IPC viaja como número.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StreamId(u64);

impl StreamId {
    /// El número que se envía al frontend.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// El identificador que devuelve el frontend en `unsubscribe`.
    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

impl fmt::Display for StreamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Un stream abierto.
struct Stream {
    id: StreamId,
    sink: Box<dyn SnapshotSink>,
    /// `Some` si el stream pidió procesos. Soltarla deja de recolectarlos.
    processes: Option<TopicSubscription>,
}

#[derive(Default)]
struct Inner {
    streams: Mutex<Vec<Stream>>,
    next_id: AtomicU64,
}

impl Inner {
    fn streams(&self) -> MutexGuard<'_, Vec<Stream>> {
        // Un pánico dentro de un sink no deja la lista a medias: cada operación
        // es un `push`, un `retain` o un `clear`.
        self.streams.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Reparte los snapshots del sampler entre los streams abiertos.
///
/// El hilo de reparto termina cuando el sampler se apaga (su canal se cierra).
/// Orden de apagado: [`StreamHub::close_all`], [`Sampler::shutdown`] y
/// [`StreamHub::join`].
pub struct StreamHub {
    inner: Arc<Inner>,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for StreamHub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamHub")
            .field("streams", &self.len())
            .finish_non_exhaustive()
    }
}

impl StreamHub {
    /// Arranca el hilo de reparto sobre los snapshots de `sampler`.
    ///
    /// # Errors
    ///
    /// [`CollectError::Unavailable`] si no se puede crear el hilo.
    pub fn spawn(sampler: &Sampler) -> Result<Self, CollectError> {
        let inner = Arc::new(Inner::default());
        let rx = sampler.subscribe();
        let thread_inner = Arc::clone(&inner);
        let thread = thread::Builder::new()
            .name("systempulse-streams".to_owned())
            .spawn(move || run(rx, &thread_inner))
            .map_err(|err| CollectError::Unavailable {
                what: "hilo de reparto de snapshots",
                reason: err.to_string(),
            })?;
        Ok(Self {
            inner,
            thread: Some(thread),
        })
    }

    /// Abre un stream que recibe cada snapshot nuevo a partir del siguiente
    /// ciclo. Con `processes`, pide al sampler la lista de procesos mientras
    /// el stream siga abierto.
    pub fn open<S: SnapshotSink>(&self, sampler: &Sampler, processes: bool, sink: S) -> StreamId {
        let id = StreamId(self.inner.next_id.fetch_add(1, Ordering::Relaxed) + 1);
        let processes = processes.then(|| sampler.subscribe_topic(Topic::Processes));
        info!(%id, processes = processes.is_some(), "stream abierto");
        self.inner.streams().push(Stream {
            id,
            sink: Box::new(sink),
            processes,
        });
        id
    }

    /// Cierra un stream. Devuelve `false` si no existía (ya cerrado).
    pub fn close(&self, id: StreamId) -> bool {
        let mut streams = self.inner.streams();
        let before = streams.len();
        streams.retain(|stream| stream.id != id);
        let closed = streams.len() < before;
        if closed {
            info!(%id, "stream cerrado");
        }
        closed
    }

    /// Cierra todos los streams (al recargar la página o al salir). Devuelve
    /// cuántos había.
    pub fn close_all(&self) -> usize {
        let mut streams = self.inner.streams();
        let count = streams.len();
        streams.clear();
        if count > 0 {
            info!(count, "streams cerrados");
        }
        count
    }

    /// Streams abiertos ahora mismo.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.streams().len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Espera a que termine el hilo de reparto. Llamar **después** de
    /// [`Sampler::shutdown`]: antes, el hilo sigue esperando snapshots.
    pub fn join(mut self) {
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            warn!("el hilo de reparto de snapshots terminó con un pánico");
        }
    }
}

/// Bucle del hilo de reparto.
fn run(mut rx: broadcast::Receiver<Arc<Snapshot>>, inner: &Inner) {
    loop {
        match rx.blocking_recv() {
            Ok(snapshot) => deliver(inner, &snapshot),
            Err(RecvError::Lagged(skipped)) => {
                debug!(skipped, "reparto retrasado: se saltan snapshots viejos");
            }
            Err(RecvError::Closed) => break,
        }
    }
    debug!("hilo de reparto de snapshots detenido");
}

/// Envía `snapshot` a cada stream abierto y cierra los que ya no tienen
/// receptor.
fn deliver(inner: &Inner, snapshot: &Snapshot) {
    let mut streams = inner.streams();
    // La copia sin procesos se hace una sola vez por ciclo, y solo si hace falta.
    let mut stripped: Option<Snapshot> = None;
    streams.retain(|stream| {
        let to_send = if stream.processes.is_some() || snapshot.processes.is_none() {
            snapshot
        } else {
            stripped.get_or_insert_with(|| without_processes(snapshot))
        };
        match stream.sink.send(to_send) {
            Ok(()) => true,
            Err(SinkClosed) => {
                info!(id = %stream.id, "stream cerrado: el receptor ya no existe");
                false
            }
        }
    });
}

#[cfg(test)]
mod tests {
    //! Con una fuente y un sink falsos: los datos son de prueba y solo existen aquí.

    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::collect::{Collector, SampleContext};
    use crate::engine::SamplerConfig;
    use crate::model::{CpuMetrics, MemoryMetrics};

    /// Fuente que devuelve una lista de procesos (vacía) si el ciclo los pide.
    struct FakeSource;

    impl Collector for FakeSource {
        type Output = Snapshot;

        fn collect(&mut self, ctx: &SampleContext) -> Result<Snapshot, CollectError> {
            Ok(Snapshot {
                ts_ms: ctx.ts_ms,
                cpu: CpuMetrics {
                    total_pct: None,
                    total_source: None,
                    per_core_pct: vec![],
                    nominal_freq_mhz: None,
                    effective_freq_mhz: None,
                },
                memory: MemoryMetrics {
                    total_bytes: 0,
                    available_bytes: 0,
                    used_bytes: 0,
                    commit_used_bytes: 0,
                    commit_limit_bytes: 0,
                    pagefile_used_bytes: None,
                    pagefile_total_bytes: None,
                },
                disks: vec![],
                networks: vec![],
                processes: ctx.topics.contains(Topic::Processes).then(Vec::new),
            })
        }
    }

    /// Guarda lo recibido; con `closed` a `true` responde [`SinkClosed`].
    #[derive(Clone, Default)]
    struct VecSink {
        received: Arc<Mutex<Vec<Snapshot>>>,
        closed: Arc<AtomicBool>,
    }

    impl VecSink {
        fn count(&self) -> usize {
            self.received.lock().unwrap().len()
        }

        fn with_processes(&self) -> usize {
            self.received
                .lock()
                .unwrap()
                .iter()
                .filter(|s| s.processes.is_some())
                .count()
        }
    }

    impl SnapshotSink for VecSink {
        fn send(&self, snapshot: &Snapshot) -> Result<(), SinkClosed> {
            if self.closed.load(Ordering::SeqCst) {
                return Err(SinkClosed);
            }
            self.received.lock().unwrap().push(snapshot.clone());
            Ok(())
        }
    }

    fn sampler() -> Sampler {
        let config = SamplerConfig {
            interval: Duration::from_millis(10),
            ..SamplerConfig::default()
        };
        Sampler::spawn(config, || Ok(FakeSource)).unwrap()
    }

    /// Espera hasta que se cumpla `condition` (o falla tras 2 s).
    fn wait_for(what: &str, condition: impl Fn() -> bool) {
        let limit = Instant::now() + Duration::from_secs(2);
        while !condition() {
            assert!(Instant::now() < limit, "no se cumplió a tiempo: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn every_open_stream_receives_snapshots() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        let (a, b) = (VecSink::default(), VecSink::default());
        hub.open(&sampler, false, a.clone());
        hub.open(&sampler, false, b.clone());
        wait_for("los dos reciben", || a.count() >= 3 && b.count() >= 3);
        assert_eq!(hub.len(), 2);
    }

    #[test]
    fn only_streams_that_asked_for_processes_get_them() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        let (system, processes) = (VecSink::default(), VecSink::default());
        hub.open(&sampler, false, system.clone());
        hub.open(&sampler, true, processes.clone());
        wait_for("llegan procesos", || processes.with_processes() >= 3);
        assert_eq!(
            system.with_processes(),
            0,
            "el stream de sistema no los pidió"
        );
        assert!(system.count() >= 3);
    }

    #[test]
    fn closing_a_stream_stops_delivery_and_releases_its_topic() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        let sink = VecSink::default();
        let id = hub.open(&sampler, true, sink.clone());
        assert_eq!(sampler.subscribers(Topic::Processes), 1);
        wait_for("recibe", || sink.count() >= 2);

        assert!(hub.close(id));
        // La suscripción se suelta al cerrar, no en el siguiente ciclo.
        assert_eq!(sampler.subscribers(Topic::Processes), 0);
        let after = sink.count();
        thread::sleep(Duration::from_millis(60));
        assert_eq!(sink.count(), after, "siguió recibiendo tras cerrarlo");
        assert!(!hub.close(id), "cerrar dos veces no hace nada");
        assert!(hub.is_empty());
    }

    #[test]
    fn a_sink_without_receiver_closes_its_stream() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        let sink = VecSink::default();
        hub.open(&sampler, true, sink.clone());
        wait_for("recibe", || sink.count() >= 1);
        sink.closed.store(true, Ordering::SeqCst);
        wait_for("se cierra solo", || hub.is_empty());
        assert_eq!(sampler.subscribers(Topic::Processes), 0);
    }

    #[test]
    fn close_all_closes_every_stream() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        hub.open(&sampler, true, VecSink::default());
        hub.open(&sampler, false, VecSink::default());
        assert_eq!(hub.close_all(), 2);
        assert!(hub.is_empty());
        assert_eq!(sampler.subscribers(Topic::Processes), 0);
        assert_eq!(hub.close_all(), 0);
    }

    #[test]
    fn ids_are_unique() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        let a = hub.open(&sampler, false, VecSink::default());
        let b = hub.open(&sampler, false, VecSink::default());
        assert_ne!(a, b);
        assert_eq!(StreamId::from_raw(a.get()), a);
    }

    #[test]
    fn the_hub_thread_ends_after_the_sampler_shuts_down() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        // Un stream con procesos abierto: su suscripción no debe impedir el cierre.
        hub.open(&sampler, true, VecSink::default());
        sampler.shutdown();
        let joined = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&joined);
        let waiter = thread::spawn(move || {
            hub.join();
            flag.store(true, Ordering::SeqCst);
        });
        wait_for("el hilo de reparto termina", || {
            joined.load(Ordering::SeqCst)
        });
        waiter.join().unwrap();
    }
}
