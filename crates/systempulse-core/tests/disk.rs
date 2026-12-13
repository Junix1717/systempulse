//! Pruebas de integración del recolector de discos con lecturas reales.
//!
//! El criterio de aceptación de la tarea 2.5 («al copiar un archivo grande
//! aumenta la escritura de la unidad correcta») se comprueba aquí escribiendo
//! un archivo en la carpeta temporal y forzándolo al disco.
#![cfg(windows)]

use std::fs::{self, File};
use std::io::Write;
use std::thread;
use std::time::{Duration, Instant};

use systempulse_core::collect::{Collector, DiskCollector, SampleContext};
use systempulse_core::model::DiskMetrics;

const MB: u64 = 1024 * 1024;

/// Volumen de la carpeta temporal: el de mayor prefijo común con la ruta.
fn temp_volume(disks: &[DiskMetrics]) -> &DiskMetrics {
    let temp = std::env::temp_dir().to_string_lossy().to_uppercase();
    disks
        .iter()
        .filter(|disk| temp.starts_with(&disk.mount_point.to_uppercase()))
        .max_by_key(|disk| disk.mount_point.len())
        .expect("volumen de la carpeta temporal")
}

#[test]
fn lists_the_system_volume_with_capacity() {
    let disks = DiskCollector::new()
        .unwrap()
        .collect(&SampleContext::now())
        .unwrap();
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
    let disk = disks
        .iter()
        .find(|disk| disk.id.eq_ignore_ascii_case(&system))
        .unwrap_or_else(|| panic!("falta {system} en {disks:?}"));
    let total = disk.total_bytes.expect("capacidad");
    let available = disk.available_bytes.expect("espacio libre");
    assert!(total > 0 && available <= total, "{disk:?}");
    assert!(!disk.file_system.is_empty());
    for disk in &disks {
        assert!(!disk.id.ends_with('\\'), "id sin barra final: {}", disk.id);
    }
}

#[test]
fn writing_a_file_raises_the_write_rate_of_its_volume() {
    const SIZE: u64 = 64 * MB;
    let mut collector = DiskCollector::new().unwrap();
    collector.collect(&SampleContext::now()).unwrap();
    let start = Instant::now();

    let path =
        std::env::temp_dir().join(format!("systempulse-disk-test-{}.bin", std::process::id()));
    let chunk: Vec<u8> = (0..MB).map(|i| (i % 251) as u8).collect();
    let mut file = File::create(&path).unwrap();
    for _ in 0..SIZE / MB {
        file.write_all(&chunk).unwrap();
    }
    // Sin esto los datos podrían quedarse en la caché y no llegar al disco.
    file.sync_all().unwrap();
    drop(file);
    thread::sleep(Duration::from_millis(200));

    let disks = collector.collect(&SampleContext::now()).unwrap();
    let elapsed = start.elapsed().as_secs_f64();
    fs::remove_file(&path).unwrap();

    let disk = temp_volume(&disks);
    let written = disk.write_bps.expect("tasa de escritura") * elapsed;
    // Margen por la medición del intervalo; el NTFS escribe además metadatos.
    assert!(
        written >= (SIZE as f64) * 0.9,
        "{}: {:.1} MB escritos según el recolector, se esperaban ≥ {} MB",
        disk.id,
        written / MB as f64,
        SIZE / MB
    );
}
