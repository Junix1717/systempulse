use serde::Serialize;
use ts_rs::TS;

/// Consumo de un proceso en un ciclo (RF-06).
///
/// El detalle (ruta, usuario, inicio, padre) no va aquí: se pide bajo demanda con
/// `get_process_detail` para no enviarlo cada segundo por cada proceso.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProcessMetrics {
    pub pid: u32,
    pub name: String,
    /// Uso de CPU **normalizado entre los procesadores lógicos**, de 0 a 100, como el
    /// Administrador de tareas (la suma de todos los procesos no pasa de 100).
    pub cpu_pct: Option<f32>,
    /// Memoria del proceso en bytes. Si es el working set o la memoria privada se
    /// decide en la tarea 2.7.
    pub memory_bytes: u64,
}
