//! Configuración de los logs (tarea 1.8).
//!
//! - **Archivo:** `%LOCALAPPDATA%\SystemPulse\logs\systempulse.AAAA-MM-DD.log`, uno por
//!   día, conservando los últimos [`MAX_LOG_FILES`]. Se escribe desde un hilo aparte
//!   (`tracing_appender::non_blocking`), así que emitir un log nunca bloquea al
//!   sampler ni a los comandos.
//! - **Consola:** solo en builds de depuración; en release no hay consola.
//! - **Nivel:** `info` para el código de SystemPulse (`debug` en depuración) y `warn`
//!   para las dependencias. Se puede cambiar con la variable de entorno
//!   `SYSTEMPULSE_LOG`, con la sintaxis `destino=nivel,...`
//!   (por ejemplo `SYSTEMPULSE_LOG=systempulse=trace,tauri=info`).
//!
//! Configurar el *subscriber* (quién recibe y escribe los eventos) es cosa del
//! ejecutable: las librerías, como `systempulse-core`, solo emiten eventos.

use std::path::Path;
use std::str::FromStr;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{InitError, RollingFileAppender, Rotation};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Prefijo y extensión de los archivos de log: `systempulse.2026-12-14.log`.
const LOG_FILE_PREFIX: &str = "systempulse";
const LOG_FILE_SUFFIX: &str = "log";
/// Días de logs que se conservan; los más antiguos se borran al rotar.
const MAX_LOG_FILES: usize = 14;
/// Variable de entorno para cambiar el filtro de niveles.
const FILTER_ENV: &str = "SYSTEMPULSE_LOG";

/// Instala el sistema de logs global y devuelve el guard del hilo escritor.
///
/// **El guard debe vivir hasta que la app termine:** al soltarlo (`drop`), el hilo
/// escritor vacía los eventos pendientes. Si se soltara antes, se perderían.
///
/// Nunca hace `panic`: si no se puede crear la carpeta o el archivo de logs, la app
/// sigue funcionando sin archivo y lo avisa con un `warn!` (en consola, en debug).
pub fn init() -> Option<WorkerGuard> {
    let (filter, filter_problem) = filter_from(std::env::var(FILTER_ENV).ok().as_deref());

    let file = systempulse_core::paths::logs_dir()
        .ok_or_else(|| "la variable de entorno LOCALAPPDATA no está definida".to_owned())
        .and_then(|dir| file_appender(&dir).map_err(|err| format!("{}: {err}", dir.display())));

    let (file_layer, guard, file_problem) = match file {
        Ok(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            // Sin colores ANSI: en un archivo serían caracteres basura.
            let layer = fmt::layer().with_ansi(false).with_writer(writer);
            (Some(layer), Some(guard), None)
        }
        Err(problem) => (None, None, Some(problem)),
    };

    // `bool::then` devuelve `Some(capa)` solo en debug. Una capa `Option<L>` es
    // también una capa: `None` simplemente no hace nada.
    let console_layer = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));

    // `try_init` instala además el puente `log` → `tracing` (feature `tracing-log`),
    // para que los mensajes de Tauri, que usa el crate `log`, lleguen al mismo sitio.
    // Solo falla si ya había un subscriber global; en ese caso se conserva el anterior.
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(console_layer)
        .try_init();

    install_panic_hook();

    if let Some(problem) = filter_problem {
        tracing::warn!("{FILTER_ENV} no es válido ({problem}); se usa el filtro por defecto");
    }
    if let Some(problem) = file_problem {
        tracing::warn!("no se pudo abrir el archivo de logs, se sigue sin él: {problem}");
    }
    guard
}

/// Crea el appender con rotación diaria en `dir` (crea la carpeta si no existe).
fn file_appender(dir: &Path) -> Result<RollingFileAppender, InitError> {
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix(LOG_FILE_SUFFIX)
        .max_log_files(MAX_LOG_FILES)
        .build(dir)
}

/// Filtro por defecto o el de la variable de entorno, si es válido.
///
/// Devuelve también la descripción del error si el valor no era válido, para
/// avisar con un `warn!` una vez que el sistema de logs ya esté instalado.
fn filter_from(value: Option<&str>) -> (Targets, Option<String>) {
    match value.map(Targets::from_str) {
        Some(Ok(targets)) => (targets, None),
        Some(Err(err)) => (default_filter(), Some(err.to_string())),
        None => (default_filter(), None),
    }
}

/// `info` (o `debug` en depuración) para SystemPulse y `warn` para el resto.
fn default_filter() -> Targets {
    let own_level = if cfg!(debug_assertions) {
        LevelFilter::DEBUG
    } else {
        LevelFilter::INFO
    };
    // Los destinos se comparan por prefijo: "systempulse" cubre `systempulse`,
    // `systempulse_lib` y `systempulse_core`.
    Targets::new()
        .with_default(LevelFilter::WARN)
        .with_target("systempulse", own_level)
}

/// Registra los `panic` en el log antes de ejecutar el manejador por defecto.
///
/// En release no hay consola: sin esto, un `panic` no dejaría rastro. Es lo mejor
/// que se puede hacer: si el proceso termina enseguida, el hilo escritor podría no
/// llegar a vaciar ese último mensaje.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(target: "systempulse::panic", "{info}");
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use tracing::Level;

    use super::*;

    #[test]
    fn writes_events_to_a_daily_log_file() {
        // Carpeta única en el directorio temporal; `logs` aún no existe, así que
        // la prueba también comprueba que el appender la crea.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("reloj posterior a 1970")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("systempulse-log-test-{nanos}"));
        let dir = root.join("logs");

        let appender = file_appender(&dir).expect("crear el appender");
        let (writer, guard) = tracing_appender::non_blocking(appender);
        let subscriber =
            tracing_subscriber::registry().with(fmt::layer().with_ansi(false).with_writer(writer));
        // `with_default` instala el subscriber solo en este hilo y durante el
        // closure: no interfiere con otras pruebas que corran en paralelo.
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(answer = 42, "mensaje de prueba");
        });
        drop(guard); // vacía el hilo escritor

        let files: Vec<_> = fs::read_dir(&dir)
            .expect("la carpeta de logs debe existir")
            .map(|entry| entry.expect("entrada de directorio").path())
            .collect();
        assert_eq!(files.len(), 1, "se esperaba un archivo: {files:?}");
        let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("systempulse.") && name.ends_with(".log"),
            "nombre inesperado: {name}"
        );
        let content = fs::read_to_string(&files[0]).expect("leer el log");
        assert!(
            content.contains("mensaje de prueba"),
            "contenido: {content}"
        );
        assert!(content.contains("answer=42"), "contenido: {content}");
        assert!(!content.contains('\u{1b}'), "no debe haber códigos ANSI");

        fs::remove_dir_all(&root).expect("borrar la carpeta temporal");
    }

    #[test]
    fn default_filter_keeps_own_events_and_drops_noisy_dependencies() {
        let (filter, problem) = filter_from(None);
        assert!(problem.is_none());
        assert!(filter.would_enable("systempulse_lib::commands", &Level::INFO));
        assert!(filter.would_enable("systempulse_core", &Level::INFO));
        assert!(!filter.would_enable("tauri::manager", &Level::INFO));
        assert!(filter.would_enable("tauri::manager", &Level::WARN));
    }

    #[test]
    fn env_filter_overrides_the_default() {
        let (filter, problem) = filter_from(Some("tauri=info"));
        assert!(problem.is_none());
        assert!(filter.would_enable("tauri::manager", &Level::INFO));
    }

    #[test]
    fn invalid_env_filter_falls_back_to_default() {
        let (filter, problem) = filter_from(Some("systempulse=nivel-inventado"));
        assert!(problem.is_some());
        assert!(filter.would_enable("systempulse_lib", &Level::INFO));
    }
}
