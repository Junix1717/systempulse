//! Comandos IPC que el frontend invoca con `invoke(...)`.
//!
//! Cada submódulo agrupa comandos de un área. Aquí solo se traduce entre IPC y
//! `systempulse-core`; la lógica de negocio vive en el núcleo (ADR 0001).

pub mod history;
pub mod settings;
pub mod telemetry;
pub mod window;
