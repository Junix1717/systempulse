//! Coste de un ciclo de muestreo (tarea 2.10), con los recolectores reales.
//!
//! ```powershell
//! cargo bench -p systempulse-core --bench cycle
//! ```
//!
//! Criterio de PHASE0 §12 (objetivo inicial): un ciclo sin procesos < 5 ms y con
//! procesos < 30 ms. Mide solo la recolección, no la espera hasta el plazo.

#[cfg(windows)]
mod windows {
    use std::hint::black_box;
    use std::time::Duration;

    use criterion::Criterion;
    use systempulse_core::collect::{
        Collector, CpuCollector, DiskCollector, MemoryCollector, NetworkCollector,
        ProcessCollector, SampleContext, Topics,
    };
    use systempulse_core::engine::SystemSource;

    /// Un ciclo completo de `SystemSource`, con y sin la lista de procesos.
    pub fn cycle(c: &mut Criterion) {
        let mut group = c.benchmark_group("cycle");
        group.measurement_time(Duration::from_secs(10));

        let mut source = SystemSource::new().unwrap();
        group.bench_function("system", |b| {
            b.iter(|| black_box(source.collect(&SampleContext::now()).unwrap()));
        });

        let mut source = SystemSource::new().unwrap();
        let with_processes = Topics { processes: true };
        // El primer ciclo con procesos crea el recolector: no forma parte de
        // un ciclo normal y se deja fuera de la medición.
        source
            .collect(&SampleContext::now().with_topics(with_processes))
            .unwrap();
        group.bench_function("system+processes", |b| {
            b.iter(|| {
                let ctx = SampleContext::now().with_topics(with_processes);
                black_box(source.collect(&ctx).unwrap())
            });
        });
        group.finish();
    }

    /// Cada recolector por separado, para saber de dónde sale el coste.
    pub fn collectors(c: &mut Criterion) {
        let mut group = c.benchmark_group("collector");
        bench(&mut group, "cpu", CpuCollector::new().unwrap());
        bench(&mut group, "memory", MemoryCollector::new());
        bench(&mut group, "disks", DiskCollector::new().unwrap());
        bench(&mut group, "network", NetworkCollector::new().unwrap());
        bench(&mut group, "processes", ProcessCollector::new().unwrap());
        group.finish();
    }

    fn bench<C: Collector>(
        group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
        name: &str,
        mut collector: C,
    ) where
        C::Output: Sized,
    {
        group.bench_function(name, |b| {
            b.iter(|| black_box(collector.collect(&SampleContext::now())));
        });
    }
}

#[cfg(windows)]
criterion::criterion_group!(benches, windows::cycle, windows::collectors);
#[cfg(windows)]
criterion::criterion_main!(benches);

#[cfg(not(windows))]
fn main() {}
