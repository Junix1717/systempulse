//! Tabla de procesos con `NtQuerySystemInformation` y detalle con Win32
//! (tarea 2.7).
//!
//! Junto con [`pdh`](super::pdh), [`power`](super::power),
//! [`psapi`](super::psapi) e [`iphlp`](super::iphlp), es uno de los únicos sitios
//! del núcleo con `unsafe`.
//!
//! # Por qué `NtQuerySystemInformation`
//!
//! Una sola llamada devuelve **todos** los procesos con su tiempo de CPU y su
//! memoria, sin abrir ninguno. Es lo que usan el Administrador de tareas y
//! Process Explorer. La alternativa, abrir cada proceso (`OpenProcess` +
//! `GetProcessTimes`, lo que hace `sysinfo`), falla con los servicios de otros
//! usuarios: en el equipo de desarrollo, 173 de 310 procesos quedaban a 0.
//!
//! # Campos reservados
//!
//! `winternl.h` documenta la estructura, pero deja como `Reserved1` el bloque
//! con el *working set* privado, la hora de creación y los tiempos de CPU. Su
//! disposición no ha cambiado desde Windows Vista (es la de
//! `SYSTEM_PROCESS_INFORMATION` en los encabezados de phnt). Las pruebas de este
//! módulo la comprueban contra APIs documentadas (`GetProcessTimes`,
//! `GetProcessMemoryInfo`) para el propio proceso: si Windows la cambiara, las
//! pruebas fallarían.

#![allow(unsafe_code)]

use std::mem::size_of;

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING,
};
use windows::Win32::Security::{
    GetTokenInformation, LookupAccountSidW, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::System::Threading::{
    ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, OpenProcess, OpenProcessToken,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
use windows::core::{PCWSTR, PWSTR};

use crate::error::CollectError;

// Desplazamientos dentro de `Reserved1` (48 bytes).
const WORKING_SET_PRIVATE: usize = 0;
const CREATE_TIME: usize = 24;
const USER_TIME: usize = 32;
const KERNEL_TIME: usize = 40;

/// Tamaño inicial del búfer, en `u64` (512 KB). Cada proceso ocupa ~250 bytes
/// más ~80 por hilo; con 300 procesos y 4.000 hilos sobra.
const INITIAL_WORDS: usize = 64 * 1024;
/// Margen al crecer: entre dos llamadas pueden aparecer procesos.
const GROWTH_WORDS: usize = 16 * 1024;
const MAX_ATTEMPTS: usize = 5;

/// Lo que se usa de una entrada de `SYSTEM_PROCESS_INFORMATION`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessRow {
    pub pid: u32,
    /// PID del proceso que lo creó. Puede haber terminado, y su PID estar
    /// reutilizado por otro proceso.
    pub parent_pid: u32,
    /// Nombre del ejecutable (`chrome.exe`). Vacío para el PID 0.
    pub name: String,
    /// Hora de creación, en unidades de 100 ns desde 1601 (`FILETIME`). Junto
    /// con el PID identifica el proceso aunque el PID se reutilice.
    pub create_time: u64,
    /// Tiempo de CPU acumulado (usuario + núcleo), en unidades de 100 ns.
    pub cpu_time: u64,
    /// Conjunto de trabajo privado en bytes: la columna «Memoria» del
    /// Administrador de tareas.
    pub private_working_set: u64,
}

/// Lee todos los procesos. `buffer` se reutiliza entre llamadas para no
/// reservar medio megabyte en cada ciclo.
///
/// # Errors
///
/// [`CollectError::Os`] si la llamada falla, o [`CollectError::Unavailable`] si
/// el búfer nunca llega a ser suficiente.
pub fn processes(buffer: &mut Vec<u64>) -> Result<Vec<ProcessRow>, CollectError> {
    if buffer.is_empty() {
        buffer.resize(INITIAL_WORDS, 0);
    }
    for _ in 0..MAX_ATTEMPTS {
        let bytes = u32::try_from(buffer.len() * 8).unwrap_or(u32::MAX);
        let mut needed = 0u32;
        // SAFETY: `buffer` es memoria escribible de `bytes` bytes, alineada a 8
        // (lo que pide la estructura), y `needed` es un puntero de salida válido.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                bytes,
                &raw mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            buffer.resize(needed as usize / 8 + GROWTH_WORDS, 0);
            continue;
        }
        if status.is_err() {
            return Err(CollectError::Os {
                api: "NtQuerySystemInformation",
                code: status.0.cast_unsigned(),
            });
        }
        return Ok(parse(buffer));
    }
    Err(CollectError::Unavailable {
        what: "lista de procesos",
        reason: format!("el búfer no bastó tras {MAX_ATTEMPTS} intentos"),
    })
}

/// Recorre la lista enlazada por `NextEntryOffset`, comprobando cada límite.
fn parse(buffer: &[u64]) -> Vec<ProcessRow> {
    let base = buffer.as_ptr().cast::<u8>();
    let len = buffer.len() * 8;
    let entry = size_of::<SYSTEM_PROCESS_INFORMATION>();
    let mut rows = Vec::new();
    let mut offset = 0usize;
    while offset + entry <= len {
        // SAFETY: `offset + entry <= len`, así que la lectura cae dentro del
        // búfer, que está inicializado (son `u64` a 0 o escritos por Windows).
        // `read_unaligned` no exige alineación y la estructura es POD.
        let info = unsafe {
            base.add(offset)
                .cast::<SYSTEM_PROCESS_INFORMATION>()
                .read_unaligned()
        };
        rows.push(row_from(&info, buffer));
        if info.NextEntryOffset == 0 {
            break;
        }
        offset += info.NextEntryOffset as usize;
    }
    rows
}

fn row_from(info: &SYSTEM_PROCESS_INFORMATION, buffer: &[u64]) -> ProcessRow {
    let reserved = &info.Reserved1;
    let field = |at: usize| {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&reserved[at..at + 8]);
        u64::from_le_bytes(bytes)
    };
    ProcessRow {
        pid: handle_to_pid(info.UniqueProcessId.0),
        // `Reserved2` es `InheritedFromUniqueProcessId`.
        parent_pid: handle_to_pid(info.Reserved2),
        name: image_name(&info.ImageName, buffer),
        create_time: field(CREATE_TIME),
        cpu_time: field(USER_TIME).saturating_add(field(KERNEL_TIME)),
        private_working_set: field(WORKING_SET_PRIVATE),
    }
}

/// Los PID viajan como `HANDLE` (un puntero); su valor cabe en 32 bits.
fn handle_to_pid(value: *mut core::ffi::c_void) -> u32 {
    u32::try_from(value.addr()).unwrap_or(u32::MAX)
}

/// El nombre apunta dentro del mismo búfer; solo se lee si es así.
fn image_name(name: &UNICODE_STRING, buffer: &[u64]) -> String {
    let ptr = name.Buffer.0.cast_const();
    let bytes = usize::from(name.Length);
    let start = buffer.as_ptr().addr();
    let end = start + buffer.len() * 8;
    if ptr.is_null()
        || !ptr.addr().is_multiple_of(2)
        || ptr.addr() < start
        || ptr.addr() + bytes > end
    {
        return String::new();
    }
    // SAFETY: el rango `[ptr, ptr + bytes)` está dentro de `buffer` (comprobado),
    // alineado a `u16` e inicializado.
    let wide = unsafe { std::slice::from_raw_parts(ptr, bytes / 2) };
    String::from_utf16_lossy(wide)
}

/// Procesadores lógicos activos de todos los grupos (12 en el equipo de
/// desarrollo). No usa `available_parallelism`, que puede reflejar la afinidad
/// del propio proceso en vez del equipo.
pub fn logical_processors() -> u32 {
    // SAFETY: función sin punteros; `ALL_PROCESSOR_GROUPS` es un argumento válido.
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1)
}

/// Ruta y usuario de un proceso. `None` si Windows niega el acceso (procesos
/// protegidos, o de otros usuarios sin elevación) o si el proceso ya terminó.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ProcessAccess {
    pub exe_path: Option<String>,
    pub user: Option<String>,
}

/// Abre el proceso con el permiso mínimo (`PROCESS_QUERY_LIMITED_INFORMATION`)
/// y lee lo que Windows permita. Nunca pide elevación.
pub fn process_access(pid: u32) -> ProcessAccess {
    // SAFETY: sin punteros; el handle devuelto queda a cargo de `Owned`.
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return ProcessAccess::default();
    };
    let process = Owned(handle);
    ProcessAccess {
        exe_path: exe_path(&process),
        user: user_name(&process),
    }
}

/// Cierra el handle al salir del ámbito.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: el handle es válido (lo abrimos nosotros) y solo se cierra aquí.
        // Si falla no hay nada que hacer: se ignora.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn exe_path(process: &Owned) -> Option<String> {
    let mut path = vec![0u16; 32_768];
    let mut len = u32::try_from(path.len()).unwrap_or(u32::MAX);
    // SAFETY: `path` tiene `len` elementos escribibles y `len` es de entrada y salida.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &raw mut len,
        )
    }
    .ok()?;
    path.truncate(len as usize);
    Some(String::from_utf16_lossy(&path))
}

/// Nombre de la cuenta del token del proceso (`SYSTEM`, `josed`), sin dominio,
/// como la columna «Nombre de usuario» del Administrador de tareas.
fn user_name(process: &Owned) -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: `token` es un puntero de salida válido; si tiene éxito, `Owned` lo cierra.
    unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &raw mut token) }.ok()?;
    let token = Owned(token);

    let mut needed = 0u32;
    // SAFETY: primera llamada sin búfer, solo para saber el tamaño (falla a propósito).
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &raw mut needed) };
    if needed == 0 {
        return None;
    }
    let mut info = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `info` tiene al menos `needed` bytes escribibles, alineados a 8.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(info.as_mut_ptr().cast()),
            needed,
            &raw mut needed,
        )
    }
    .ok()?;
    // SAFETY: la llamada tuvo éxito, así que el búfer empieza con un `TOKEN_USER`
    // válido; su SID apunta dentro del mismo búfer, que sigue vivo.
    let sid = unsafe { (*info.as_ptr().cast::<TOKEN_USER>()).User.Sid };

    let mut name = [0u16; 256];
    let mut domain = [0u16; 256];
    let mut name_len = name.len() as u32;
    let mut domain_len = domain.len() as u32;
    let mut kind = SID_NAME_USE::default();
    // SAFETY: los dos búferes tienen la longitud indicada y `sid` es válido.
    unsafe {
        LookupAccountSidW(
            PCWSTR::null(),
            sid,
            Some(PWSTR(name.as_mut_ptr())),
            &raw mut name_len,
            Some(PWSTR(domain.as_mut_ptr())),
            &raw mut domain_len,
            &raw mut kind,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&name[..name_len as usize]))
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    use super::*;

    fn filetime(ft: FILETIME) -> u64 {
        (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
    }

    /// (creación, usuario + núcleo) del propio proceso, con la API documentada.
    fn own_times() -> (u64, u64) {
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        // SAFETY: el pseudo-handle del propio proceso siempre es válido y los
        // cuatro punteros de salida también.
        unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &raw mut created,
                &raw mut exited,
                &raw mut kernel,
                &raw mut user,
            )
        }
        .unwrap();
        (filetime(created), filetime(kernel) + filetime(user))
    }

    fn own_row() -> ProcessRow {
        processes(&mut Vec::new())
            .unwrap()
            .into_iter()
            .find(|row| row.pid == std::process::id())
            .expect("el propio proceso está en la lista")
    }

    fn burn_cpu() {
        let start = std::time::Instant::now();
        let mut x = 0u64;
        while start.elapsed() < std::time::Duration::from_millis(50) {
            x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(7));
        }
    }

    #[test]
    fn reserved_times_match_get_process_times() {
        burn_cpu();
        let (created, before) = own_times();
        let row = own_row();
        let (_, after) = own_times();
        // Si los desplazamientos de `Reserved1` fueran incorrectos, estos
        // valores serían otros campos y no cuadrarían.
        assert_eq!(row.create_time, created);
        assert!(
            (before..=after).contains(&row.cpu_time),
            "{before} <= {} <= {after}",
            row.cpu_time
        );
    }

    #[test]
    fn reserved_private_working_set_matches_get_process_memory_info() {
        let row = own_row();
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
        // SAFETY: la estructura EX2 empieza como `PROCESS_MEMORY_COUNTERS` y se
        // pasa su tamaño real.
        unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            )
        }
        .unwrap();
        let api = counters.PrivateWorkingSetSize as u64;
        // Se leen en instantes distintos: se admite 4 MB de diferencia.
        assert!(
            row.private_working_set.abs_diff(api) < 4 * 1024 * 1024,
            "NtQuerySystemInformation {} frente a GetProcessMemoryInfo {api}",
            row.private_working_set
        );
        assert!(row.private_working_set > 0);
    }

    #[test]
    fn lists_well_known_processes() {
        let rows = processes(&mut Vec::new()).unwrap();
        assert!(rows.len() > 10, "{} procesos", rows.len());
        let system = rows
            .iter()
            .find(|row| row.pid == 4)
            .expect("System (PID 4)");
        assert_eq!(system.name, "System");
        let own = own_row();
        assert!(own.name.ends_with(".exe"), "{}", own.name);
    }

    #[test]
    fn a_tiny_buffer_grows_until_it_fits() {
        let mut buffer = vec![0u64; 16];
        let rows = processes(&mut buffer).unwrap();
        assert!(!rows.is_empty());
        assert!(buffer.len() > 16);
    }

    #[test]
    fn own_process_detail_is_readable() {
        let access = process_access(std::process::id());
        let path = access.exe_path.expect("ruta del propio proceso");
        assert!(path.to_lowercase().ends_with(".exe"), "{path}");
        assert!(access.user.is_some_and(|user| !user.is_empty()));
    }

    #[test]
    fn missing_process_gives_no_detail_and_no_panic() {
        // Los PID de Windows son múltiplos de 4: este no existe.
        assert_eq!(process_access(u32::MAX - 2), ProcessAccess::default());
    }

    #[test]
    fn logical_processors_is_positive() {
        assert!(logical_processors() >= 1);
    }
}
