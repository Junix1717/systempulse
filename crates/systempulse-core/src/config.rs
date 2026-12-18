//! Configuración persistente del usuario (tarea 3.12).
//!
//! Vive en `%LOCALAPPDATA%\SystemPulse\settings.json` ([`crate::paths::settings_file`]).
//!
//! - **Leer nunca falla:** si el archivo no existe se usan los valores por
//!   defecto; si está corrupto se registra con `warn!` y también se usan los
//!   valores por defecto, sin pánico. El archivo corrupto no se toca: el
//!   siguiente guardado lo sustituye.
//! - **Validación al leer:** un intervalo fuera de 500 ms – 5 s (ADR 0006) se
//!   ajusta al rango y se avisa. Los campos que faltan toman su valor por
//!   defecto y los desconocidos se ignoran, para que un archivo de otra versión
//!   siga sirviendo.
//! - **Escritura atómica:** se escribe un archivo temporal en la misma carpeta,
//!   se fuerza al disco (`sync_all`) y se renombra encima del bueno. Un corte de
//!   luz deja el archivo anterior o el nuevo, nunca uno a medias.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tracing::warn;
use ts_rs::TS;

use crate::engine::{DEFAULT_INTERVAL, MAX_INTERVAL, MIN_INTERVAL};
use crate::error::ConfigError;

/// Tema de la interfaz.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Theme {
    /// El de Windows (`prefers-color-scheme`).
    #[default]
    System,
    Light,
    Dark,
}

/// Unidades de memoria y disco.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ByteUnits {
    /// 1 GB = 1024³ bytes, rotulado «GB», como el Administrador de tareas (D13).
    #[default]
    Binary,
    /// 1 GB = 1000³ bytes.
    Decimal,
}

/// Unidades de la red.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NetworkUnits {
    /// Bits por segundo (Kbps, Mbps), como el Administrador de tareas (D13).
    #[default]
    Bits,
    Bytes,
}

/// Ajustes del usuario. En el JSON y en el IPC, en `camelCase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Settings {
    /// Intervalo de muestreo en milisegundos (500 – 5000).
    pub sample_interval_ms: u64,
    pub theme: Theme,
    pub byte_units: ByteUnits,
    pub network_units: NetworkUnits,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sample_interval_ms: millis(DEFAULT_INTERVAL),
            theme: Theme::default(),
            byte_units: ByteUnits::default(),
            network_units: NetworkUnits::default(),
        }
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl Settings {
    /// El intervalo de muestreo.
    #[must_use]
    pub fn sample_interval(&self) -> Duration {
        Duration::from_millis(self.sample_interval_ms)
    }

    /// Comprueba que los valores estén en su rango (para los que llegan de la UI).
    ///
    /// # Errors
    ///
    /// [`ConfigError::InvalidInterval`] si el intervalo está fuera de 500 ms – 5 s.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let range = millis(MIN_INTERVAL)..=millis(MAX_INTERVAL);
        if range.contains(&self.sample_interval_ms) {
            Ok(())
        } else {
            Err(ConfigError::InvalidInterval {
                ms: self.sample_interval_ms,
                min: *range.start(),
                max: *range.end(),
            })
        }
    }

    /// Ajusta los valores fuera de rango (para los que se leen del archivo).
    #[must_use]
    fn clamped(mut self) -> Self {
        let clamped = self
            .sample_interval_ms
            .clamp(millis(MIN_INTERVAL), millis(MAX_INTERVAL));
        if clamped != self.sample_interval_ms {
            warn!(
                read = self.sample_interval_ms,
                used = clamped,
                "intervalo fuera de rango en settings.json: se ajusta"
            );
            self.sample_interval_ms = clamped;
        }
        self
    }
}

/// Lee los ajustes de `path`. Nunca falla: ante cualquier problema usa los
/// valores por defecto y lo registra.
#[must_use]
pub fn load(path: &Path) -> Settings {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Settings::default(),
        Err(err) => {
            warn!(path = %path.display(), %err, "no se pudo leer settings.json: se usan los valores por defecto");
            return Settings::default();
        }
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(settings) => settings.clamped(),
        Err(err) => {
            warn!(path = %path.display(), %err, "settings.json no es válido: se usan los valores por defecto");
            Settings::default()
        }
    }
}

/// Guarda `settings` en `path` de forma atómica. Crea la carpeta si no existe.
///
/// # Errors
///
/// [`ConfigError::InvalidInterval`] si los valores no son válidos (no se
/// escribe nada) o [`ConfigError::Write`] si falla el disco.
pub fn save(path: &Path, settings: &Settings) -> Result<(), ConfigError> {
    settings.validate()?;
    let write_error = |source: io::Error| ConfigError::Write {
        path: path.display().to_string(),
        source,
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(write_error)?;
    }
    let tmp = path.with_extension("json.tmp");
    let result = (|| {
        let mut json = serde_json::to_vec_pretty(settings).map_err(io::Error::other)?;
        json.push(b'\n');
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&json)?;
        file.sync_all()?;
        drop(file);
        // En Windows, `rename` sustituye el destino si existe (MoveFileEx con
        // MOVEFILE_REPLACE_EXISTING).
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(write_error)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// Carpeta temporal propia de cada prueba; se borra al soltarla.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "systempulse-config-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("settings.json")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let dir = TempDir::new();
        assert_eq!(load(&dir.file()), Settings::default());
        assert_eq!(Settings::default().sample_interval(), DEFAULT_INTERVAL);
    }

    #[test]
    fn saved_settings_are_read_back() {
        let dir = TempDir::new();
        let settings = Settings {
            sample_interval_ms: 2000,
            theme: Theme::Dark,
            byte_units: ByteUnits::Decimal,
            network_units: NetworkUnits::Bytes,
        };
        save(&dir.file(), &settings).unwrap();
        assert_eq!(load(&dir.file()), settings);
        assert!(
            !dir.file().with_extension("json.tmp").exists(),
            "queda el temporal"
        );
    }

    #[test]
    fn saving_replaces_the_previous_file() {
        let dir = TempDir::new();
        save(&dir.file(), &Settings::default()).unwrap();
        let dark = Settings {
            theme: Theme::Dark,
            ..Settings::default()
        };
        save(&dir.file(), &dark).unwrap();
        assert_eq!(load(&dir.file()), dark);
    }

    #[test]
    fn saving_creates_the_folder() {
        let dir = TempDir::new();
        let path = dir.0.join("nueva").join("settings.json");
        save(&path, &Settings::default()).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn a_corrupt_file_gives_the_defaults_and_is_left_alone() {
        let dir = TempDir::new();
        for text in ["{ esto no es JSON", "[1, 2]", r#"{"theme": "morado"}"#, ""] {
            fs::write(dir.file(), text).unwrap();
            assert_eq!(load(&dir.file()), Settings::default(), "con {text:?}");
            assert_eq!(fs::read_to_string(dir.file()).unwrap(), text);
        }
    }

    #[test]
    fn an_interval_out_of_range_is_clamped_when_read() {
        let dir = TempDir::new();
        fs::write(dir.file(), r#"{"sampleIntervalMs": 100}"#).unwrap();
        assert_eq!(load(&dir.file()).sample_interval(), MIN_INTERVAL);
        fs::write(dir.file(), r#"{"sampleIntervalMs": 60000}"#).unwrap();
        assert_eq!(load(&dir.file()).sample_interval(), MAX_INTERVAL);
    }

    #[test]
    fn missing_fields_take_their_defaults_and_unknown_ones_are_ignored() {
        let dir = TempDir::new();
        fs::write(
            dir.file(),
            r#"{"theme": "light", "algoDeOtraVersion": true}"#,
        )
        .unwrap();
        let settings = load(&dir.file());
        assert_eq!(settings.theme, Theme::Light);
        assert_eq!(settings.sample_interval(), DEFAULT_INTERVAL);
    }

    #[test]
    fn invalid_settings_are_not_saved() {
        let dir = TempDir::new();
        let settings = Settings {
            sample_interval_ms: 400,
            ..Settings::default()
        };
        let err = save(&dir.file(), &settings).unwrap_err();
        assert!(matches!(
            err,
            ConfigError::InvalidInterval {
                ms: 400,
                min: 500,
                max: 5000
            }
        ));
        assert!(!dir.file().exists());
    }

    #[test]
    fn the_json_is_camel_case() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert_eq!(
            json,
            r#"{"sampleIntervalMs":1000,"theme":"system","byteUnits":"binary","networkUnits":"bits"}"#
        );
    }
}
