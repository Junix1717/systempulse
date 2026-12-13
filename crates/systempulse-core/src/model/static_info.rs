use serde::Serialize;
use ts_rs::TS;

/// Datos del equipo que no cambian mientras la app está abierta.
///
/// Se piden una sola vez (`get_static_info`) en lugar de viajar en cada snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StaticInfo {
    /// Modelo del procesador, por ejemplo `12th Gen Intel(R) Core(TM) i7-1255U`.
    pub cpu_model: String,
    pub physical_cores: u32,
    pub logical_cores: u32,
    /// Frecuencia base en MHz.
    pub base_freq_mhz: u32,
    /// Versión de Windows, por ejemplo `Windows 11 Home 26300`.
    pub os_version: String,
    pub hostname: String,
    pub total_memory_bytes: u64,
}
