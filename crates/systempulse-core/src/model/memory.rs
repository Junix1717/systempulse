use serde::Serialize;
use ts_rs::TS;

/// Memoria física, memoria comprometida y archivo de paginación (RF-03), en bytes.
///
/// Definiciones y comparación con el Administrador de tareas en
/// `docs/REQUIREMENTS.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MemoryMetrics {
    /// Memoria física utilizable por Windows.
    pub total_bytes: u64,
    /// Memoria que se puede asignar sin paginar: listas *standby*, libre y a cero.
    pub available_bytes: u64,
    /// Total menos disponible. Incluye la lista *modificada*, que el
    /// Administrador de tareas no cuenta en «En uso» (suele ser < 1 % de la RAM).
    pub used_bytes: u64,
    /// Memoria virtual comprometida («Confirmada» en el Administrador de tareas).
    pub commit_used_bytes: u64,
    /// Límite de la memoria comprometida (RAM + archivo de paginación).
    pub commit_limit_bytes: u64,
    /// Parte usada de los archivos de paginación (suma de todos). None si
    /// no se pudo leer; 0 si no hay archivo de paginación.
    pub pagefile_used_bytes: Option<u64>,
    /// Tamaño actual de los archivos de paginación (suma de todos; puede
    /// crecer hasta el máximo configurado). None si no se pudo leer.
    pub pagefile_total_bytes: Option<u64>,
}
