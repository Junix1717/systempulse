//! Comandos del historial (tareas 4.5 a 4.7).

use std::time::SystemTime;

use systempulse_core::collect::unix_millis;
use systempulse_core::model::{History, HistoryRange};
use systempulse_core::store::{HistoryQuery, StoreStatus, disk_usage, history};
use tauri::State;

use crate::settings::SettingsState;
use crate::telemetry::{Running, Telemetry};

/// Si el historial se está guardando y, si no, por qué.
///
/// # Errors
///
/// Si el motor de muestreo no está en marcha.
#[tauri::command]
pub fn get_history_status(telemetry: State<'_, Telemetry>) -> Result<StoreStatus, String> {
    telemetry.with_running(Running::store_status)
}

/// Bytes que ocupa el historial en disco: la base y su WAL.
///
/// # Errors
///
/// Si no hay carpeta de datos o Windows no deja leer el tamaño.
#[tauri::command]
pub fn get_history_size() -> Result<u64, String> {
    let path = systempulse_core::paths::database_file()
        .ok_or_else(|| "no se encontró la carpeta de datos".to_owned())?;
    disk_usage(&path).map_err(|err| err.to_string())
}

/// El historial de `range`, con el total de disco y red o con los de la unidad y la
/// interfaz pedidas (sus `id` vienen en `disks` y `networks` de cada respuesta).
///
/// Lee del disco, así que va a un hilo de los que pueden bloquearse
/// (`spawn_blocking`): ni la ventana ni los demás comandos esperan.
///
/// # Errors
///
/// Si la base no se puede leer o la creó una versión más nueva de la app.
#[tauri::command]
pub async fn get_history(
    settings: State<'_, SettingsState>,
    range: HistoryRange,
    disk: Option<i64>,
    network: Option<i64>,
) -> Result<History, String> {
    let window = settings.get().store_options().window;
    let read = move || {
        let path = systempulse_core::paths::database_file()
            .ok_or_else(|| "no se encontró la carpeta de datos".to_owned())?;
        let query = HistoryQuery {
            range,
            disk,
            network,
        };
        history(&path, &query, window, unix_millis(SystemTime::now()))
            .inspect_err(|err| tracing::warn!(%err, "no se pudo leer el historial"))
            .map_err(|err| err.to_string())
    };
    tauri::async_runtime::spawn_blocking(read)
        .await
        .map_err(|err| err.to_string())?
}
