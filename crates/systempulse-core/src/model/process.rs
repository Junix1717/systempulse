use serde::Serialize;
use ts_rs::TS;

/// Consumo de un proceso en un ciclo (RF-06).
///
/// El detalle (ruta, usuario, inicio, padre) no va aquí: se pide bajo demanda con
/// `get_process_detail` ([`ProcessDetail`]) para no enviarlo cada segundo por
/// cada proceso.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProcessMetrics {
    pub pid: u32,
    /// Nombre del ejecutable, por ejemplo `chrome.exe`.
    pub name: String,
    /// Uso de CPU **normalizado entre los procesadores lógicos**, de 0 a 100, como el
    /// Administrador de tareas (la suma de todos los procesos no pasa de 100).
    /// `None` en la primera muestra del proceso.
    pub cpu_pct: Option<f32>,
    /// **Conjunto de trabajo privado** en bytes: la memoria física que solo usa
    /// este proceso. Es la columna «Memoria» del Administrador de tareas (no el
    /// *working set* completo, que cuenta también las DLL compartidas).
    pub memory_bytes: u64,
}

/// Detalle de un proceso, pedido bajo demanda (RF-06).
///
/// Sin elevación, Windows niega la ruta y el usuario de los procesos protegidos
/// o de otros usuarios: esos campos llegan como `null` y `partial` es `true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProcessDetail {
    pub pid: u32,
    pub name: String,
    /// Proceso que lo creó, si sigue vivo (si terminó, su PID puede ser ya de
    /// otro proceso y no se muestra).
    pub parent_pid: Option<u32>,
    /// Ruta completa del ejecutable.
    pub exe_path: Option<String>,
    /// Cuenta con la que se ejecuta (`SYSTEM`, el usuario…), sin dominio.
    pub user: Option<String>,
    /// Hora de inicio, en ms Unix UTC.
    pub start_time_ms: Option<u64>,
    /// `true` si falta la ruta o el usuario porque Windows no los da (acceso
    /// denegado sin elevación, o procesos sin ejecutable como `System`).
    pub partial: bool,
}
