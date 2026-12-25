//! Rutas de los datos locales de SystemPulse.
//!
//! Todo vive bajo `%LOCALAPPDATA%\SystemPulse` (PHASE0 §9): la base de datos
//! (Fase 4), los logs y los ajustes del usuario. Nada sale del equipo.
//!
//! No se usa la ruta que propone Tauri (`app_local_data_dir`), que se basa en el
//! identificador del bundle (`io.github.junix1717.systempulse`): el núcleo no
//! depende de Tauri (ADR 0001) y una carpeta con el nombre de la app es más fácil
//! de encontrar para el usuario.

use std::ffi::OsString;
use std::path::PathBuf;

/// Nombre de la carpeta de la app dentro de `%LOCALAPPDATA%`.
const APP_DIR_NAME: &str = "SystemPulse";

/// Variable de entorno que sustituye la carpeta de datos completa. Es para las
/// pruebas con la app real: así nunca tocan el historial ni los ajustes del
/// usuario (tarea 4.2).
const DATA_DIR_ENV: &str = "SYSTEMPULSE_DATA_DIR";

/// Carpeta de datos de la app: `%LOCALAPPDATA%\SystemPulse`, o la que indique la
/// variable `SYSTEMPULSE_DATA_DIR` (solo para pruebas).
///
/// Devuelve `None` si la variable `LOCALAPPDATA` no existe o está vacía (no
/// debería ocurrir en Windows, pero el llamador decide qué hacer en ese caso en
/// lugar de que la app haga `panic`). No crea la carpeta.
#[must_use]
pub fn data_dir() -> Option<PathBuf> {
    data_dir_from(
        std::env::var_os(DATA_DIR_ENV),
        std::env::var_os("LOCALAPPDATA"),
    )
}

/// Carpeta de logs: `%LOCALAPPDATA%\SystemPulse\logs`. No la crea.
#[must_use]
pub fn logs_dir() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("logs"))
}

/// Ajustes del usuario: `%LOCALAPPDATA%\SystemPulse\settings.json` (tarea 3.12).
#[must_use]
pub fn settings_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("settings.json"))
}

/// Base de datos del historial: `%LOCALAPPDATA%\SystemPulse\systempulse.db` (Fase 4).
#[must_use]
pub fn database_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("systempulse.db"))
}

/// Lógica de [`data_dir`] separada de la lectura del entorno, para poder
/// probarla sin modificar variables de entorno del proceso (en Rust 2024
/// `std::env::set_var` es `unsafe`, porque no es seguro con varios hilos).
fn data_dir_from(test_dir: Option<OsString>, local_app_data: Option<OsString>) -> Option<PathBuf> {
    if let Some(dir) = test_dir.filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    // `filter` descarta el valor vacío: `PathBuf::from("")` daría una ruta
    // relativa a la carpeta actual, que no es lo que queremos.
    local_app_data
        .filter(|value| !value.is_empty())
        .map(|value| PathBuf::from(value).join(APP_DIR_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_is_inside_local_app_data() {
        let dir = data_dir_from(None, Some(OsString::from(r"C:\Users\test\AppData\Local")));
        assert_eq!(
            dir,
            Some(PathBuf::from(r"C:\Users\test\AppData\Local\SystemPulse"))
        );
    }

    #[test]
    fn data_dir_is_none_without_local_app_data() {
        assert_eq!(data_dir_from(None, None), None);
        assert_eq!(data_dir_from(None, Some(OsString::new())), None);
    }

    #[test]
    fn the_test_folder_replaces_the_whole_path() {
        let local = || Some(OsString::from(r"C:\Users\test\AppData\Local"));
        let dir = data_dir_from(Some(OsString::from(r"D:\prueba")), local());
        assert_eq!(dir, Some(PathBuf::from(r"D:\prueba")));
        // Vacía es como si no existiera.
        assert_eq!(
            data_dir_from(Some(OsString::new()), local()),
            data_dir_from(None, local())
        );
    }

    #[test]
    fn logs_dir_is_inside_data_dir() {
        // En Windows (local y CI) `LOCALAPPDATA` siempre existe.
        if let (Some(data), Some(logs)) = (data_dir(), logs_dir()) {
            assert_eq!(logs, data.join("logs"));
        }
    }
}
