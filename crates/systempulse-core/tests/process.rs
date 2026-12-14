//! Pruebas de integración del recolector de procesos con lecturas reales.
#![cfg(windows)]

use std::thread;
use std::time::{Duration, Instant};

use systempulse_core::collect::{
    Collector, CpuCollector, ProcessCollector, SampleContext, process_detail,
};

/// Ocupa un hilo durante `duration`.
fn busy(duration: Duration) {
    let start = Instant::now();
    let mut x = 0u64;
    while start.elapsed() < duration {
        x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(7));
    }
}

#[test]
fn processes_add_up_to_the_total_cpu() {
    // Criterio de aceptación de la 2.7: la suma del CPU de los procesos ≈ CPU
    // total (±10 puntos). Ambos se miden en la misma ventana, con carga.
    let mut cpu = CpuCollector::new().unwrap();
    let mut processes = ProcessCollector::new().unwrap();
    cpu.collect(&SampleContext::now()).unwrap();
    processes.collect(&SampleContext::now()).unwrap();

    let worker = thread::spawn(|| busy(Duration::from_millis(1_500)));
    thread::sleep(Duration::from_millis(1_500));
    let list = processes.collect(&SampleContext::now()).unwrap();
    let total = cpu.collect(&SampleContext::now()).unwrap().total_pct;
    worker.join().unwrap();

    let sum: f32 = list.iter().filter_map(|p| p.cpu_pct).sum();
    let total = total.expect("CPU total de PDH");
    assert!(
        (sum - total).abs() <= 10.0,
        "suma de procesos {sum:.1} % frente a total {total:.1} %"
    );
    assert!(sum <= 100.5, "la suma normalizada no pasa de 100: {sum}");
}

#[test]
fn a_busy_thread_shows_up_in_its_own_process() {
    let mut processes = ProcessCollector::new().unwrap();
    processes.collect(&SampleContext::now()).unwrap();
    busy(Duration::from_millis(1_000));
    let list = processes.collect(&SampleContext::now()).unwrap();
    let own = list
        .iter()
        .find(|p| p.pid == std::process::id())
        .expect("el propio proceso");
    // Un hilo ocupado ≈ 100 / procesadores lógicos (8,3 % con 12). Se exige la
    // mitad con 64 procesadores como mucho.
    let logical = thread::available_parallelism().map_or(64, |n| n.get()) as f32;
    let expected = 100.0 / logical;
    let cpu = own.cpu_pct.expect("CPU del propio proceso");
    assert!(
        cpu >= expected * 0.5,
        "{cpu:.1} % < {:.1} %",
        expected * 0.5
    );
    assert!(own.memory_bytes > 0);
}

#[test]
fn services_of_other_users_have_cpu_and_memory() {
    // Sin elevación, abrir los servicios falla; NtQuerySystemInformation no los abre.
    let mut processes = ProcessCollector::new().unwrap();
    thread::sleep(Duration::from_millis(200));
    let list = processes.collect(&SampleContext::now()).unwrap();
    let services: Vec<_> = list.iter().filter(|p| p.name == "svchost.exe").collect();
    if services.is_empty() {
        return;
    }
    assert!(services.iter().all(|p| p.cpu_pct.is_some()));
    assert!(
        services.iter().filter(|p| p.memory_bytes > 0).count() * 2 >= services.len(),
        "la mayoría de los svchost.exe tienen memoria"
    );
}

#[test]
fn detail_of_own_process_is_complete() {
    let detail = process_detail(std::process::id())
        .unwrap()
        .expect("el propio proceso existe");
    assert!(!detail.partial, "{detail:?}");
    assert!(
        detail
            .exe_path
            .as_ref()
            .is_some_and(|p| p.to_lowercase().ends_with(".exe"))
    );
    assert!(detail.start_time_ms.is_some());
    // Lo lanzó cargo (o el runner del CI), que sigue vivo.
    assert!(detail.parent_pid.is_some(), "{detail:?}");
}

#[test]
fn protected_processes_give_partial_detail_without_panicking() {
    // System (PID 4): sin ruta ni acceso. Debe llegar con campos a `None`.
    let detail = process_detail(4).unwrap().expect("System existe");
    assert_eq!(detail.name, "System");
    assert!(detail.partial);
    assert_eq!(process_detail(0).unwrap(), None, "el PID 0 no se lista");
    assert_eq!(
        process_detail(u32::MAX - 2).unwrap(),
        None,
        "PID inexistente"
    );
}
