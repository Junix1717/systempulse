//! Motor de muestreo (tarea 2.8).
//!
//! El [`Sampler`] corre en un hilo del sistema operativo propio y es el **único
//! dueño** de los recolectores: los crea dentro de ese hilo (la consulta PDH de
//! la CPU no es `Send`) y los llama una vez por ciclo. Por eso no hace falta
//! ningún `Mutex` alrededor de ellos.
//!
//! Cada ciclo produce un [`Snapshot`] inmutable, que se comparte como
//! `Arc<Snapshot>`:
//!
//! - se **publica** por un canal `tokio::sync::broadcast` (la UI, el escritor de
//!   SQLite…, cada uno con su receptor: [`Sampler::subscribe`]);
//! - se guarda en un **ring buffer** con los últimos N (por defecto 300, 5 min a
//!   1 s; [ADR 0006]) para que las vistas no arranquen vacías: [`Sampler::recent`];
//! - el [`StreamHub`] lo reparte entre los streams de la UI (tarea 3.11), cada
//!   uno con cancelación explícita y con procesos solo si los pidió.
//!
//! **Temporización por plazo fijo:** el ciclo N empieza en `t0 + N·intervalo`, no
//! tras un `sleep(intervalo)`, así que el retraso de un ciclo no se arrastra a
//! los siguientes. Si un ciclo tarda más de un intervalo, los plazos perdidos se
//! saltan (y se cuentan en [`SamplerStats::skipped`]) en vez de encadenar
//! muestras seguidas.
//!
//! [ADR 0006]: https://github.com/Junix1717/systempulse/blob/main/docs/adr/0006-frecuencias-y-retencion.md
//! [`Snapshot`]: crate::model::Snapshot

mod ring;
mod sampler;
#[cfg(windows)]
mod source;
mod stream;

use std::time::Duration;

pub use crate::collect::{Topic, Topics};
pub use sampler::{RecentSnapshots, Sampler, SamplerStats, TopicSubscription};
#[cfg(windows)]
pub use source::SystemSource;
pub use stream::{SinkClosed, SnapshotSink, StreamHub, StreamId};

/// Intervalo de muestreo por defecto (ADR 0006).
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(1);
/// Intervalo mínimo que puede elegir el usuario (RNF-10).
pub const MIN_INTERVAL: Duration = Duration::from_millis(500);
/// Intervalo máximo que puede elegir el usuario (ADR 0006).
pub const MAX_INTERVAL: Duration = Duration::from_secs(5);
/// Snapshots que guarda el ring buffer por defecto: 5 min a 1 s (ADR 0006).
pub const DEFAULT_RING_CAPACITY: usize = 300;
/// Mensajes que puede acumular un receptor lento antes de perder los más
/// viejos (`Lagged`). Solo importa el último snapshot, así que basta con pocos.
pub const DEFAULT_CHANNEL_CAPACITY: usize = 16;

/// Configuración del [`Sampler`].
///
/// El motor acepta cualquier intervalo mayor que cero (las pruebas usan
/// milisegundos); el rango del usuario (500 ms – 5 s) se aplica con
/// [`clamp_interval`] al leer los ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SamplerConfig {
    pub interval: Duration,
    pub ring_capacity: usize,
    pub channel_capacity: usize,
}

impl Default for SamplerConfig {
    fn default() -> Self {
        Self {
            interval: DEFAULT_INTERVAL,
            ring_capacity: DEFAULT_RING_CAPACITY,
            channel_capacity: DEFAULT_CHANNEL_CAPACITY,
        }
    }
}

/// Ajusta un intervalo elegido por el usuario al rango permitido.
///
/// ```
/// use std::time::Duration;
/// use systempulse_core::engine::{MAX_INTERVAL, MIN_INTERVAL, clamp_interval};
///
/// assert_eq!(clamp_interval(Duration::from_millis(100)), MIN_INTERVAL);
/// assert_eq!(clamp_interval(Duration::from_secs(2)), Duration::from_secs(2));
/// assert_eq!(clamp_interval(Duration::from_secs(60)), MAX_INTERVAL);
/// ```
#[must_use]
pub fn clamp_interval(interval: Duration) -> Duration {
    interval.clamp(MIN_INTERVAL, MAX_INTERVAL)
}
