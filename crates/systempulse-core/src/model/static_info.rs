use serde::Serialize;
use ts_rs::TS;

/// Datos del equipo que no cambian mientras la app está abierta.
///
/// Se piden una sola vez (`get_static_info`) en lugar de viajar en cada snapshot.
/// Se obtienen con [`collect::static_info`](crate::collect::static_info).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StaticInfo {
    /// Modelo del procesador, por ejemplo `12th Gen Intel(R) Core(TM) i7-1255U`.
    pub cpu_model: String,
    /// Núcleos físicos.
    pub physical_cores: Option<u32>,
    /// Procesadores lógicos (hilos), en el mismo orden que
    /// [`CpuMetrics::per_core_pct`](crate::model::CpuMetrics::per_core_pct).
    pub logical_cores: u32,
    /// Frecuencia base en MHz: la mayor de [`Self::per_core_base_mhz`], que es la
    /// que el Administrador de tareas muestra como «velocidad base».
    pub base_freq_mhz: Option<u32>,
    /// Frecuencia base de cada procesador lógico, en MHz y en el mismo orden que
    /// `per_core_pct`. En CPU híbridas distingue los núcleos de rendimiento (P,
    /// base mayor) de los de eficiencia (E). Vacío si no está disponible.
    pub per_core_base_mhz: Vec<u32>,
    /// Versión de Windows, por ejemplo `Windows 11 Home 26300`.
    pub os_version: Option<String>,
    pub hostname: Option<String>,
    pub total_memory_bytes: u64,
    /// Momento del arranque de Windows, en milisegundos Unix UTC (con precisión
    /// de segundos). La UI calcula el tiempo encendido (*uptime*) restándolo de
    /// la hora actual. `None` si no se pudo leer.
    pub boot_time_ms: Option<u64>,
}
