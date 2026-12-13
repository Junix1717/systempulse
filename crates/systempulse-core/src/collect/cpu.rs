//! Recolector de CPU (tarea 2.3).
//!
//! | Métrica | Fuente |
//! | --- | --- |
//! | Uso total y por núcleo | PDH `Processor Information\% Processor Utility`, recortado a 0–100 |
//! | Frecuencia efectiva | PDH `% Processor Performance` (`_Total`) × **media** de las bases por núcleo |
//! | Base por núcleo | `CallNtPowerInformation` → `MaxMhz` (ver [`power`](super::power)) |
//!
//! **Por qué `% Processor Utility` y no `% Processor Time`** (lo que usa
//! sysinfo): el segundo solo cuenta el tiempo no ocioso; el primero lo escala
//! además por la frecuencia real frente a la base, y es lo que muestra el
//! Administrador de tareas desde Windows 8. Con carga y turbo se separaron hasta
//! 11 puntos en el equipo de desarrollo (medición en `docs/REQUIREMENTS.md`).

use tracing::{info, warn};

use super::pdh::{CounterId, PdhQuery};
use super::power::processor_base_mhz;
use super::{Collector, SampleContext};
use crate::error::CollectError;
use crate::model::CpuMetrics;

const TOTAL_UTILITY: &str = r"\Processor Information(_Total)\% Processor Utility";
const CORE_UTILITY: &str = r"\Processor Information(*)\% Processor Utility";
const TOTAL_PERFORMANCE: &str = r"\Processor Information(_Total)\% Processor Performance";

/// Recolector de [`CpuMetrics`].
///
/// Al crearse toma ya una primera muestra de PDH, de modo que la primera llamada
/// a [`Collector::collect`] (al menos unos milisegundos después) tiene valores.
#[derive(Debug)]
pub struct CpuCollector {
    query: PdhQuery,
    total_utility: CounterId,
    core_utility: CounterId,
    total_performance: CounterId,
    /// Media de las bases por núcleo, para la frecuencia efectiva.
    mean_base_mhz: Option<f64>,
    /// Campos que fallaron en la muestra anterior: así un contador roto deja un
    /// solo `warn!` en el log, no uno por segundo.
    failing: Failing,
}

#[derive(Debug, Default)]
struct Failing {
    total: bool,
    per_core: bool,
    frequency: bool,
}

impl CpuCollector {
    /// Abre la consulta PDH con los contadores de CPU.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] si no se puede abrir la consulta o falta alguno de
    /// los contadores de uso.
    pub fn new() -> Result<Self, CollectError> {
        let mut query = PdhQuery::open()?;
        let total_utility = query.add_counter(TOTAL_UTILITY)?;
        let core_utility = query.add_counter(CORE_UTILITY)?;
        let total_performance = query.add_counter(TOTAL_PERFORMANCE)?;
        let mean_base_mhz = match processor_base_mhz() {
            Ok(bases) => mean_base_mhz(&bases),
            Err(err) => {
                warn!(%err, "sin frecuencia base: la frecuencia efectiva no estará disponible");
                None
            }
        };
        query.collect()?;
        Ok(Self {
            query,
            total_utility,
            core_utility,
            total_performance,
            mean_base_mhz,
            failing: Failing::default(),
        })
    }
}

impl Collector for CpuCollector {
    type Output = CpuMetrics;

    fn collect(&mut self, _ctx: &SampleContext) -> Result<CpuMetrics, CollectError> {
        // Si no se puede tomar la muestra, no hay ninguna métrica: es un `Err`.
        self.query.collect()?;

        let total_pct = report(
            "uso total de CPU",
            &mut self.failing.total,
            self.query.value(self.total_utility),
        )
        .flatten()
        .and_then(to_pct);

        let per_core_pct = report(
            "uso por núcleo",
            &mut self.failing.per_core,
            self.query.values_by_instance(self.core_utility),
        )
        .flatten()
        .map(|values| {
            by_processor(values)
                .into_iter()
                .map(|value| value.and_then(to_pct))
                .collect()
        })
        .unwrap_or_default();

        let performance = report(
            "frecuencia efectiva",
            &mut self.failing.frequency,
            self.query.value(self.total_performance),
        )
        .flatten();
        let effective_freq_mhz = performance
            .zip(self.mean_base_mhz)
            .and_then(|(pct, base)| to_mhz(pct / 100.0 * base));

        Ok(CpuMetrics {
            total_pct,
            per_core_pct,
            effective_freq_mhz,
        })
    }
}

/// Media de las frecuencias base: la base del procesador lógico «promedio».
///
/// `% Processor Performance (_Total)` es la media del rendimiento de todos los
/// procesadores, cada uno respecto a **su** base. Multiplicarlo por la base mayor
/// (la de los P-cores) sobrestimaba la velocidad un 25 % en una CPU híbrida.
fn mean_base_mhz(bases: &[u32]) -> Option<f64> {
    if bases.is_empty() {
        return None;
    }
    let sum: f64 = bases.iter().copied().map(f64::from).sum();
    // Hay como mucho unos pocos miles de procesadores: la conversión es exacta.
    #[allow(clippy::cast_precision_loss)]
    Some(sum / bases.len() as f64)
}
/// Registra el error de un campo solo cuando empieza a fallar y su recuperación;
/// devuelve el valor si lo hay.
fn report<T>(field: &str, failing: &mut bool, result: Result<T, CollectError>) -> Option<T> {
    match result {
        Ok(value) => {
            if *failing {
                info!(field, "la métrica vuelve a estar disponible");
                *failing = false;
            }
            Some(value)
        }
        Err(err) => {
            if !*failing {
                warn!(field, %err, "métrica no disponible");
                *failing = true;
            }
            None
        }
    }
}

/// Número de procesador de una instancia de `Processor Information`: `"0,3"` es
/// el procesador 3 del grupo 0. Los totales (`_Total`, `0,_Total`) dan `None`.
fn processor_number(instance: &str) -> Option<(u16, u16)> {
    let (group, index) = instance.split_once(',')?;
    Some((group.parse().ok()?, index.parse().ok()?))
}

/// Valores por procesador lógico en su orden numérico (grupo, índice). PDH los
/// devuelve en orden de texto (`0,0`, `0,1`, `0,10`, `0,11`, `0,2`…), que
/// mezclaría los núcleos.
fn by_processor<T>(values: Vec<(String, T)>) -> Vec<T> {
    let mut cores: Vec<_> = values
        .into_iter()
        .filter_map(|(instance, value)| processor_number(&instance).map(|n| (n, value)))
        .collect();
    cores.sort_by_key(|(number, _)| *number);
    cores.into_iter().map(|(_, value)| value).collect()
}

/// Porcentaje de uso recortado a 0–100, como el Administrador de tareas:
/// `% Processor Utility` supera 100 con turbo.
fn to_pct(value: f64) -> Option<f32> {
    // La precisión de f32 (7 cifras) sobra para un porcentaje.
    #[allow(clippy::cast_possible_truncation)]
    value.is_finite().then(|| value.clamp(0.0, 100.0) as f32)
}

/// MHz redondeados; `None` si el valor no es un número positivo razonable.
fn to_mhz(value: f64) -> Option<u32> {
    (value.is_finite() && value > 0.0 && value < f64::from(u32::MAX)).then(|| {
        // El rango se comprueba justo arriba.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let mhz = value.round() as u32;
        mhz
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_number_parses_group_and_index() {
        assert_eq!(processor_number("0,10"), Some((0, 10)));
        assert_eq!(processor_number("1,3"), Some((1, 3)));
    }

    #[test]
    fn totals_are_not_processors() {
        assert_eq!(processor_number("_Total"), None);
        assert_eq!(processor_number("0,_Total"), None);
    }

    #[test]
    fn processors_are_sorted_numerically_not_as_text() {
        let pdh_order = ["0,0", "0,1", "0,10", "0,11", "0,2", "0,_Total", "_Total"];
        let values = pdh_order
            .iter()
            .map(|name| ((*name).to_owned(), (*name).to_owned()))
            .collect();
        assert_eq!(by_processor(values), ["0,0", "0,1", "0,2", "0,10", "0,11"]);
    }

    #[test]
    fn processors_of_a_second_group_come_after_the_first() {
        let values = vec![("1,0".to_owned(), 64), ("0,63".to_owned(), 63)];
        assert_eq!(by_processor(values), [63, 64]);
    }

    #[test]
    fn usage_is_clamped_to_0_100() {
        assert_eq!(to_pct(42.5), Some(42.5));
        assert_eq!(to_pct(117.3), Some(100.0));
        assert_eq!(to_pct(-0.4), Some(0.0));
        assert_eq!(to_pct(f64::NAN), None);
    }

    #[test]
    fn mhz_are_rounded_and_validated() {
        assert_eq!(to_mhz(1_914.6), Some(1_915));
        assert_eq!(to_mhz(0.0), None);
        assert_eq!(to_mhz(-5.0), None);
        assert_eq!(to_mhz(f64::INFINITY), None);
    }

    #[test]
    fn mean_base_of_a_hybrid_cpu() {
        // i7-1255U: 4 hilos de P-cores a 1700 MHz y 8 E-cores a 1200 MHz.
        let bases = [
            1700, 1700, 1700, 1700, 1200, 1200, 1200, 1200, 1200, 1200, 1200, 1200,
        ];
        let mean = mean_base_mhz(&bases).unwrap();
        assert!((mean - 1_366.67).abs() < 0.01, "{mean}");
        assert_eq!(mean_base_mhz(&[]), None);
    }

    #[test]
    fn a_failing_field_is_reported_once() {
        let mut failing = false;
        let err = || CollectError::Os {
            api: "Pdh",
            code: 1,
        };
        assert_eq!(report("x", &mut failing, Err::<u8, _>(err())), None);
        assert!(failing);
        assert_eq!(report("x", &mut failing, Err::<u8, _>(err())), None);
        assert!(failing, "sigue fallando sin volver a avisar");
        assert_eq!(report("x", &mut failing, Ok(7u8)), Some(7));
        assert!(!failing, "se recuperó");
    }
}
