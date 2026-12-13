//! Memoria del sistema con las API de `psapi`: `GetPerformanceInfo` y
//! `EnumPageFilesW` (tarea 2.4).
//!
//! Junto con [`pdh`](super::pdh) y [`power`](super::power), es uno de los únicos
//! sitios del núcleo con `unsafe`: llamadas a API de C con estructuras de salida
//! y una función de retorno (*callback*).
//!
//! Las dos API cuentan en **páginas**; aquí se convierten a bytes.

#![allow(unsafe_code)]

use std::ffi::c_void;

use windows::Win32::Foundation::TRUE;
use windows::Win32::System::ProcessStatus::{
    ENUM_PAGE_FILE_INFORMATION, EnumPageFilesW, GetPerformanceInfo, PERFORMANCE_INFORMATION,
};
use windows::core::{BOOL, PCWSTR};

use crate::error::CollectError;

/// Lo que da `GetPerformanceInfo`, ya en bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceInfo {
    /// Memoria física utilizable por Windows.
    pub physical_total: u64,
    /// Memoria física disponible (lista *standby* + libre + a cero).
    pub physical_available: u64,
    /// Memoria comprometida (*commit charge*).
    pub commit_total: u64,
    /// Límite de la memoria comprometida (RAM + archivos de paginación).
    pub commit_limit: u64,
    /// Tamaño de página, para convertir el resto.
    pub page_size: u64,
}

/// Suma de todos los archivos de paginación, en bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageFiles {
    /// Parte usada.
    pub used: u64,
    /// Tamaño actual (no el máximo configurado: el archivo puede crecer).
    pub total: u64,
}

/// Lee `GetPerformanceInfo`.
///
/// # Errors
///
/// [`CollectError::Os`] si la llamada falla.
pub fn performance_info() -> Result<PerformanceInfo, CollectError> {
    let mut info = PERFORMANCE_INFORMATION::default();
    let size = u32::try_from(size_of::<PERFORMANCE_INFORMATION>()).unwrap_or(u32::MAX);
    // SAFETY: `info` es una estructura válida del tipo que espera la API y
    // `size` es su tamaño exacto; la API solo escribe dentro de ella.
    unsafe { GetPerformanceInfo(&raw mut info, size) }
        .map_err(|err| os_error("GetPerformanceInfo", &err))?;
    let page_size = info.PageSize as u64;
    Ok(PerformanceInfo {
        physical_total: pages_to_bytes(info.PhysicalTotal, page_size),
        physical_available: pages_to_bytes(info.PhysicalAvailable, page_size),
        commit_total: pages_to_bytes(info.CommitTotal, page_size),
        commit_limit: pages_to_bytes(info.CommitLimit, page_size),
        page_size,
    })
}

/// Suma los archivos de paginación con `EnumPageFilesW`. Sin archivo de
/// paginación configurado devuelve `0` y `0`, que es un valor real, no un error.
///
/// # Errors
///
/// [`CollectError::Os`] si la enumeración falla.
pub fn page_files(page_size: u64) -> Result<PageFiles, CollectError> {
    let mut pages = PageFilePages::default();
    // SAFETY: `on_page_file` tiene la firma que espera la API y `pages` vive
    // hasta que termina la llamada, que invoca la función de retorno de forma
    // síncrona y nunca guarda el puntero de contexto.
    unsafe { EnumPageFilesW(Some(on_page_file), (&raw mut pages).cast()) }
        .map_err(|err| os_error("EnumPageFilesW", &err))?;
    Ok(PageFiles {
        used: pages.in_use.saturating_mul(page_size),
        total: pages.size.saturating_mul(page_size),
    })
}

/// Acumulador de páginas que recibe la función de retorno.
#[derive(Debug, Default)]
struct PageFilePages {
    size: u64,
    in_use: u64,
}

/// Función de retorno de `EnumPageFilesW`: se llama una vez por archivo.
unsafe extern "system" fn on_page_file(
    context: *mut c_void,
    info: *mut ENUM_PAGE_FILE_INFORMATION,
    _name: PCWSTR,
) -> BOOL {
    // SAFETY: `context` es el `&mut PageFilePages` que pasa `page_files`, vivo
    // y sin otros préstamos durante la llamada; `info` lo da la API y es válido
    // durante esta función. Se comprueba que no sean nulos.
    if let (Some(pages), Some(info)) = unsafe {
        (
            context.cast::<PageFilePages>().as_mut(),
            info.cast_const().as_ref(),
        )
    } {
        pages.size = pages.size.saturating_add(info.TotalSize as u64);
        pages.in_use = pages.in_use.saturating_add(info.TotalInUse as u64);
    }
    TRUE // seguir con el siguiente archivo
}

fn pages_to_bytes(pages: usize, page_size: u64) -> u64 {
    (pages as u64).saturating_mul(page_size)
}

fn os_error(api: &'static str, err: &windows::core::Error) -> CollectError {
    CollectError::Os {
        api,
        // HRESULT es un i32; se muestra con sus bits, como lo documenta Microsoft.
        code: err.code().0.cast_unsigned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performance_info_is_consistent() {
        let info = performance_info().unwrap();
        assert_eq!(info.page_size, 4096, "página de x64");
        assert!(info.physical_total > 0);
        assert!(info.physical_available <= info.physical_total);
        assert!(info.commit_total <= info.commit_limit);
        // El límite de commit incluye la RAM: nunca es menor que ella.
        assert!(info.commit_limit >= info.physical_total);
    }

    #[test]
    fn page_files_fit_inside_the_commit_limit() {
        let info = performance_info().unwrap();
        let files = page_files(info.page_size).unwrap();
        assert!(files.used <= files.total, "{files:?}");
        assert!(files.total <= info.commit_limit, "{files:?}");
    }

    #[test]
    fn pages_are_converted_to_bytes_without_overflow() {
        assert_eq!(pages_to_bytes(3, 4096), 12_288);
        assert_eq!(pages_to_bytes(usize::MAX, 4096), u64::MAX);
    }
}
