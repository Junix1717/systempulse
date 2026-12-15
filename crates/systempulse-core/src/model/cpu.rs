use serde::Serialize;
use ts_rs::TS;

/// Uso y frecuencia de la CPU en un ciclo (RF-02).
///
/// Validado contra el Administrador de tareas solo en el equipo de desarrollo
/// (i7-1255U, Windows 11 Home 26300): ver `docs/REQUIREMENTS.md`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CpuMetrics {
    /// Uso total de todos los procesadores lógicos, de 0 a 100: tiempo no
    /// ocioso (`% Processor Time`), como el «Uso» del Administrador de tareas.
    /// Si PDH no da un valor válido (le pasa con batería), sale de
    /// `GetSystemTimes`: ver [`Self::total_source`].
    pub total_pct: Option<f32>,
    /// De dónde salió [`Self::total_pct`]; `None` cuando no hay valor.
    pub total_source: Option<CpuUsageSource>,
    /// Uso de cada procesador lógico, de 0 a 100, ordenado por número de
    /// procesador (CPU 0, CPU 1…). Vacío si no está disponible.
    pub per_core_pct: Vec<Option<f32>>,
    /// Frecuencia **nominal** media en MHz (`Processor Frequency`): la
    /// «Velocidad» del Administrador de tareas. No refleja el turbo ni el
    /// throttling: puede quedarse fija mientras el reloj real sube o baja.
    pub nominal_freq_mhz: Option<u32>,
    /// Frecuencia **efectiva estimada** en MHz: `% Processor Performance` ×
    /// media de las bases por núcleo. Sube por encima de la base con turbo y
    /// baja por debajo con throttling. Es una estimación y solo un **indicio**
    /// de turbo o throttling: ni una medida exacta del reloj ni una medida
    /// térmica.
    pub effective_freq_mhz: Option<u32>,
}

/// Fuente del uso total de CPU de un ciclo (ADR 0007).
///
/// En JSON: `"pdh"` o `"systemTimes"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CpuUsageSource {
    /// PDH `% Processor Time`: la fuente principal, validada contra el
    /// Administrador de tareas.
    Pdh,
    /// `GetSystemTimes`: respaldo cuando PDH no da un valor válido. Solo da el
    /// total; no es exactamente la misma medida (diferencia en
    /// `docs/TESTING.md`).
    SystemTimes,
}
