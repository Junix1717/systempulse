use serde::Serialize;
use ts_rs::TS;

/// Uso y frecuencia de la CPU en un ciclo (RF-02).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CpuMetrics {
    /// Uso total de todos los procesadores lógicos, de 0 a 100.
    pub total_pct: Option<f32>,
    /// Uso de cada procesador lógico, de 0 a 100, en el orden del sistema.
    pub per_core_pct: Vec<Option<f32>>,
    /// Frecuencia efectiva en MHz (`% Processor Performance` × frecuencia base).
    /// Puede superar la frecuencia base con turbo. Es solo un indicio de throttling,
    /// nunca una medida térmica.
    pub effective_freq_mhz: Option<u32>,
}
