//! Fuente de snapshots con los recolectores reales.

use tracing::warn;

use crate::collect::{
    Collector, CpuCollector, DiskCollector, MemoryCollector, NetworkCollector, SampleContext,
};
use crate::error::CollectError;
use crate::model::Snapshot;

/// Los recolectores del sistema (sin procesos: se añaden con las suscripciones
/// de la tarea 2.9), agrupados en un [`Collector`] que produce [`Snapshot`].
///
/// Se crea **dentro** del hilo del sampler: contiene una consulta PDH, que no
/// se puede mover entre hilos.
#[derive(Debug)]
pub struct SystemSource {
    cpu: CpuCollector,
    memory: MemoryCollector,
    disks: DiskCollector,
    networks: NetworkCollector,
    /// Para avisar una sola vez cuando discos o red fallan, y otra al recuperarse.
    disks_failing: bool,
    networks_failing: bool,
}

impl SystemSource {
    /// # Errors
    ///
    /// El de el primer recolector que no se pueda crear.
    pub fn new() -> Result<Self, CollectError> {
        Ok(Self {
            cpu: CpuCollector::new()?,
            memory: MemoryCollector::new(),
            disks: DiskCollector::new()?,
            networks: NetworkCollector::new()?,
            disks_failing: false,
            networks_failing: false,
        })
    }
}

impl Collector for SystemSource {
    type Output = Snapshot;

    /// Sin CPU o sin memoria no hay snapshot (`Err`: el sampler se salta el
    /// ciclo). Si fallan los discos o la red, el snapshot sale con esa lista
    /// vacía: sus recolectores solo devuelven `Err` cuando falla la
    /// enumeración entera, lo que no se ha observado.
    fn collect(&mut self, ctx: &SampleContext) -> Result<Snapshot, CollectError> {
        let cpu = self.cpu.collect(ctx)?;
        let memory = self.memory.collect(ctx)?;
        let disks = list_or_empty(self.disks.collect(ctx), &mut self.disks_failing, "discos");
        let networks = list_or_empty(
            self.networks.collect(ctx),
            &mut self.networks_failing,
            "red",
        );
        Ok(Snapshot {
            ts_ms: ctx.ts_ms,
            cpu,
            memory,
            disks,
            networks,
            processes: None,
        })
    }
}

fn list_or_empty<T>(
    result: Result<Vec<T>, CollectError>,
    failing: &mut bool,
    what: &str,
) -> Vec<T> {
    match result {
        Ok(list) => {
            if *failing {
                warn!(what, "el recolector vuelve a funcionar");
                *failing = false;
            }
            list
        }
        Err(err) => {
            if !*failing {
                warn!(what, %err, "el recolector falla; la lista sale vacía");
                *failing = true;
            }
            Vec::new()
        }
    }
}
