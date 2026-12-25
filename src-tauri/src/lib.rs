//! Capa de adaptación de SystemPulse sobre Tauri.
//!
//! Aquí solo van el arranque, los comandos IPC, el puente hacia el frontend,
//! el estado compartido y las capabilities. La lógica de negocio vive en
//! `systempulse-core` (ADR 0001).

mod commands;
mod logging;
mod settings;
mod telemetry;

use tauri::webview::PageLoadEvent;
use tauri::{Manager, WindowEvent};

use crate::settings::SettingsState;
use crate::telemetry::Telemetry;

/// Construye y ejecuta la aplicación de escritorio.
///
/// # Panics
///
/// Termina el proceso si Tauri no puede crear la aplicación (por ejemplo, si
/// falta el runtime de WebView2). Sin ventana no hay nada útil que hacer. El
/// error queda registrado en el log gracias al hook de `panic`.
pub fn run() {
    // Primero los logs, para registrar todo lo que pase después.
    let log_guard = logging::init();
    tracing::info!(version = systempulse_core::VERSION, "SystemPulse starting");

    // Los ajustes se leen antes de arrancar el sampler, y el historial, que los usan.
    let settings = SettingsState::load();
    let telemetry = Telemetry::start(&settings.get());

    let app = tauri::Builder::default()
        // Estado compartido que Tauri inyecta en los comandos que lo piden
        // (`State<T>`). El sampler arranca aquí, antes de abrir la ventana: la
        // primera muestra llega un intervalo después.
        .manage(telemetry)
        .manage(settings)
        // Al empezar a cargar una página (recarga o navegación), los canales de
        // la anterior ya no tienen receptor, aunque `Channel::send` siga dando
        // `Ok`: se cierran sus streams. La página nueva se suscribe de nuevo.
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Started {
                webview.state::<Telemetry>().close_all_streams();
            }
        })
        // Con la ventana minimizada nadie ve los datos: se pausa el envío
        // (tarea 3.8). WebView2 no avisa a la página (`visibilitychange` no
        // llega), así que lo decide el backend. Minimizar y restaurar llegan
        // como `Resized`; el hub ignora los avisos repetidos.
        .on_window_event(|window, event| {
            if let WindowEvent::Resized(size) = event {
                let minimized = window.is_minimized().unwrap_or(false);
                tracing::trace!(?size, minimized, "ventana redimensionada");
                window.state::<Telemetry>().set_paused(minimized);
            }
        })
        // Registra los comandos que el frontend puede llamar con `invoke`.
        .invoke_handler(tauri::generate_handler![
            commands::telemetry::get_static_info,
            commands::telemetry::get_recent,
            commands::telemetry::subscribe,
            commands::telemetry::unsubscribe,
            commands::telemetry::get_process_detail,
            commands::history::get_history,
            commands::history::get_history_status,
            commands::history::get_history_size,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::window::set_window_theme,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the SystemPulse application");

    // `App::run` no devuelve el control: al cerrar la app termina el proceso, así
    // que las variables locales de `run()` nunca se soltarían y el guard no
    // llegaría a vaciar los últimos logs. Por eso se mueve el guard al closure y
    // se suelta explícitamente en `RunEvent::Exit`, el último evento antes de salir.
    let mut log_guard = log_guard;
    app.run(move |app, event| {
        if let tauri::RunEvent::Exit = event {
            // Primero la telemetría (streams, sampler, hilo de reparto), para que
            // su apagado quede en el log antes de vaciarlo.
            app.state::<Telemetry>().shutdown();
            tracing::info!("SystemPulse exiting");
            // `take` deja `None` en su lugar y devuelve el guard, que se suelta aquí.
            drop(log_guard.take());
        }
    });
}
