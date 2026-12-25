//! Recolectores de métricas (tarea 2.2: el contrato; 2.3–2.7: las implementaciones).
//!
//! Cada recurso (CPU, memoria, discos, red, procesos) tiene su recolector, que
//! implementa [`Collector`]. El sampler (tarea 2.8) es el único dueño de todos
//! ellos y los llama una vez por ciclo con el mismo [`SampleContext`].

// Los recolectores leen APIs de Windows (PDH, psapi, IP Helper, ntdll): solo se compilan ahí.
#[cfg(windows)]
mod cpu;
#[cfg(windows)]
mod disk;
#[cfg(windows)]
mod iphlp;
#[cfg(windows)]
mod memory;
#[cfg(windows)]
mod network;
#[cfg(windows)]
mod ntproc;
#[cfg(windows)]
mod pdh;
#[cfg(windows)]
mod power;
#[cfg(windows)]
mod process;
#[cfg(windows)]
mod psapi;
mod rate;
#[cfg(windows)]
mod static_info;
#[cfg(windows)]
mod systimes;

use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
pub use cpu::CpuCollector;
#[cfg(windows)]
pub use disk::DiskCollector;
#[cfg(windows)]
pub use memory::MemoryCollector;
#[cfg(windows)]
pub use network::NetworkCollector;
#[cfg(windows)]
pub use power::processor_base_mhz;
#[cfg(windows)]
pub use process::{ProcessCollector, process_detail};
pub use rate::rate_per_sec;
#[cfg(windows)]
pub use static_info::static_info;

use crate::error::CollectError;

/// Contrato común de los recolectores de métricas.
///
/// # Diseño
///
/// - **`type Output`** (tipo asociado): cada recolector produce exactamente un
///   tipo, por ejemplo [`CpuMetrics`](crate::model::CpuMetrics) o
///   `Vec<DiskMetrics>`.
/// - **`&mut self`**: el recolector guarda su lectura anterior (contadores
///   acumulados e instante) para calcular tasas y porcentajes en la siguiente.
///   Por eso la primera muestra suele dar `None` en esos campos.
/// - **Despacho estático:** el sampler guarda cada recolector con su tipo
///   concreto (o como parámetro genérico, para sustituirlo en pruebas), no como
///   `Box<dyn Collector>`. No hay coste de indirección.
/// - **Sin `Send` en el trait:** lo exige el sampler al mover los recolectores a
///   su hilo. Así queda claro dónde hace falta y por qué.
///
/// # Errores
///
/// Devuelve `Err` solo si no puede producir **nada** (ver [`CollectError`]).
/// Los fallos parciales se expresan con campos `None` en la salida.
///
/// # Ejemplo
///
/// ```
/// use systempulse_core::collect::{Collector, SampleContext};
/// use systempulse_core::error::CollectError;
///
/// /// Recolector mínimo: cuenta cuántas muestras se han tomado.
/// struct Counter {
///     samples: u64,
/// }
///
/// impl Collector for Counter {
///     type Output = u64;
///
///     fn collect(&mut self, _ctx: &SampleContext) -> Result<u64, CollectError> {
///         self.samples += 1;
///         Ok(self.samples)
///     }
/// }
///
/// let mut counter = Counter { samples: 0 };
/// let ctx = SampleContext::now();
/// assert_eq!(counter.collect(&ctx), Ok(1));
/// assert_eq!(counter.collect(&ctx), Ok(2));
/// ```
pub trait Collector {
    /// Métricas que produce una muestra.
    type Output;

    /// Toma una muestra.
    ///
    /// # Errors
    ///
    /// [`CollectError`] si no se pudo obtener ninguna métrica de este recurso.
    fn collect(&mut self, ctx: &SampleContext) -> Result<Self::Output, CollectError>;
}

/// Datos del ciclo de muestreo, iguales para todos los recolectores del ciclo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleContext {
    /// Reloj **monotónico**: nunca retrocede, aunque Windows ajuste la hora.
    /// Se usa para medir el tiempo real entre dos muestras al calcular tasas.
    pub now: Instant,
    /// Reloj de pared en milisegundos Unix UTC: la marca de tiempo del
    /// [`Snapshot`](crate::model::Snapshot) de este ciclo.
    pub ts_ms: u64,
    /// Qué datos opcionales pide alguien en este ciclo (tarea 2.9).
    pub topics: Topics,
}

impl SampleContext {
    /// Contexto con la hora actual de ambos relojes y sin temas opcionales.
    #[must_use]
    pub fn now() -> Self {
        Self {
            now: Instant::now(),
            ts_ms: unix_millis(SystemTime::now()),
            topics: Topics::default(),
        }
    }

    /// El mismo contexto, pidiendo los temas `topics`.
    #[must_use]
    pub fn with_topics(self, topics: Topics) -> Self {
        Self { topics, ..self }
    }
}

/// Datos opcionales, que solo se recolectan si alguien está suscrito.
///
/// El resto del [`Snapshot`](crate::model::Snapshot) (CPU, memoria, discos y
/// red) se recolecta siempre: cuesta ~3 ms por ciclo y lo necesitan el
/// historial y la vista general.
///
/// En el IPC viaja en `camelCase` (`"processes"`): el frontend lo usa en `subscribe`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Topic {
    /// La lista de procesos (~5 ms por ciclo, la parte más cara: ADR 0006).
    Processes,
}

/// Temas pedidos en un ciclo. Por defecto, ninguno.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Topics {
    pub processes: bool,
}

impl Topics {
    /// Si `topic` está pedido.
    #[must_use]
    pub const fn contains(self, topic: Topic) -> bool {
        match topic {
            Topic::Processes => self.processes,
        }
    }
}

/// Milisegundos Unix de `time`. Una hora anterior a 1970 (reloj mal configurado)
/// da 0 en lugar de hacer `panic`.
#[must_use]
pub fn unix_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        // `as_millis` devuelve u128; un u64 alcanza para 584 millones de años.
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn unix_millis_counts_from_the_epoch() {
        let time = UNIX_EPOCH + Duration::from_millis(1_765_650_000_123);
        assert_eq!(unix_millis(time), 1_765_650_000_123);
    }

    #[test]
    fn unix_millis_before_the_epoch_is_zero() {
        let time = UNIX_EPOCH - Duration::from_secs(1);
        assert_eq!(unix_millis(time), 0);
    }

    #[test]
    fn sample_context_now_is_after_2026() {
        // 2026-01-01T00:00:00Z = 1_767_225_600_000 ms.
        assert!(SampleContext::now().ts_ms >= 1_767_225_600_000);
    }

    /// Recolector **falso**, solo para pruebas: lee un contador acumulado de una
    /// secuencia fija y calcula su tasa con la lectura anterior, como harán los
    /// recolectores de discos y red. Demuestra que el contrato sirve para eso.
    struct ScriptedCounter {
        readings: std::vec::IntoIter<Result<u64, CollectError>>,
        previous: Option<(u64, Instant)>,
    }

    impl Collector for ScriptedCounter {
        type Output = Option<f64>;

        fn collect(&mut self, ctx: &SampleContext) -> Result<Option<f64>, CollectError> {
            let value = self.readings.next().expect("lecturas suficientes")?;
            let rate = rate_per_sec(self.previous, (value, ctx.now));
            self.previous = Some((value, ctx.now));
            Ok(rate)
        }
    }

    #[test]
    fn collector_keeps_its_previous_reading_to_compute_rates() {
        let mut collector = ScriptedCounter {
            readings: vec![Ok(1_000), Ok(3_000), Ok(3_500)].into_iter(),
            previous: None,
        };
        let start = Instant::now();
        let ctx_at = |ms| SampleContext {
            now: start + Duration::from_millis(ms),
            ts_ms: 0,
            topics: Topics::default(),
        };

        assert_eq!(collector.collect(&ctx_at(0)), Ok(None), "primera muestra");
        assert_eq!(collector.collect(&ctx_at(1_000)), Ok(Some(2_000.0)));
        assert_eq!(collector.collect(&ctx_at(1_500)), Ok(Some(1_000.0)));
    }

    #[test]
    fn collector_error_is_returned_as_is() {
        let failure = CollectError::Os {
            api: "PdhCollectQueryData",
            code: 0x800007D5,
        };
        let mut collector = ScriptedCounter {
            readings: vec![Err(failure.clone())].into_iter(),
            previous: None,
        };
        assert_eq!(collector.collect(&SampleContext::now()), Err(failure));
    }
}
