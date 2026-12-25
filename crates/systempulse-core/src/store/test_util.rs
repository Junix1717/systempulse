//! Utilidades de las pruebas del almacenamiento. Datos falsos: solo en pruebas.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::model::{
    CpuMetrics, CpuUsageSource, DiskKind, DiskMetrics, MemoryMetrics, NetworkMetrics, Snapshot,
};

/// Carpeta temporal propia de cada prueba; se borra al soltarla.
///
/// Estas pruebas usan archivos y no `:memory:`: WAL, los bloqueos y reabrir la
/// base no existen en memoria.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "systempulse-store-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn db(&self) -> PathBuf {
        self.0.join("systempulse.db")
    }

    /// Nombres de los archivos de la carpeta, ordenados.
    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn snapshot(ts_ms: u64, cpu: Option<f32>) -> Snapshot {
    Snapshot {
        ts_ms,
        cpu: CpuMetrics {
            total_pct: cpu,
            total_source: cpu.map(|_| CpuUsageSource::Pdh),
            per_core_pct: vec![],
            nominal_freq_mhz: None,
            effective_freq_mhz: None,
        },
        memory: MemoryMetrics {
            total_bytes: 16_000,
            available_bytes: 10_000,
            used_bytes: 6_000,
            commit_used_bytes: 8_000,
            commit_limit_bytes: 20_000,
            pagefile_used_bytes: None,
            pagefile_total_bytes: None,
        },
        disks: vec![],
        networks: vec![],
        processes: None,
    }
}

pub fn disk(mount_point: &str, label: &str, read_bps: Option<f64>) -> DiskMetrics {
    DiskMetrics {
        id: mount_point.trim_end_matches('\\').to_owned(),
        mount_point: mount_point.to_owned(),
        label: label.to_owned(),
        file_system: "NTFS".to_owned(),
        kind: DiskKind::Ssd,
        total_bytes: Some(1000),
        available_bytes: Some(400),
        read_bps,
        write_bps: None,
    }
}

pub fn network(guid: &str, name: &str, rx_bps: Option<f64>) -> NetworkMetrics {
    NetworkMetrics {
        id: guid.to_owned(),
        name: name.to_owned(),
        adapter: "Adaptador de prueba".to_owned(),
        rx_bps,
        tx_bps: None,
        rx_total_bytes: 0,
        tx_total_bytes: 0,
    }
}
