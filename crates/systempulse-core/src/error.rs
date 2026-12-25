//! Errores tipados del núcleo.
//!
//! Cada área tiene su propio `enum` con variantes concretas (nada de
//! `Box<dyn Error>` en la API pública): quien recibe el error puede decidir qué
//! hacer según la variante. `thiserror` genera las implementaciones de
//! [`std::error::Error`] y [`std::fmt::Display`] a partir de `#[error("...")]`.

use thiserror::Error;

/// Error de un [`Collector`](crate::collect::Collector) que **no pudo producir
/// ninguna salida** en esta muestra.
///
/// Un fallo **parcial** no es un error: si una parte de las métricas se puede
/// leer y otra no (por ejemplo, el uso de CPU sí pero la frecuencia de PDH no),
/// el recolector devuelve `Ok` con el campo afectado a `None` y registra un
/// `warn!`. Así un contador roto no hace perder el resto de las métricas.
///
/// Se añadirán variantes cuando un recolector real las necesite.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum CollectError {
    /// Una API del sistema (PDH, Win32…) devolvió un código de error.
    ///
    /// El código se muestra en hexadecimal porque así lo documenta Microsoft
    /// (por ejemplo, `PDH_CSTATUS_NO_OBJECT` es `0xc0000bb8`).
    #[error("{api} falló con el código {code:#x}")]
    Os {
        /// Nombre de la función que falló, por ejemplo `PdhCollectQueryData`.
        api: &'static str,
        /// Código de estado devuelto por la API.
        code: u32,
    },

    /// El recurso no existe o no se puede leer en este equipo.
    #[error("{what} no está disponible: {reason}")]
    Unavailable {
        /// Qué se intentaba leer, por ejemplo `contador de frecuencia de CPU`.
        what: &'static str,
        /// Explicación para el log.
        reason: String,
    },
}

/// Error al guardar los ajustes del usuario ([`crate::config`]).
///
/// Leerlos nunca falla (se usan los valores por defecto), así que solo hay
/// errores de validación y de escritura.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// El intervalo pedido está fuera del rango permitido (ADR 0006).
    #[error("el intervalo de {ms} ms está fuera del rango permitido ({min}–{max} ms)")]
    InvalidInterval { ms: u64, min: u64, max: u64 },

    /// Un ajuste del historial no es una de las opciones permitidas.
    #[error("{field} = {value} no es una opción válida ({allowed:?})")]
    InvalidStorage {
        field: &'static str,
        value: u64,
        allowed: &'static [u64],
    },

    /// No se pudo escribir el archivo de ajustes.
    #[error("no se pudo guardar {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

/// Error del almacenamiento del historial ([`crate::store`]).
///
/// Ninguno impide usar la app: sin historial, el tiempo real sigue funcionando.
#[derive(Debug, Error)]
pub enum StoreError {
    /// No se pudo crear la carpeta de la base de datos.
    #[error("no se pudo crear la carpeta {path}: {source}")]
    CreateDir {
        path: String,
        #[source]
        source: std::io::Error,
    },

    /// No se pudo crear el hilo del historial.
    #[error("no se pudo crear el hilo del historial: {0}")]
    Thread(#[source] std::io::Error),

    /// Falló una operación sobre un archivo del historial.
    #[error("no se pudo usar el archivo {path}: {source}")]
    File {
        path: String,
        #[source]
        source: std::io::Error,
    },

    /// Otra instancia de la app ya guarda el historial.
    #[error("otra instancia de SystemPulse ya guarda el historial")]
    InUse,

    /// La base la creó una versión más nueva de la app. No se modifica.
    #[error(
        "la base de datos tiene la versión de esquema {found} y esta app solo conoce hasta la {supported}"
    )]
    UnsupportedVersion { found: i64, supported: i64 },

    /// Falló una migración. Sus cambios se deshicieron: la base sigue en la
    /// versión anterior.
    #[error("no se pudo migrar la base de datos a la versión {version}: {source}")]
    Migration {
        version: i64,
        #[source]
        source: rusqlite::Error,
    },

    /// Cualquier otro error de SQLite.
    #[error("error de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_error_shows_the_code_in_hexadecimal() {
        let err = CollectError::Os {
            api: "PdhAddEnglishCounterW",
            code: 0xC000_0BB8,
        };
        assert_eq!(
            err.to_string(),
            "PdhAddEnglishCounterW falló con el código 0xc0000bb8"
        );
    }

    #[test]
    fn unavailable_error_explains_what_and_why() {
        let err = CollectError::Unavailable {
            what: "contador de frecuencia de CPU",
            reason: "el objeto de rendimiento no existe".to_owned(),
        };
        assert_eq!(
            err.to_string(),
            "contador de frecuencia de CPU no está disponible: el objeto de rendimiento no existe"
        );
    }

    #[test]
    fn collect_error_is_a_standard_error() {
        // Comprueba en tiempo de compilación que implementa `std::error::Error`
        // y que se puede enviar entre hilos (lo necesitará el sampler).
        fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}
        assert_error::<CollectError>();
    }
}
