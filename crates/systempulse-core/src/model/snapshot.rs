use serde::Serialize;
use ts_rs::TS;

use super::{CpuMetrics, DiskMetrics, MemoryMetrics, NetworkMetrics, ProcessMetrics};

/// Todas las métricas de un ciclo del sampler.
///
/// Es inmutable: el motor lo comparte como `Arc<Snapshot>` con la UI, el escritor
/// de SQLite y el ring buffer, sin copiarlo.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Snapshot {
    /// Momento de la muestra, en milisegundos Unix UTC.
    pub ts_ms: u64,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    /// Volúmenes montados en este momento (las unidades extraíbles aparecen y desaparecen).
    pub disks: Vec<DiskMetrics>,
    /// Interfaces de red físicas activas (sin las virtuales).
    pub networks: Vec<NetworkMetrics>,
    /// Procesos: solo se recolectan si alguna vista está suscrita (tarea 2.9).
    pub processes: Option<Vec<ProcessMetrics>>,
}
