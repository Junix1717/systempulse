use serde::Serialize;
use ts_rs::TS;

/// Uso y frecuencia de la CPU en un ciclo (RF-02).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CpuMetrics {
    /// Uso total de todos los procesadores lógicos, de 0 a 100, como en el
    /// Administrador de tareas (`% Processor Utility`).
    pub total_pct: Option<f32>,
    /// Uso de cada procesador lógico, de 0 a 100, ordenado por número de
    /// procesador (CPU 0, CPU 1…). Vacío si no está disponible.
    pub per_core_pct: Vec<Option<f32>>,
    /// Frecuencia efectiva media en MHz (`% Processor Performance` × media de las bases por núcleo).
    /// Puede superar la frecuencia base con turbo. Es solo un indicio de throttling,
    /// nunca una medida térmica.
    pub effective_freq_mhz: Option<u32>,
}
