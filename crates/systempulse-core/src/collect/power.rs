//! Frecuencia base de cada procesador lógico con `CallNtPowerInformation`.
//!
//! Junto con [`pdh`](super::pdh), es el único sitio del núcleo con `unsafe`
//! (una llamada a una API de C con un búfer de salida).
//!
//! **Por qué no PDH `Processor Frequency`:** no es la base, sino la frecuencia
//! **nominal actual**, que Windows baja a veces (en el equipo de desarrollo,
//! algunos P-cores pasaban de 1700 a 1457 MHz durante unos segundos). Aquí se
//! usa `MaxMhz`, que no cambia y coincide con la «velocidad base» del
//! Administrador de tareas.

#![allow(unsafe_code)]

use windows::Win32::System::Power::{
    CallNtPowerInformation, PROCESSOR_POWER_INFORMATION, ProcessorInformation,
};
use windows::Win32::System::Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount};

use crate::error::CollectError;

/// Frecuencia base (`MaxMhz`) de cada procesador lógico en MHz, ordenada por
/// número de procesador. En CPU híbridas los P-cores y los E-cores tienen bases
/// distintas.
///
/// # Errors
///
/// [`CollectError::Os`] si `CallNtPowerInformation` falla, o
/// [`CollectError::Unavailable`] si no devuelve ningún procesador.
pub fn processor_base_mhz() -> Result<Vec<u32>, CollectError> {
    // SAFETY: función sin parámetros de puntero; solo devuelve un número.
    let count = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) } as usize;
    if count == 0 {
        return Err(CollectError::Unavailable {
            what: "frecuencia base por núcleo",
            reason: "GetActiveProcessorCount devolvió 0".to_owned(),
        });
    }
    let mut infos = vec![PROCESSOR_POWER_INFORMATION::default(); count];
    let size = u32::try_from(size_of_val(infos.as_slice())).unwrap_or(u32::MAX);
    // SAFETY: `infos` es un búfer de `count` elementos de la estructura que
    // espera `ProcessorInformation`, `size` es su tamaño exacto en bytes y vive
    // hasta el final de la llamada. No hay búfer de entrada.
    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            None,
            0,
            Some(infos.as_mut_ptr().cast()),
            size,
        )
    };
    if status.is_err() {
        return Err(CollectError::Os {
            api: "CallNtPowerInformation",
            // NTSTATUS es un i32; se muestra con sus bits, como lo documenta Microsoft.
            code: status.0.cast_unsigned(),
        });
    }
    infos.sort_by_key(|info| info.Number);
    Ok(infos.into_iter().map(|info| info.MaxMhz).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logical_processor_has_a_positive_base() {
        let bases = processor_base_mhz().unwrap();
        let logical = std::thread::available_parallelism().unwrap().get();
        assert_eq!(bases.len(), logical);
        assert!(bases.iter().all(|&mhz| mhz > 0), "{bases:?}");
    }

    #[test]
    fn base_does_not_change_between_reads() {
        // Lo contrario que PDH `Processor Frequency`, que baja a ratos.
        assert_eq!(processor_base_mhz(), processor_base_mhz());
    }
}
