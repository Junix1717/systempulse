//! Ajustes del usuario en el estado de la app (tarea 3.12).
//!
//! Solo une el módulo `config` del núcleo con Tauri: leer, validar y guardar
//! `settings.json` vive en `systempulse_core::config` (ADR 0001).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use systempulse_core::config::{self, Settings};

/// Estado que Tauri inyecta en los comandos (`State<SettingsState>`).
pub struct SettingsState {
    /// `None` si no hay `%LOCALAPPDATA%`: los ajustes valen solo en memoria.
    path: Option<PathBuf>,
    /// El `Mutex` también ordena las actualizaciones: una termina de guardarse
    /// y aplicarse antes de que empiece la siguiente.
    current: Mutex<Settings>,
}

impl SettingsState {
    /// Lee `settings.json`. Nunca falla: ante un problema usa los valores por
    /// defecto (el núcleo lo registra).
    pub fn load() -> Self {
        let path = systempulse_core::paths::settings_file();
        let current = match &path {
            Some(path) => config::load(path),
            None => {
                tracing::warn!("sin LOCALAPPDATA: los ajustes no se guardarán");
                Settings::default()
            }
        };
        tracing::info!(?current, "ajustes cargados");
        Self {
            path,
            current: Mutex::new(current),
        }
    }

    pub fn get(&self) -> Settings {
        *self.lock()
    }

    /// Valida y guarda `new`; si todo va bien, ejecuta `apply` y lo deja como
    /// actual. Si algo falla no cambia nada.
    ///
    /// # Errors
    ///
    /// El texto del error de validación o de escritura.
    pub fn update(&self, new: Settings, apply: impl FnOnce(&Settings)) -> Result<(), String> {
        let mut current = self.lock();
        match &self.path {
            Some(path) => config::save(path, &new),
            None => new.validate(),
        }
        .map_err(|err| {
            tracing::warn!(%err, "no se pudieron guardar los ajustes");
            err.to_string()
        })?;
        apply(&new);
        tracing::info!(?new, "ajustes guardados");
        *current = new;
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Settings> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
