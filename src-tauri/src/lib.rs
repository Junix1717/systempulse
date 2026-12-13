//! Capa de adaptación de SystemPulse sobre Tauri.
//!
//! Aquí solo van el arranque, los comandos IPC, el puente hacia el frontend,
//! el estado compartido y las capabilities. La lógica de negocio vive en
//! `systempulse-core` (ADR 0001).

mod commands;

/// Construye y ejecuta la aplicación de escritorio.
///
/// # Panics
///
/// Termina el proceso si Tauri no puede crear la aplicación (por ejemplo, si
/// falta el runtime de WebView2). Sin ventana no hay nada útil que hacer.
pub fn run() {
    tauri::Builder::default()
        // Estado compartido que Tauri inyecta en los comandos que lo piden (`State<T>`).
        .manage(commands::system::HeartbeatState::default())
        // Registra los comandos que el frontend puede llamar con `invoke`.
        .invoke_handler(tauri::generate_handler![
            commands::system::ping,
            commands::system::start_heartbeat,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the SystemPulse application");
}
