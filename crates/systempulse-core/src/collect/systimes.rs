//! Uso total de CPU con `GetSystemTimes`, como **respaldo** de PDH (tarea 3.10).
//!
//! PDH `% Processor Time` es la fuente principal: coincide con el «Uso» del
//! Administrador de tareas. Pero con batería no da un valor válido en el 4–8 %
//! de las lecturas (`PDH_CALC_NEGATIVE_DENOMINATOR`), mientras que
//! `GetSystemTimes` no muestra anomalías en esos mismos instantes
//! (`docs/TESTING.md`, «Hallazgo: uso de CPU no válido con batería»). Por eso el
//! [`CpuCollector`](super::CpuCollector) lee los dos en cada ciclo y usa este
//! solo cuando PDH falla (ADR 0007, `docs/adr/0007-interfaz-fase-3.md`).
//!
//! **Limitaciones:** solo da el uso **total**, no por procesador lógico. Y no es
//! exactamente la misma medida que PDH: cuenta el tiempo de todos los
//! procesadores con los *ticks* del reloj del sistema (~15,6 ms), con otra base
//! de tiempo. La diferencia medida está en `docs/TESTING.md`. Con más de 64
//! procesadores lógicos (varios grupos) no se ha podido verificar.
//!
//! Junto con [`pdh`](super::pdh) y otros módulos de FFI, uno de los pocos sitios
//! del núcleo con `unsafe`.

#![allow(unsafe_code)]

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::GetSystemTimes;

use crate::error::CollectError;

/// Tiempos acumulados de todos los procesadores desde el arranque, en unidades
/// de 100 ns. El tiempo de kernel **incluye** el tiempo ocioso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemTimes {
    /// Tiempo ocioso.
    pub idle: u64,
    /// Tiempo en modo kernel, ocioso incluido.
    pub kernel: u64,
    /// Tiempo en modo usuario.
    pub user: u64,
}

impl SystemTimes {
    /// Lee los tiempos actuales.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] si `GetSystemTimes` falla.
    pub fn read() -> Result<Self, CollectError> {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: los tres punteros apuntan a `FILETIME` locales, válidos y
        // alineados, que viven hasta el final de la llamada; la función solo
        // escribe en ellos.
        unsafe {
            GetSystemTimes(
                Some(&raw mut idle),
                Some(&raw mut kernel),
                Some(&raw mut user),
            )
        }
        .map_err(|err| CollectError::Os {
            api: "GetSystemTimes",
            code: err.code().0.cast_unsigned(),
        })?;
        Ok(Self {
            idle: ticks(idle),
            kernel: ticks(kernel),
            user: ticks(user),
        })
    }
}

/// Une las dos mitades de un `FILETIME` en un número de 64 bits.
fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// Uso total de CPU, de 0 a 100, entre dos lecturas: el tiempo no ocioso
/// dividido entre el tiempo total (kernel + usuario).
///
/// Devuelve `None` (dato no disponible) si algún contador retrocedió, si no pasó
/// tiempo entre las lecturas o si el tiempo ocioso supera al total. En esos
/// casos calcular un porcentaje daría un dato falso.
#[must_use]
pub fn usage_pct(prev: SystemTimes, current: SystemTimes) -> Option<f64> {
    let idle = current.idle.checked_sub(prev.idle)?;
    let kernel = current.kernel.checked_sub(prev.kernel)?;
    let user = current.user.checked_sub(prev.user)?;
    let total = kernel.checked_add(user)?;
    if total == 0 || idle > total {
        return None;
    }
    // Los deltas de un intervalo (segundos × procesadores × 10⁷) están muy por
    // debajo de 2^53: la conversión a f64 es exacta.
    #[allow(clippy::cast_precision_loss)]
    let pct = (total - idle) as f64 / total as f64 * 100.0;
    Some(pct)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn times(idle: u64, kernel: u64, user: u64) -> SystemTimes {
        SystemTimes { idle, kernel, user }
    }

    #[test]
    fn filetime_halves_are_joined() {
        let time = FILETIME {
            dwLowDateTime: 0x0000_0002,
            dwHighDateTime: 0x0000_0001,
        };
        assert_eq!(ticks(time), 0x1_0000_0002);
    }

    #[test]
    fn usage_is_the_non_idle_share_of_kernel_plus_user() {
        // 10 unidades de tiempo: 7 ociosas (dentro de kernel) → 30 % de uso.
        let prev = times(100, 200, 300);
        let current = times(107, 208, 302);
        let pct = usage_pct(prev, current).unwrap();
        assert!((pct - 30.0).abs() < 1e-9, "{pct}");
    }

    #[test]
    fn fully_idle_and_fully_busy() {
        let prev = times(0, 0, 0);
        assert_eq!(usage_pct(prev, times(10, 10, 0)), Some(0.0));
        assert_eq!(usage_pct(prev, times(0, 4, 6)), Some(100.0));
    }

    #[test]
    fn no_elapsed_time_is_not_a_value() {
        let t = times(5, 10, 10);
        assert_eq!(usage_pct(t, t), None);
    }

    #[test]
    fn a_counter_going_backwards_is_not_a_value() {
        let prev = times(100, 200, 300);
        assert_eq!(usage_pct(prev, times(99, 210, 310)), None);
        assert_eq!(usage_pct(prev, times(105, 199, 310)), None);
        assert_eq!(usage_pct(prev, times(105, 210, 299)), None);
    }

    #[test]
    fn idle_larger_than_total_is_not_a_value() {
        assert_eq!(usage_pct(times(0, 0, 0), times(20, 10, 0)), None);
    }

    #[test]
    fn real_times_only_move_forward() {
        let first = SystemTimes::read().unwrap();
        // Trabajo suficiente para que pase al menos un tick de reloj.
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(50) {
            std::hint::spin_loop();
        }
        let second = SystemTimes::read().unwrap();
        assert!(second.idle >= first.idle);
        assert!(second.kernel >= first.kernel);
        assert!(second.user >= first.user);
        assert!(second.kernel + second.user > first.kernel + first.user);
        let pct = usage_pct(first, second).unwrap();
        assert!((0.0..=100.0).contains(&pct), "{pct}");
    }
}
