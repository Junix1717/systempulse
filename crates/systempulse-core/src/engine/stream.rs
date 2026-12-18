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
//!
//! **Pausa (tarea 3.8).** Con la ventana minimizada nadie ve los datos:
//! [`StreamHub::set_paused`] deja de enviar sin cerrar los streams (conservan su
//! id) y suelta las suscripciones a procesos, que se piden de nuevo al reanudar.
//! El sampler sigue muestreando (la Fase 4 guardará datos sin la UI).
//! [`StreamHub::sent`] cuenta los mensajes enviados: si no cambia durante la
//! pausa, no hubo tráfico.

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
    /// El stream pidió procesos (aunque en pausa no los reciba).
    wants_processes: bool,
    /// `Some` mientras se le recolectan procesos. Soltarla deja de hacerlo.
    processes: Option<TopicSubscription>,
}

/// Lo que comparten los métodos del hub y el hilo de reparto, bajo un mismo
/// `Mutex`: así abrir un stream y pausar no pueden cruzarse.
#[derive(Default)]
struct State {
    streams: Vec<Stream>,
    paused: bool,
    /// Mensajes enviados desde que arrancó el hub.
    sent: u64,
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    next_id: AtomicU64,
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        // Un pánico dentro de un sink no deja el estado a medias: cada operación
        // es un `push`, un `retain`, un `clear` o una asignación.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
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
    /// el stream siga abierto (y el hub no esté en pausa).
    pub fn open<S: SnapshotSink>(&self, sampler: &Sampler, processes: bool, sink: S) -> StreamId {
        let id = StreamId(self.inner.next_id.fetch_add(1, Ordering::Relaxed) + 1);
        let mut state = self.inner.state();
        let subscription =
            (processes && !state.paused).then(|| sampler.subscribe_topic(Topic::Processes));
        info!(%id, processes, paused = state.paused, "stream abierto");
        state.streams.push(Stream {
            id,
            sink: Box::new(sink),
            wants_processes: processes,
            processes: subscription,
        });
        id
    }

    /// Cierra un stream. Devuelve `false` si no existía (ya cerrado).
    pub fn close(&self, id: StreamId) -> bool {
        let mut state = self.inner.state();
        let before = state.streams.len();
        state.streams.retain(|stream| stream.id != id);
        let closed = state.streams.len() < before;
        if closed {
            info!(%id, "stream cerrado");
        }
        closed
    }

    /// Cierra todos los streams (al recargar la página o al salir). Devuelve
    /// cuántos había.
    pub fn close_all(&self) -> usize {
        let mut state = self.inner.state();
        let count = state.streams.len();
        state.streams.clear();
        if count > 0 {
            info!(count, "streams cerrados");
        }
        count
    }

    /// Pausa o reanuda el envío a todos los streams. Devuelve `false` si ya
    /// estaba así (los eventos de ventana se repiten).
    ///
    /// Al pausar se sueltan las suscripciones a procesos; al reanudar se piden
    /// de nuevo, así que el primer snapshot después llega sin procesos (el
    /// sampler necesita un ciclo para calcular su % de CPU).
    pub fn set_paused(&self, sampler: &Sampler, paused: bool) -> bool {
        let mut state = self.inner.state();
        if state.paused == paused {
            return false;
        }
        state.paused = paused;
        for stream in state.streams.iter_mut().filter(|s| s.wants_processes) {
            stream.processes = (!paused).then(|| sampler.subscribe_topic(Topic::Processes));
        }
        let (sent, streams) = (state.sent, state.streams.len());
        if paused {
            info!(sent, streams, "envío a la ventana en pausa");
        } else {
            info!(sent, streams, "envío a la ventana reanudado");
        }
        true
    }

    /// `true` mientras el envío está en pausa.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.inner.state().paused
    }

    /// Mensajes enviados a los streams desde que arrancó el hub.
    #[must_use]
    pub fn sent(&self) -> u64 {
        self.inner.state().sent
    }

    /// Streams abiertos ahora mismo.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.state().streams.len()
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
/// receptor. En pausa no envía nada.
fn deliver(inner: &Inner, snapshot: &Snapshot) {
    let mut state = inner.state();
    if state.paused {
        return;
    }
    let State { streams, sent, .. } = &mut *state;
    // La copia sin procesos se hace una sola vez por ciclo, y solo si hace falta.
    let mut stripped: Option<Snapshot> = None;
    streams.retain(|stream| {
        let to_send = if stream.processes.is_some() || snapshot.processes.is_none() {
            snapshot
        } else {
            stripped.get_or_insert_with(|| without_processes(snapshot))
        };
        match stream.sink.send(to_send) {
            Ok(()) => {
                *sent += 1;
                true
            }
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
    fn pausing_stops_delivery_without_closing_streams() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        let sink = VecSink::default();
        hub.open(&sampler, false, sink.clone());
        wait_for("recibe", || sink.count() >= 2);

        assert!(hub.set_paused(&sampler, true));
        assert!(
            !hub.set_paused(&sampler, true),
            "pausar dos veces no hace nada"
        );
        assert!(hub.is_paused());
        // Un snapshot pudo estar en vuelo al pausar: se mide desde aquí.
        let (count, sent) = (sink.count(), hub.sent());
        thread::sleep(Duration::from_millis(80));
        assert_eq!(sink.count(), count, "recibió en pausa");
        assert_eq!(hub.sent(), sent, "el contador creció en pausa");
        assert_eq!(hub.len(), 1, "la pausa no cierra streams");

        assert!(hub.set_paused(&sampler, false));
        wait_for("vuelve a recibir", || sink.count() >= count + 2);
        // Leído en este orden, el contador nunca supera lo recibido.
        let sent_now = hub.sent();
        assert!(sent_now >= sent + 2);
        assert!(sent_now <= sink.count() as u64);
    }

    #[test]
    fn pausing_releases_process_topics_until_resumed() {
        let sampler = sampler();
        let hub = StreamHub::spawn(&sampler).unwrap();
        let sink = VecSink::default();
        hub.open(&sampler, true, sink.clone());
        hub.open(&sampler, false, VecSink::default());
        assert_eq!(sampler.subscribers(Topic::Processes), 1);

        hub.set_paused(&sampler, true);
        assert_eq!(sampler.subscribers(Topic::Processes), 0);
        // Un stream con procesos abierto en pausa espera a reanudar para pedirlos.
        hub.open(&sampler, true, VecSink::default());
        assert_eq!(sampler.subscribers(Topic::Processes), 0);

        hub.set_paused(&sampler, false);
        assert_eq!(sampler.subscribers(Topic::Processes), 2);
        let before = sink.with_processes();
        wait_for("vuelven los procesos", || sink.with_processes() > before);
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
