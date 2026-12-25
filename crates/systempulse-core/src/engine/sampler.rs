//! Hilo de muestreo con plazos fijos, broadcast y ring buffer.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tokio::sync::{broadcast, watch};
use tracing::{info, warn};

use super::SamplerConfig;
use super::ring::Ring;
use crate::collect::{Collector, SampleContext, Topic, Topics};
use crate::error::CollectError;
use crate::model::Snapshot;

/// Contadores del sampler, para verificar la temporización (tarea 2.8) y,
/// más adelante, mostrarlos en diagnósticos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SamplerStats {
    /// Ciclos que produjeron un snapshot.
    pub cycles: u64,
    /// Ciclos en los que la fuente devolvió `Err` (no se publica nada).
    pub failed: u64,
    /// Plazos saltados porque un ciclo tardó más de un intervalo.
    pub skipped: u64,
    /// Retraso del último ciclo respecto a su plazo `t0 + N·intervalo`.
    pub last_lateness: Duration,
    /// Mayor retraso observado. Con plazos fijos no crece con el tiempo.
    pub max_lateness: Duration,
    /// Duración de la recolección en el último ciclo.
    pub last_cycle: Duration,
    /// Mayor duración de recolección observada.
    pub max_cycle: Duration,
    /// Snapshots que incluyeron la lista de procesos. Sin suscriptores a
    /// [`Topic::Processes`] no crece: el recolector de procesos no se ejecuta.
    pub process_samples: u64,
}

/// Contadores compartidos entre el hilo del sampler (escribe) y quien los
/// consulta (lee). Atómicos: cada uno se actualiza sin bloquear a nadie.
#[derive(Debug, Default)]
struct SharedStats {
    cycles: AtomicU64,
    failed: AtomicU64,
    skipped: AtomicU64,
    last_lateness_ns: AtomicU64,
    max_lateness_ns: AtomicU64,
    last_cycle_ns: AtomicU64,
    max_cycle_ns: AtomicU64,
    process_samples: AtomicU64,
}

impl SharedStats {
    fn read(&self) -> SamplerStats {
        let get = |value: &AtomicU64| value.load(Ordering::Relaxed);
        SamplerStats {
            cycles: get(&self.cycles),
            failed: get(&self.failed),
            skipped: get(&self.skipped),
            last_lateness: Duration::from_nanos(get(&self.last_lateness_ns)),
            max_lateness: Duration::from_nanos(get(&self.max_lateness_ns)),
            last_cycle: Duration::from_nanos(get(&self.last_cycle_ns)),
            max_cycle: Duration::from_nanos(get(&self.max_cycle_ns)),
            process_samples: get(&self.process_samples),
        }
    }

    fn record(&self, lateness: Duration, cycle: Duration) {
        let lateness = nanos(lateness);
        let cycle = nanos(cycle);
        self.last_lateness_ns.store(lateness, Ordering::Relaxed);
        self.max_lateness_ns.fetch_max(lateness, Ordering::Relaxed);
        self.last_cycle_ns.store(cycle, Ordering::Relaxed);
        self.max_cycle_ns.fetch_max(cycle, Ordering::Relaxed);
    }
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// Lo que comparten el hilo del sampler, su [`Sampler`] y las
/// [`TopicSubscription`].
///
/// El emisor del broadcast **no** está aquí: las suscripciones a temas pueden
/// sobrevivir al sampler, y si guardaran el emisor el canal no se cerraría
/// nunca y los receptores no se enterarían del apagado.
#[derive(Debug)]
struct Shared {
    ring: Mutex<Ring<Snapshot>>,
    stats: SharedStats,
    /// Suscriptores de cada tema opcional.
    processes_subscribers: AtomicUsize,
}

impl Shared {
    fn subscribers(&self, topic: Topic) -> &AtomicUsize {
        match topic {
            Topic::Processes => &self.processes_subscribers,
        }
    }

    fn ring(&self) -> MutexGuard<'_, Ring<Snapshot>> {
        // Un pánico mientras se tenía el lock no deja el ring a medias (cada
        // operación es un `push` o una copia): se puede seguir usando.
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Los temas con al menos un suscriptor ahora mismo.
    fn active_topics(&self) -> Topics {
        Topics {
            processes: self.subscribers(Topic::Processes).load(Ordering::Relaxed) > 0,
        }
    }
}

/// Suscripción a un [`Topic`]: mientras exista, el sampler recolecta ese tema.
///
/// Se cancela al soltarla (`Drop`), también si quien la tenía termina con un
/// pánico o se olvida de llamar a nada: no puede quedar un tema recolectándose
/// sin nadie que lo use.
#[derive(Debug)]
#[must_use = "la suscripción se cancela al soltarla"]
pub struct TopicSubscription {
    shared: Arc<Shared>,
    topic: Topic,
}

impl TopicSubscription {
    #[must_use]
    pub fn topic(&self) -> Topic {
        self.topic
    }
}

impl Drop for TopicSubscription {
    fn drop(&mut self) {
        self.shared
            .subscribers(self.topic)
            .fetch_sub(1, Ordering::Relaxed);
    }
}

/// Acceso al ring buffer desde otro hilo, sin tener el [`Sampler`].
///
/// No mantiene abierto el broadcast (ver `Shared`): quien lo guarde sigue
/// recibiendo `Closed` cuando el sampler se apaga.
#[derive(Debug, Clone)]
pub struct RecentSnapshots(Arc<Shared>);

impl RecentSnapshots {
    /// Los snapshots guardados, del más viejo al más nuevo, sin procesos.
    #[must_use]
    pub fn to_vec(&self) -> Vec<Arc<Snapshot>> {
        self.0.ring().to_vec()
    }
}

/// Motor de muestreo: un hilo que produce un [`Snapshot`] por intervalo.
///
/// Al soltar el `Sampler` (o con [`Sampler::shutdown`]) el hilo termina de
/// forma ordenada: se le avisa por un canal y se espera a que acabe.
#[derive(Debug)]
pub struct Sampler {
    shared: Arc<Shared>,
    /// Emisor para crear receptores. El hilo tiene otro; al apagarse el sampler
    /// se sueltan los dos y los receptores reciben `Closed`.
    sender: broadcast::Sender<Arc<Snapshot>>,
    /// Intervalo actual. El hilo lo mira al principio de cada ciclo (tarea 3.12).
    interval: watch::Sender<Duration>,
    /// Soltarlo despierta al hilo y lo hace terminar.
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Sampler {
    /// Arranca el hilo de muestreo.
    ///
    /// `make_source` se ejecuta **dentro** del hilo nuevo: así la fuente (con
    /// recursos que no son `Send`, como la consulta PDH) nunca cruza de hilo.
    /// `spawn` espera a que termine para devolver su error, si lo hay.
    ///
    /// La primera muestra llega un intervalo después de arrancar: los
    /// recolectores toman su primera lectura al crearse y necesitan una
    /// segunda para calcular tasas y porcentajes.
    ///
    /// # Errors
    ///
    /// El error de `make_source`, o [`CollectError::Unavailable`] si no se puede
    /// crear el hilo.
    ///
    /// # Panics
    ///
    /// Si `config.interval` es cero.
    pub fn spawn<C, F>(config: SamplerConfig, make_source: F) -> Result<Self, CollectError>
    where
        C: Collector<Output = Snapshot>,
        F: FnOnce() -> Result<C, CollectError> + Send + 'static,
    {
        assert!(!config.interval.is_zero(), "el intervalo no puede ser cero");
        let (sender, _) = broadcast::channel(config.channel_capacity.max(1));
        let shared = Arc::new(Shared {
            ring: Mutex::new(Ring::new(config.ring_capacity)),
            stats: SharedStats::default(),
            processes_subscribers: AtomicUsize::new(0),
        });
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (interval_tx, interval_rx) = watch::channel(config.interval);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), CollectError>>(1);

        let thread_shared = Arc::clone(&shared);
        let thread_sender = sender.clone();
        let thread = thread::Builder::new()
            .name("systempulse-sampler".to_owned())
            .spawn(move || {
                let source = match make_source() {
                    Ok(source) => {
                        let _ = ready_tx.send(Ok(()));
                        source
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                run(
                    source,
                    interval_rx,
                    &stop_rx,
                    &thread_shared,
                    &thread_sender,
                );
            })
            .map_err(|err| CollectError::Unavailable {
                what: "hilo del sampler",
                reason: err.to_string(),
            })?;

        match ready_rx.recv() {
            Ok(Ok(())) => {
                info!(
                    interval_ms = config.interval.as_millis(),
                    "sampler en marcha"
                );
                Ok(Self {
                    shared,
                    sender,
                    interval: interval_tx,
                    stop: Some(stop_tx),
                    thread: Some(thread),
                })
            }
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err)
            }
            // El hilo terminó sin avisar: `make_source` entró en pánico.
            Err(_) => {
                let _ = thread.join();
                Err(CollectError::Unavailable {
                    what: "fuente de snapshots",
                    reason: "la inicialización entró en pánico".to_owned(),
                })
            }
        }
    }

    /// Receptor de los snapshots que se publiquen a partir de ahora.
    ///
    /// Si el receptor se retrasa más de `channel_capacity` mensajes, recibe
    /// `Lagged` y salta a los más recientes: para la UI solo importa el último.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Snapshot>> {
        self.sender.subscribe()
    }

    /// Cambia el intervalo sin reiniciar el hilo ni los recolectores.
    ///
    /// Se aplica al empezar el siguiente ciclo: el plazo ya programado se
    /// respeta y los siguientes se cuentan desde él con el intervalo nuevo
    /// (`t0` se reinicia). Devuelve `false` si ya era ese.
    ///
    /// # Panics
    ///
    /// Si `interval` es cero. El rango del usuario (500 ms – 5 s) lo valida
    /// [`crate::config`].
    pub fn set_interval(&self, interval: Duration) -> bool {
        assert!(!interval.is_zero(), "el intervalo no puede ser cero");
        self.interval.send_if_modified(|current| {
            let changed = *current != interval;
            *current = interval;
            changed
        })
    }

    /// El intervalo actual (el último pedido, aunque el hilo aún no lo use).
    #[must_use]
    pub fn interval(&self) -> Duration {
        *self.interval.borrow()
    }

    /// Pide que se recolecte `topic` mientras la suscripción devuelta exista.
    ///
    /// El cambio se nota en el siguiente ciclo. Los snapshots siguen llegando
    /// por [`Sampler::subscribe`]; cada vista que necesite procesos guarda una
    /// suscripción, y el tema se recolecta mientras quede alguna.
    pub fn subscribe_topic(&self, topic: Topic) -> TopicSubscription {
        self.shared
            .subscribers(topic)
            .fetch_add(1, Ordering::Relaxed);
        TopicSubscription {
            shared: Arc::clone(&self.shared),
            topic,
        }
    }

    /// Cuántas suscripciones tiene `topic` ahora mismo.
    #[must_use]
    pub fn subscribers(&self, topic: Topic) -> usize {
        self.shared.subscribers(topic).load(Ordering::Relaxed)
    }

    /// Los snapshots del ring buffer, del más viejo al más nuevo. No incluyen
    /// procesos (ADR 0006): solo sirven para precargar gráficos.
    #[must_use]
    pub fn recent(&self) -> Vec<Arc<Snapshot>> {
        self.shared.ring().to_vec()
    }

    /// El ring buffer, para leerlo desde otro hilo (el historial, tarea 4.2).
    #[must_use]
    pub fn recent_handle(&self) -> RecentSnapshots {
        RecentSnapshots(Arc::clone(&self.shared))
    }

    /// El último snapshot, si ya hay alguno.
    #[must_use]
    pub fn latest(&self) -> Option<Arc<Snapshot>> {
        self.shared.ring().latest()
    }

    #[must_use]
    pub fn stats(&self) -> SamplerStats {
        self.shared.stats.read()
    }

    /// Detiene el hilo y espera a que termine el ciclo en curso.
    pub fn shutdown(mut self) {
        self.stop_and_join();
    }

    fn stop_and_join(&mut self) {
        // Soltar el emisor desconecta el canal: `recv_timeout` vuelve al momento.
        drop(self.stop.take());
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            warn!("el hilo del sampler terminó con un pánico");
        }
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

/// Bucle del hilo: espera al plazo, recolecta, publica.
fn run<C>(
    mut source: C,
    mut interval_rx: watch::Receiver<Duration>,
    stop: &mpsc::Receiver<()>,
    shared: &Shared,
    sender: &broadcast::Sender<Arc<Snapshot>>,
) where
    C: Collector<Output = Snapshot>,
{
    let mut interval = *interval_rx.borrow_and_update();
    let mut t0 = Instant::now();
    let mut n: u32 = 0;
    let mut failing = false;
    loop {
        // Intervalo nuevo: los plazos se cuentan desde el último con el valor
        // nuevo. Sin reiniciar `t0`, `t0 + intervalo·n` saltaría muy lejos (o
        // muy atrás) con el `n` acumulado.
        if interval_rx.has_changed().unwrap_or(false) {
            let new = *interval_rx.borrow_and_update();
            t0 += interval * n;
            n = 0;
            info!(
                from_ms = interval.as_millis(),
                to_ms = new.as_millis(),
                "intervalo del sampler cambiado"
            );
            interval = new;
        }
        n = n.saturating_add(1);
        let mut deadline = t0 + interval * n;
        let now = Instant::now();
        // Si ya pasó más de un plazo, se saltan los perdidos en vez de
        // encadenar muestras seguidas para «recuperar».
        if now > deadline {
            let behind = (now - deadline).as_nanos() / interval.as_nanos();
            let missed = u32::try_from(behind).unwrap_or(u32::MAX);
            if missed > 0 {
                n = n.saturating_add(missed);
                deadline = t0 + interval * n;
                shared
                    .stats
                    .skipped
                    .fetch_add(u64::from(missed), Ordering::Relaxed);
            }
        }
        // Esperar al plazo **y** al aviso de parada con una sola llamada.
        match stop.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
        }

        let woke = Instant::now();
        let ctx = SampleContext::now().with_topics(shared.active_topics());
        let result = source.collect(&ctx);
        shared
            .stats
            .record(woke.saturating_duration_since(deadline), woke.elapsed());
        match result {
            Ok(snapshot) => {
                if failing {
                    info!("el sampler vuelve a producir snapshots");
                    failing = false;
                }
                let snapshot = Arc::new(snapshot);
                let for_ring = if snapshot.processes.is_some() {
                    shared.stats.process_samples.fetch_add(1, Ordering::Relaxed);
                    Arc::new(without_processes(&snapshot))
                } else {
                    Arc::clone(&snapshot)
                };
                shared.ring().push(for_ring);
                shared.stats.cycles.fetch_add(1, Ordering::Relaxed);
                // Sin receptores, `send` falla: no es un error, nadie escucha aún.
                let _ = sender.send(snapshot);
            }
            Err(err) => {
                shared.stats.failed.fetch_add(1, Ordering::Relaxed);
                if !failing {
                    warn!(%err, "ciclo sin snapshot");
                    failing = true;
                }
            }
        }
    }
    info!("sampler detenido");
}

/// Copia sin la lista de procesos: para el ring buffer (300 listas de ~300
/// procesos ocuparían varios MB para algo que ninguna vista precarga) y para
/// los streams que no pidieron procesos.
pub(super) fn without_processes(snapshot: &Snapshot) -> Snapshot {
    Snapshot {
        ts_ms: snapshot.ts_ms,
        cpu: snapshot.cpu.clone(),
        memory: snapshot.memory.clone(),
        disks: snapshot.disks.clone(),
        networks: snapshot.networks.clone(),
        processes: None,
    }
}

#[cfg(test)]
mod tests {
    //! Con una fuente falsa: los datos son de prueba y solo existen aquí.

    use std::sync::atomic::AtomicU32;

    use super::*;
    use crate::model::{CpuMetrics, CpuUsageSource, MemoryMetrics};

    /// Fuente de prueba: cuenta sus llamadas, puede fallar en algunas y
    /// tardar un tiempo fijo. Si el ciclo pide procesos, cuenta esa
    /// recolección aparte y devuelve una lista (vacía).
    struct FakeSource {
        calls: Arc<AtomicU32>,
        process_calls: Arc<AtomicU32>,
        fail_on: Vec<u32>,
        delay: Duration,
    }

    impl Collector for FakeSource {
        type Output = Snapshot;

        fn collect(&mut self, ctx: &SampleContext) -> Result<Snapshot, CollectError> {
            let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            thread::sleep(self.delay);
            if self.fail_on.contains(&call) {
                return Err(CollectError::Unavailable {
                    what: "prueba",
                    reason: "fallo simulado".to_owned(),
                });
            }
            let mut snapshot = snapshot(ctx.ts_ms, call);
            if ctx.topics.contains(Topic::Processes) {
                self.process_calls.fetch_add(1, Ordering::SeqCst);
                snapshot.processes = Some(vec![]);
            }
            Ok(snapshot)
        }
    }

    fn snapshot(ts_ms: u64, call: u32) -> Snapshot {
        Snapshot {
            ts_ms,
            cpu: CpuMetrics {
                total_pct: Some(call as f32),
                total_source: Some(CpuUsageSource::Pdh),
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
            processes: None,
        }
    }

    fn config(interval_ms: u64, ring: usize) -> SamplerConfig {
        SamplerConfig {
            interval: Duration::from_millis(interval_ms),
            ring_capacity: ring,
            channel_capacity: 16,
        }
    }

    type MakeFake = Box<dyn FnOnce() -> Result<FakeSource, CollectError> + Send>;

    /// Devuelve los contadores de llamadas y de recolecciones de procesos, y
    /// la función que crea la fuente.
    fn fake_counting(
        fail_on: Vec<u32>,
        delay: Duration,
    ) -> (Arc<AtomicU32>, Arc<AtomicU32>, MakeFake) {
        let calls = Arc::new(AtomicU32::new(0));
        let process_calls = Arc::new(AtomicU32::new(0));
        let (c, p) = (Arc::clone(&calls), Arc::clone(&process_calls));
        let make = Box::new(move || {
            Ok(FakeSource {
                calls: c,
                process_calls: p,
                fail_on,
                delay,
            })
        });
        (calls, process_calls, make)
    }

    fn fake(fail_on: Vec<u32>, delay: Duration) -> (Arc<AtomicU32>, MakeFake) {
        let (calls, _, make) = fake_counting(fail_on, delay);
        (calls, make)
    }

    /// Recibe hasta que llegue un snapshot que cumpla `wanted` (o falla tras 200).
    fn recv_until(
        rx: &mut broadcast::Receiver<Arc<Snapshot>>,
        wanted: impl Fn(&Snapshot) -> bool,
    ) -> Arc<Snapshot> {
        for _ in 0..200 {
            let snapshot = rx.blocking_recv().unwrap();
            if wanted(&snapshot) {
                return snapshot;
            }
        }
        panic!("no llegó el snapshot esperado");
    }

    #[test]
    fn without_topic_subscribers_processes_are_not_collected() {
        let (_, process_calls, make) = fake_counting(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 10), make).unwrap();
        let mut rx = sampler.subscribe();
        for _ in 0..5 {
            assert!(rx.blocking_recv().unwrap().processes.is_none());
        }
        assert_eq!(sampler.subscribers(Topic::Processes), 0);
        assert_eq!(process_calls.load(Ordering::SeqCst), 0);
        assert_eq!(sampler.stats().process_samples, 0);
    }

    #[test]
    fn a_topic_subscription_turns_processes_on_and_dropping_it_off() {
        let (_, process_calls, make) = fake_counting(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 10), make).unwrap();
        let mut rx = sampler.subscribe();

        let subscription = sampler.subscribe_topic(Topic::Processes);
        assert_eq!(subscription.topic(), Topic::Processes);
        assert_eq!(sampler.subscribers(Topic::Processes), 1);
        recv_until(&mut rx, |s| s.processes.is_some());
        assert!(sampler.stats().process_samples >= 1);

        drop(subscription);
        assert_eq!(sampler.subscribers(Topic::Processes), 0);
        // El ciclo en curso pudo leer los temas antes de soltar la suscripción:
        // como mucho llega un snapshot más con procesos.
        recv_until(&mut rx, |s| s.processes.is_none());
        let after = process_calls.load(Ordering::SeqCst);
        for _ in 0..5 {
            assert!(rx.blocking_recv().unwrap().processes.is_none());
        }
        assert_eq!(process_calls.load(Ordering::SeqCst), after);
    }

    #[test]
    fn processes_stay_on_while_any_subscription_remains() {
        let (_, _, make) = fake_counting(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 10), make).unwrap();
        let mut rx = sampler.subscribe();
        let first = sampler.subscribe_topic(Topic::Processes);
        let second = sampler.subscribe_topic(Topic::Processes);
        assert_eq!(sampler.subscribers(Topic::Processes), 2);
        drop(first);
        recv_until(&mut rx, |s| s.processes.is_some());
        for _ in 0..3 {
            assert!(rx.blocking_recv().unwrap().processes.is_some());
        }
        drop(second);
        recv_until(&mut rx, |s| s.processes.is_none());
    }

    #[test]
    fn the_ring_never_keeps_processes() {
        let (_, _, make) = fake_counting(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 50), make).unwrap();
        let mut rx = sampler.subscribe();
        let _subscription = sampler.subscribe_topic(Topic::Processes);
        for _ in 0..3 {
            recv_until(&mut rx, |s| s.processes.is_some());
        }
        let recent = sampler.recent();
        assert!(!recent.is_empty());
        assert!(recent.iter().all(|s| s.processes.is_none()));
    }

    #[test]
    fn a_subscription_outliving_the_sampler_is_harmless() {
        let (_, _, make) = fake_counting(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 10), make).unwrap();
        let subscription = sampler.subscribe_topic(Topic::Processes);
        sampler.shutdown();
        drop(subscription);
    }

    #[test]
    fn receivers_see_the_shutdown_even_with_a_live_topic_subscription() {
        // Si el emisor viviera en `Shared`, la suscripción lo mantendría vivo y
        // `blocking_recv` se quedaría esperando para siempre (tarea 3.11).
        let (_, _, make) = fake_counting(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 10), make).unwrap();
        let mut rx = sampler.subscribe();
        let subscription = sampler.subscribe_topic(Topic::Processes);
        sampler.shutdown();
        let closed = std::thread::spawn(move || {
            loop {
                match rx.blocking_recv() {
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return true,
                }
            }
        });
        let limit = Instant::now() + Duration::from_secs(2);
        while !closed.is_finished() && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(closed.is_finished(), "el receptor no vio el cierre");
        assert!(closed.join().unwrap());
        drop(subscription);
    }

    #[test]
    fn publishes_snapshots_to_subscribers_in_order() {
        let (_, make) = fake(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(20, 10), make).unwrap();
        let mut rx = sampler.subscribe();
        let first = rx.blocking_recv().unwrap();
        let second = rx.blocking_recv().unwrap();
        let (a, b) = (first.cpu.total_pct.unwrap(), second.cpu.total_pct.unwrap());
        assert!((b - a - 1.0).abs() < f32::EPSILON, "{a} -> {b}");
        assert!(second.ts_ms >= first.ts_ms);
    }

    #[test]
    fn the_ring_keeps_the_last_snapshots() {
        let (_, make) = fake(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 3), make).unwrap();
        let mut rx = sampler.subscribe();
        for _ in 0..6 {
            rx.blocking_recv().unwrap();
        }
        // `latest` antes que `recent`: si entre las dos llamadas llega otro
        // snapshot, el último leído sigue estando en la copia del ring.
        let latest = sampler.latest().unwrap();
        let recent = sampler.recent();
        assert_eq!(recent.len(), 3);
        let calls: Vec<f32> = recent.iter().map(|s| s.cpu.total_pct.unwrap()).collect();
        assert!(calls.windows(2).all(|w| w[1] > w[0]), "{calls:?}");
        assert!(recent.iter().any(|s| Arc::ptr_eq(s, &latest)));
    }

    #[test]
    fn failed_cycles_are_counted_and_skipped() {
        let (_, make) = fake(vec![2, 3], Duration::ZERO);
        let sampler = Sampler::spawn(config(10, 10), make).unwrap();
        let mut rx = sampler.subscribe();
        // Llegan la 1.ª y la 4.ª llamadas; la 2.ª y la 3.ª fallaron.
        let mut seen = vec![];
        while seen.len() < 2 {
            seen.push(rx.blocking_recv().unwrap().cpu.total_pct.unwrap());
        }
        assert!(seen.iter().all(|c| ![2.0, 3.0].contains(c)), "{seen:?}");
        assert!(sampler.stats().failed >= 2);
    }

    #[test]
    fn slow_cycles_skip_missed_deadlines_instead_of_bursting() {
        // Cada ciclo tarda 35 ms con un intervalo de 10 ms: se pierden plazos.
        let (calls, make) = fake(vec![], Duration::from_millis(35));
        let sampler = Sampler::spawn(config(10, 10), make).unwrap();
        thread::sleep(Duration::from_millis(400));
        let stats = sampler.stats();
        sampler.shutdown();
        assert!(stats.skipped > 0, "{stats:?}");
        assert!(calls.load(Ordering::SeqCst) > 0);
        // Con saltos, cada ciclo empieza como mucho ~1 intervalo tarde. Sin
        // ellos, el retraso crecería ~25 ms por ciclo (> 250 ms en 400 ms).
        assert!(stats.max_lateness < Duration::from_millis(100), "{stats:?}");
    }

    #[test]
    fn deadlines_do_not_drift() {
        // Cada ciclo tarda 10 ms de un intervalo de 50. Con `sleep(intervalo)`
        // el retraso crecería ≥ 10 ms por ciclo: > 150 ms entre los primeros y
        // los últimos de 20 ciclos. Con plazos fijos no crece. No se exige que
        // sea 0: en Windows un temporizador puede despertar ~15,6 ms tarde y la
        // máquina de CI puede estar cargada.
        let (_, make) = fake(vec![], Duration::from_millis(10));
        let sampler = Sampler::spawn(config(50, 10), make).unwrap();
        let mut rx = sampler.subscribe();
        let mut lateness = vec![];
        for _ in 0..20 {
            rx.blocking_recv().unwrap();
            lateness.push(sampler.stats().last_lateness.as_secs_f64() * 1_000.0);
        }
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
        let (first, last) = (mean(&lateness[..5]), mean(&lateness[15..]));
        assert!(
            last - first < 40.0,
            "el retraso crece: {first:.1} ms -> {last:.1} ms ({lateness:?})"
        );
    }
    /// Separación entre los `ts_ms` de los snapshots recibidos.
    fn gaps(snapshots: &[Arc<Snapshot>]) -> Vec<u64> {
        snapshots
            .windows(2)
            .map(|w| w[1].ts_ms - w[0].ts_ms)
            .collect()
    }

    fn recv_n(rx: &mut broadcast::Receiver<Arc<Snapshot>>, n: usize) -> Vec<Arc<Snapshot>> {
        (0..n).map(|_| rx.blocking_recv().unwrap()).collect()
    }

    #[test]
    fn the_interval_changes_without_restarting_the_thread() {
        let (_, make) = fake(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(20, 10), make).unwrap();
        let mut rx = sampler.subscribe();
        recv_n(&mut rx, 3);

        assert!(sampler.set_interval(Duration::from_millis(80)));
        assert!(
            !sampler.set_interval(Duration::from_millis(80)),
            "ya era ese"
        );
        assert_eq!(sampler.interval(), Duration::from_millis(80));
        // El primero puede llegar con el plazo viejo; después, cada 80 ms.
        let slow = recv_n(&mut rx, 6);
        let slow_gaps = gaps(&slow[1..]);
        assert!(
            slow_gaps.iter().all(|&g| (60..130).contains(&g)),
            "{slow_gaps:?}"
        );

        sampler.set_interval(Duration::from_millis(20));
        let fast = recv_n(&mut rx, 8);
        let fast_gaps = gaps(&fast[2..]);
        let mean = fast_gaps.iter().sum::<u64>() / fast_gaps.len() as u64;
        assert!(mean < 45, "{fast_gaps:?}");

        // La misma fuente todo el tiempo: el contador de llamadas (que va en
        // `total_pct`) sigue sin volver a empezar.
        let calls: Vec<f32> = slow
            .iter()
            .chain(&fast)
            .filter_map(|s| s.cpu.total_pct)
            .collect();
        assert!(calls.windows(2).all(|w| w[1] == w[0] + 1.0), "{calls:?}");
        assert!(calls[0] > 3.0);
        sampler.shutdown();
    }

    #[test]
    #[should_panic(expected = "el intervalo no puede ser cero")]
    fn a_zero_interval_is_rejected() {
        let (_, make) = fake(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(20, 10), make).unwrap();
        sampler.set_interval(Duration::ZERO);
    }

    #[test]
    fn shutdown_returns_promptly_even_with_a_long_interval() {
        let (_, make) = fake(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(60_000, 10), make).unwrap();
        let start = Instant::now();
        sampler.shutdown();
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_failing_source_is_reported_by_spawn() {
        let result = Sampler::spawn(config(10, 10), || -> Result<FakeSource, CollectError> {
            Err(CollectError::Os {
                api: "Prueba",
                code: 5,
            })
        });
        assert!(matches!(result, Err(CollectError::Os { code: 5, .. })));
    }

    #[test]
    fn a_panicking_source_is_reported_by_spawn() {
        let result = Sampler::spawn(config(10, 10), || -> Result<FakeSource, CollectError> {
            panic!("fallo al crear la fuente")
        });
        assert!(matches!(result, Err(CollectError::Unavailable { .. })));
    }

    #[test]
    fn dropping_the_sampler_stops_the_thread() {
        let (calls, make) = fake(vec![], Duration::ZERO);
        let sampler = Sampler::spawn(config(5, 10), make).unwrap();
        thread::sleep(Duration::from_millis(30));
        drop(sampler);
        let after_drop = calls.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(30));
        assert_eq!(calls.load(Ordering::SeqCst), after_drop);
    }
}
