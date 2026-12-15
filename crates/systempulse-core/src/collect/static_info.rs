//! Datos fijos del equipo ([`StaticInfo`]).

use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
use tracing::warn;

use super::power::processor_base_mhz;
use crate::error::CollectError;
use crate::model::StaticInfo;

/// Lee los datos fijos del equipo. Se llama una vez al arrancar.
///
/// Cada dato que no se pueda leer queda como `None` (o vacío) con un `warn!`.
///
/// # Errors
///
/// [`CollectError::Unavailable`] solo si sysinfo no puede inicializarse, porque
/// entonces no hay modelo de CPU ni número de procesadores.
pub fn static_info() -> Result<StaticInfo, CollectError> {
    let system = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
    .map_err(|err| CollectError::Unavailable {
        what: "información del sistema (sysinfo)",
        reason: err.to_string(),
    })?;

    let cpus = system.cpus();
    let cpu_model = cpus
        .first()
        .map(|cpu| cpu.brand().trim().to_owned())
        .unwrap_or_default();
    let logical_cores = u32::try_from(cpus.len()).unwrap_or(u32::MAX);

    let per_core_base_mhz = processor_base_mhz().unwrap_or_else(|err| {
        warn!(%err, "sin frecuencia base por núcleo");
        Vec::new()
    });

    Ok(StaticInfo {
        cpu_model,
        physical_cores: field("núcleos físicos", System::physical_core_count())
            .and_then(|n| u32::try_from(n).ok()),
        logical_cores,
        base_freq_mhz: per_core_base_mhz.iter().copied().max(),
        per_core_base_mhz,
        os_version: os_version(),
        hostname: field("nombre del equipo", System::host_name()),
        total_memory_bytes: system.total_memory(),
        // sysinfo da segundos Unix; 0 significaría que no lo sabe.
        boot_time_ms: field("hora de arranque", System::boot_time())
            .filter(|&secs| secs > 0)
            .and_then(|secs| secs.checked_mul(1000)),
    })
}

/// `Windows 11 Home 26300`: nombre del producto y número de compilación.
fn os_version() -> Option<String> {
    let name = field("versión de Windows", System::long_os_version())?;
    Some(match System::kernel_version() {
        Ok(build) => format!("{name} {build}"),
        Err(_) => name,
    })
}

fn field<T>(what: &str, result: Result<T, sysinfo::Error>) -> Option<T> {
    result
        .inspect_err(|err| warn!(what, %err, "dato del sistema no disponible"))
        .ok()
}
