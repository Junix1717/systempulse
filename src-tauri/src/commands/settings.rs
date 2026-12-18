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

/// Valida y guarda los ajustes y aplica el intervalo en caliente: el sampler
/// lo usa desde el siguiente ciclo, sin reiniciarse. Devuelve los ajustes
/// guardados.
///
/// # Errors
///
/// Si el intervalo está fuera de 500 ms – 5 s o no se pudo escribir el archivo.
/// En ese caso no cambia nada.
#[tauri::command]
pub fn update_settings(
    state: State<'_, SettingsState>,
    telemetry: State<'_, Telemetry>,
    settings: Settings,
) -> Result<Settings, String> {
    state.update(settings, |new| {
        telemetry.set_interval(new.sample_interval());
    })?;
    Ok(settings)
}
