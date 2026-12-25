//! Núcleo de SystemPulse.
//!
//! Contiene los modelos de dominio, los recolectores de métricas, el motor de
//! muestreo, los ajustes, el almacenamiento en SQLite y, más adelante, el análisis.
//! No depende de Tauri (ADR 0001): la app de escritorio lo usa como una librería más.
//!
//! Los módulos se añaden cuando cada uno tiene contenido real.

pub mod collect;
pub mod config;
pub mod engine;
pub mod error;
pub mod model;
pub mod paths;
pub mod store;

/// Versión del núcleo, tomada de `Cargo.toml` en tiempo de compilación.
///
/// ```
/// // Formato semver: MAYOR.MENOR.PARCHE
/// let partes: Vec<&str> = systempulse_core::VERSION.split('.').collect();
/// assert_eq!(partes.len(), 3);
/// assert!(partes.iter().all(|p| p.parse::<u32>().is_ok()));
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
