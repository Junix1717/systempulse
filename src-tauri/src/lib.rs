//! Capa de adaptación de SystemPulse sobre Tauri.
//!
//! Aquí solo van el arranque, los comandos IPC, el puente hacia el frontend,
//! el estado compartido y las capabilities. La lógica de negocio vive en
//! `systempulse-core` (ADR 0001).

mod commands;
mod logging;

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

    let app = tauri::Builder::default()
        // Estado compartido que Tauri inyecta en los comandos que lo piden (`State<T>`).
        .manage(commands::system::HeartbeatState::default())
        // Registra los comandos que el frontend puede llamar con `invoke`.
        .invoke_handler(tauri::generate_handler![
            commands::system::ping,
            commands::system::start_heartbeat,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the SystemPulse application");

    // `App::run` no devuelve el control: al cerrar la app termina el proceso, así
    // que las variables locales de `run()` nunca se soltarían y el guard no
    // llegaría a vaciar los últimos logs. Por eso se mueve el guard al closure y
    // se suelta explícitamente en `RunEvent::Exit`, el último evento antes de salir.
    let mut log_guard = log_guard;
    app.run(move |_app, event| {
        if let tauri::RunEvent::Exit = event {
            tracing::info!("SystemPulse exiting");
            // `take` deja `None` en su lugar y devuelve el guard, que se suelta aquí.
            drop(log_guard.take());
        }
    });
}
