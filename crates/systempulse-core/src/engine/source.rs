//! Fuente de snapshots con los recolectores reales.

use tracing::warn;

use crate::collect::{
    Collector, CpuCollector, DiskCollector, MemoryCollector, NetworkCollector, ProcessCollector,
    SampleContext, Topic,
};
use crate::error::CollectError;
use crate::model::{ProcessMetrics, Snapshot};

/// Los recolectores del sistema, agrupados en un [`Collector`] que produce
/// [`Snapshot`].
///
/// CPU, memoria, discos y red se recolectan en cada ciclo. Los **procesos**,
/// solo en los ciclos que piden [`Topic::Processes`] (tarea 2.9): el recolector
/// se crea al empezar a pedirlos y se suelta al dejar de hacerlo.
///
/// Se crea **dentro** del hilo del sampler: contiene una consulta PDH, que no
/// se puede mover entre hilos.
#[derive(Debug)]
pub struct SystemSource {
    cpu: CpuCollector,
    memory: MemoryCollector,
    disks: DiskCollector,
    networks: NetworkCollector,
    /// `Some` solo mientras alguien pide procesos.
    processes: Option<ProcessCollector>,
    /// Para avisar una sola vez cuando discos o red fallan, y otra al recuperarse.
    disks_failing: bool,
    networks_failing: bool,
    processes_failing: bool,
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
            processes: None,
            disks_failing: false,
            networks_failing: false,
            processes_failing: false,
        })
    }

    /// La lista de procesos si este ciclo la pide.
    ///
    /// - **Primer ciclo con suscriptores:** se crea el recolector, que toma su
    ///   primera lectura, y el snapshot sale sin procesos. Con dos lecturas
    ///   separadas por microsegundos el % de CPU sería ruido; un ciclo después
    ///   ya hay un intervalo completo.
    /// - **Sin suscriptores:** se suelta el recolector (y su búfer). Si se
    ///   conservara, el primer % de CPU al volver sería la media de todo el
    ///   tiempo sin suscriptores, no la del último intervalo.
    /// - **Si falla**, el snapshot sale sin procesos y se avisa una sola vez.
    fn processes(&mut self, ctx: &SampleContext) -> Option<Vec<ProcessMetrics>> {
        if !ctx.topics.contains(Topic::Processes) {
            self.processes = None;
            return None;
        }
        let failing = &mut self.processes_failing;
        let Some(collector) = &mut self.processes else {
            // Recolector recién creado (o que no se pudo crear): sin lista aún.
            self.processes = track(ProcessCollector::new(), failing, "procesos");
            return None;
        };
        track(collector.collect(ctx), failing, "procesos")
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
            processes: self.processes(ctx),
        })
    }
}

/// Lista vacía si el recolector falla.
fn list_or_empty<T>(
    result: Result<Vec<T>, CollectError>,
    failing: &mut bool,
    what: &str,
) -> Vec<T> {
    track(result, failing, what).unwrap_or_default()
}

/// `Ok` → `Some`, `Err` → `None`, avisando en el log solo cuando el
/// recolector empieza a fallar y cuando se recupera (no en cada ciclo).
fn track<T>(result: Result<T, CollectError>, failing: &mut bool, what: &str) -> Option<T> {
    match result {
        Ok(value) => {
            if *failing {
                warn!(what, "el recolector vuelve a funcionar");
                *failing = false;
            }
            Some(value)
        }
        Err(err) => {
            if !*failing {
                warn!(what, %err, "el recolector falla");
                *failing = true;
            }
            None
        }
    }
}
