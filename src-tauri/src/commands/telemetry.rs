//! Comandos de telemetría (tarea 3.11): datos fijos, historial reciente,
//! suscripción a snapshots y detalle de un proceso.
//!
//! Los snapshots llegan por **push**: `subscribe` recibe un `Channel` y el
//! backend envía uno por ciclo. La UI no hace polling con `invoke`.

use systempulse_core::engine::{StreamId, Topic};
use systempulse_core::model::{ProcessDetail, Snapshot, StaticInfo};
use tauri::State;
use tauri::ipc::Channel;

use crate::telemetry::{ChannelSink, Telemetry};

/// Datos del equipo que no cambian mientras la app está abierta.
///
/// # Errors
///
/// Si no se pudieron leer al arrancar.
#[tauri::command]
pub fn get_static_info(telemetry: State<'_, Telemetry>) -> Result<StaticInfo, String> {
    telemetry.static_info()
}

/// Los snapshots del ring buffer (hasta 5 min a 1 s), del más viejo al más
/// nuevo y sin procesos: sirven para que los gráficos no arranquen vacíos.
///
/// # Errors
///
/// Si el motor de muestreo no está en marcha.
#[tauri::command]
pub fn get_recent(telemetry: State<'_, Telemetry>) -> Result<Vec<Snapshot>, String> {
    telemetry.with_running(|running| {
        running
            .sampler
            .recent()
            .iter()
            .map(|snapshot| Snapshot::clone(snapshot))
            .collect()
    })
}

/// Abre un stream: `on_snapshot` recibe un snapshot por ciclo a partir del
/// siguiente. Con `topics` = `["processes"]` incluye la lista de procesos (y
/// solo entonces se recolecta). Devuelve el id para `unsubscribe`.
///
/// # Errors
///
/// Si el motor de muestreo no está en marcha.
#[tauri::command]
pub fn subscribe(
    telemetry: State<'_, Telemetry>,
    topics: Vec<Topic>,
    on_snapshot: Channel<Snapshot>,
) -> Result<u64, String> {
    let processes = topics.contains(&Topic::Processes);
    telemetry.with_running(|running| {
        running
            .hub
            .open(&running.sampler, processes, ChannelSink(on_snapshot))
            .get()
    })
}

/// Cierra un stream. Devuelve `false` si ya estaba cerrado (por ejemplo, tras
/// recargar la página).
///
/// # Errors
///
/// Si el motor de muestreo no está en marcha.
#[tauri::command]
pub fn unsubscribe(telemetry: State<'_, Telemetry>, id: u64) -> Result<bool, String> {
    telemetry.with_running(|running| running.hub.close(StreamId::from_raw(id)))
}

/// Ruta, usuario y padre de un proceso, leídos al pedirlos. `None` si el
/// proceso ya no existe; campos `null` (con `partial`) si faltan permisos.
///
/// # Errors
///
/// Si la lista de procesos del sistema no se pudo leer.
#[tauri::command]
pub fn get_process_detail(pid: u32) -> Result<Option<ProcessDetail>, String> {
    systempulse_core::collect::process_detail(pid).map_err(|err| err.to_string())
}
