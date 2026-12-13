//! Recolector de memoria (tarea 2.4).
//!
//! | Métrica | Fuente |
//! | --- | --- |
//! | Total, disponible | `GetPerformanceInfo` (`PhysicalTotal`, `PhysicalAvailable`) |
//! | Usada | Total − disponible |
//! | Memoria comprometida y su límite | `GetPerformanceInfo` (`CommitTotal`, `CommitLimit`) |
//! | Archivo de paginación | `EnumPageFilesW` (suma de todos los archivos) |
//!
//! **Por qué no `sysinfo`:** su *swap* en Windows es `CommitTotal −
//! PhysicalTotal` (memoria comprometida que no cabe en la RAM), no el uso del
//! archivo de paginación. En el equipo de desarrollo daba 1,54 GB usados frente
//! a los 0,11 GB reales (`EnumPageFilesW` y WMI `Win32_PageFileUsage`
//! coinciden). Total y disponible son los mismos que los de sysinfo
//! (`GlobalMemoryStatusEx`), pero así salen de una sola llamada junto con el
//! commit.

use tracing::{info, warn};

use super::psapi::{page_files, performance_info};
use super::{Collector, SampleContext};
use crate::error::CollectError;
use crate::model::MemoryMetrics;

/// Recolector de [`MemoryMetrics`].
///
/// No guarda lecturas anteriores (no hay tasas); solo recuerda si el archivo de
/// paginación estaba fallando, para registrarlo una vez y no en cada ciclo.
#[derive(Debug, Default)]
pub struct MemoryCollector {
    pagefile_failing: bool,
}

impl MemoryCollector {
    /// Crea el recolector. No reserva recursos del sistema.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Collector for MemoryCollector {
    type Output = MemoryMetrics;

    fn collect(&mut self, _ctx: &SampleContext) -> Result<MemoryMetrics, CollectError> {
        // Sin `GetPerformanceInfo` no hay ninguna métrica: es un `Err`.
        let perf = performance_info()?;

        let pagefile = match page_files(perf.page_size) {
            Ok(files) => {
                if self.pagefile_failing {
                    info!("el archivo de paginación vuelve a estar disponible");
                    self.pagefile_failing = false;
                }
                Some(files)
            }
            Err(err) => {
                if !self.pagefile_failing {
                    warn!(%err, "archivo de paginación no disponible: el campo será null");
                    self.pagefile_failing = true;
                }
                None
            }
        };

        Ok(MemoryMetrics {
            total_bytes: perf.physical_total,
            available_bytes: perf.physical_available,
            used_bytes: perf.physical_total.saturating_sub(perf.physical_available),
            commit_used_bytes: perf.commit_total,
            commit_limit_bytes: perf.commit_limit,
            pagefile_used_bytes: pagefile.map(|files| files.used),
            pagefile_total_bytes: pagefile.map(|files| files.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_consistent_values() {
        let metrics = MemoryCollector::new()
            .collect(&SampleContext::now())
            .unwrap();
        assert!(metrics.total_bytes > 0);
        assert_eq!(
            metrics.used_bytes + metrics.available_bytes,
            metrics.total_bytes
        );
        assert!(metrics.commit_used_bytes <= metrics.commit_limit_bytes);
        let used = metrics.pagefile_used_bytes.expect("archivo de paginación");
        let total = metrics.pagefile_total_bytes.expect("archivo de paginación");
        assert!(used <= total);
    }
}
