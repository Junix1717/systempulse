//! Comandos de los ajustes del usuario (tarea 3.12).

use systempulse_core::config::Settings;
use tauri::State;

use crate::settings::SettingsState;
use crate::telemetry::Telemetry;

/// Los ajustes actuales (de `settings.json` o, si no hay, por defecto).
#[tauri::command]
pub fn get_settings(settings: State<'_, SettingsState>) -> Settings {
    settings.get()
}

/// Valida y guarda los ajustes y aplica en caliente el intervalo y los del
/// historial, desde la siguiente muestra. Reducir la retención borra datos: la vista
/// pide antes confirmación. Devuelve los ajustes
/// guardados.
///
/// # Errors
///
/// Si algún valor no está permitido o no se pudo escribir el archivo.
/// En ese caso no cambia nada.
#[tauri::command]
pub fn update_settings(
    state: State<'_, SettingsState>,
    telemetry: State<'_, Telemetry>,
    settings: Settings,
) -> Result<Settings, String> {
    state.update(settings, |new| telemetry.apply(new))?;
    Ok(settings)
}
