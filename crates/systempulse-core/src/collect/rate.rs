//! Conversión de contadores acumulados en tasas por segundo.

use std::time::Instant;

/// Tasa por segundo entre dos lecturas de un contador acumulado (bytes leídos,
/// bytes recibidos…).
///
/// `prev` y `current` son `(valor del contador, instante de la lectura)`. El
/// tiempo se mide con el reloj monotónico real entre las dos lecturas, no con el
/// intervalo nominal del sampler, que puede variar.
///
/// Devuelve `None` (dato no disponible) si:
///
/// - es la primera lectura (`prev` es `None`);
/// - el contador retrocedió: el adaptador o el disco se reinició, o el contador
///   se desbordó. Calcular una tasa negativa o gigantesca sería un dato falso;
/// - no ha pasado tiempo entre las lecturas (evita dividir entre cero).
///
/// ```
/// use std::time::{Duration, Instant};
/// use systempulse_core::collect::rate_per_sec;
///
/// let t0 = Instant::now();
/// let t1 = t0 + Duration::from_millis(500);
/// // 1 000 bytes en medio segundo = 2 000 B/s.
/// assert_eq!(rate_per_sec(Some((4_000, t0)), (5_000, t1)), Some(2_000.0));
/// assert_eq!(rate_per_sec(None, (5_000, t1)), None);
/// ```
#[must_use]
pub fn rate_per_sec(prev: Option<(u64, Instant)>, current: (u64, Instant)) -> Option<f64> {
    let (prev_value, prev_at) = prev?;
    let (value, at) = current;
    // `checked_sub` devuelve `None` si el contador retrocedió.
    let delta = value.checked_sub(prev_value)?;
    let elapsed = at.saturating_duration_since(prev_at);
    if elapsed.is_zero() {
        return None;
    }
    // u64 → f64 pierde precisión solo por encima de 2^53 bytes por intervalo
    // (9 PB): irrelevante para tasas de disco o de red.
    Some(delta as f64 / elapsed.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn computes_bytes_per_second_from_the_real_elapsed_time() {
        let t0 = Instant::now();
        // 3 MB en 1,5 s = 2 MB/s.
        let rate = rate_per_sec(Some((1_000_000, t0)), (4_000_000, at(t0, 1_500)));
        assert_eq!(rate, Some(2_000_000.0));
    }

    #[test]
    fn unchanged_counter_is_zero_not_none() {
        // Sin tráfico la tasa es realmente 0: es un dato, no una ausencia de dato.
        let t0 = Instant::now();
        assert_eq!(
            rate_per_sec(Some((500, t0)), (500, at(t0, 1_000))),
            Some(0.0)
        );
    }

    #[test]
    fn first_reading_has_no_rate() {
        assert_eq!(rate_per_sec(None, (500, Instant::now())), None);
    }

    #[test]
    fn counter_going_backwards_has_no_rate() {
        let t0 = Instant::now();
        assert_eq!(rate_per_sec(Some((900, t0)), (100, at(t0, 1_000))), None);
    }

    #[test]
    fn zero_elapsed_time_has_no_rate() {
        let t0 = Instant::now();
        assert_eq!(rate_per_sec(Some((100, t0)), (200, t0)), None);
    }

    #[test]
    fn current_reading_before_previous_has_no_rate() {
        // `Instant` no retrocede, pero un llamador podría pasar las lecturas al
        // revés: `saturating_duration_since` da 0 y la función no hace `panic`.
        let t0 = Instant::now();
        assert_eq!(rate_per_sec(Some((100, at(t0, 1_000))), (200, t0)), None);
    }
}
