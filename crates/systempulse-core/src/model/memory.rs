use serde::Serialize;
use ts_rs::TS;

/// Memoria física, memoria comprometida y archivo de paginación (RF-03), en bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MemoryMetrics {
    /// Memoria física utilizable por Windows.
    pub total_bytes: u64,
    /// Memoria que se puede asignar sin paginar (incluye la lista *standby*).
    pub available_bytes: u64,
    /// Total menos disponible.
    pub used_bytes: u64,
    /// Memoria virtual comprometida («Confirmada» en el Administrador de tareas).
    pub commit_used_bytes: u64,
    /// Límite de la memoria comprometida (RAM + archivo de paginación).
    pub commit_limit_bytes: u64,
    /// Parte usada del archivo de paginación.
    pub pagefile_used_bytes: u64,
    /// Tamaño actual del archivo de paginación.
    pub pagefile_total_bytes: u64,
}
