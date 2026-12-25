//! Modelos de dominio: lo que el motor mide y envía al frontend (tarea 2.1).
//!
//! Convenciones (definiciones completas en `docs/REQUIREMENTS.md`):
//!
//! - **`Option` significa «no disponible», nunca 0.** Las tasas y los porcentajes
//!   necesitan dos lecturas, así que en la primera muestra son `None`; también lo son
//!   si una fuente (PDH, por ejemplo) falla.
//! - **Unidades base:** bytes, bytes/s, MHz y porcentajes de 0 a 100. Convertir a
//!   KiB, bits/s, etc. es cosa de la UI.
//! - **Tiempo:** milisegundos Unix UTC.
//! - **JSON en `camelCase`** (`totalPct`), que es lo idiomático en TypeScript; en
//!   Rust los campos siguen en `snake_case`.
//!
//! Los tipos TypeScript equivalentes se generan con `ts-rs` en
//! `src/app/core/generated` al ejecutar `cargo test` (configuración en
//! `.cargo/config.toml`). Nunca se escriben a mano: el CI falla si están
//! desactualizados.
//!
//! El modelo cubre el MVP. Cada recolector (tareas 2.3–2.7) puede ajustar su struct
//! al implementarlo.

mod cpu;
mod disk;
mod history;
mod memory;
mod network;
mod process;
mod snapshot;
mod static_info;

pub use cpu::{CpuMetrics, CpuUsageSource};
pub use disk::{DiskKind, DiskMetrics};
pub use history::{
    History, HistoryDisk, HistoryLevel, HistoryNetwork, HistoryRange, HistorySeries, HistoryStats,
};
pub use memory::MemoryMetrics;
pub use network::NetworkMetrics;
pub use process::{ProcessDetail, ProcessMetrics};
pub use snapshot::Snapshot;
pub use static_info::StaticInfo;

#[cfg(test)]
mod tests {
    //! Comprueban el JSON exacto que recibirá el frontend: si cambiara, los tipos
    //! generados y el JSON real dejarían de coincidir. Los valores son datos de
    //! prueba escritos a mano; solo existen en este módulo `#[cfg(test)]`.

    use serde_json::{Value, json};

    use super::*;

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            ts_ms: 1_765_650_000_000,
            cpu: CpuMetrics {
                total_pct: Some(12.5),
                total_source: Some(CpuUsageSource::SystemTimes),
                per_core_pct: vec![Some(10.0), None],
                nominal_freq_mhz: None,
                effective_freq_mhz: None,
            },
            memory: MemoryMetrics {
                total_bytes: 16 * 1024 * 1024 * 1024,
                available_bytes: 8 * 1024 * 1024 * 1024,
                used_bytes: 8 * 1024 * 1024 * 1024,
                commit_used_bytes: 9_000_000_000,
                commit_limit_bytes: 18_000_000_000,
                pagefile_used_bytes: None,
                pagefile_total_bytes: Some(2_000_000_000),
            },
            disks: vec![DiskMetrics {
                id: "C:".to_owned(),
                mount_point: r"C:\".to_owned(),
                label: String::new(),
                file_system: "NTFS".to_owned(),
                kind: DiskKind::Ssd,
                total_bytes: Some(512_000_000_000),
                available_bytes: None,
                read_bps: None,
                write_bps: Some(1_048_576.0),
            }],
            networks: vec![],
            processes: None,
        }
    }

    #[test]
    fn snapshot_serializes_with_camel_case_keys() {
        let value = serde_json::to_value(sample_snapshot()).expect("serializar");
        let keys: Vec<&str> = value
            .as_object()
            .expect("objeto")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            ["cpu", "disks", "memory", "networks", "processes", "tsMs"]
        );
        assert!(value["cpu"].get("totalPct").is_some());
        assert!(value["memory"].get("commitLimitBytes").is_some());
        assert!(value["disks"][0].get("mountPoint").is_some());
    }

    #[test]
    fn unavailable_values_are_null_not_zero_or_missing() {
        // `Option::None` debe llegar como `null`: el frontend lo muestra como
        // «no disponible». Si se omitiera el campo, el tipo TS (`number | null`)
        // mentiría; si fuera 0, la UI mostraría un dato falso.
        let value = serde_json::to_value(sample_snapshot()).expect("serializar");
        assert_eq!(value["cpu"]["nominalFreqMhz"], Value::Null);
        assert_eq!(value["cpu"]["effectiveFreqMhz"], Value::Null);
        assert_eq!(value["cpu"]["perCorePct"], json!([10.0, null]));
        assert_eq!(value["memory"]["pagefileUsedBytes"], Value::Null);
        assert_eq!(value["disks"][0]["readBps"], Value::Null);
        assert_eq!(value["disks"][0]["availableBytes"], Value::Null);
        assert_eq!(value["processes"], Value::Null);
    }

    #[test]
    fn cpu_usage_source_serializes_as_camel_case_string() {
        let sources = [CpuUsageSource::Pdh, CpuUsageSource::SystemTimes];
        let json = serde_json::to_value(sources).expect("serializar");
        assert_eq!(json, json!(["pdh", "systemTimes"]));
        let value = serde_json::to_value(sample_snapshot()).expect("serializar");
        assert_eq!(value["cpu"]["totalSource"], json!("systemTimes"));
    }

    #[test]
    fn disk_kind_serializes_as_lowercase_string() {
        let kinds = [
            DiskKind::Ssd,
            DiskKind::Hdd,
            DiskKind::Removable,
            DiskKind::Unknown,
        ];
        let json = serde_json::to_value(kinds).expect("serializar");
        assert_eq!(json, json!(["ssd", "hdd", "removable", "unknown"]));
    }

    #[test]
    fn large_byte_counts_survive_as_exact_json_numbers() {
        // TS_RS_LARGE_INT = "number": los u64 llegan como `number` de JS, exacto
        // hasta 2^53. 16 GiB está muy por debajo; esta prueba fija el formato.
        let value = serde_json::to_value(sample_snapshot()).expect("serializar");
        assert_eq!(value["memory"]["totalBytes"], json!(17_179_869_184_u64));
        assert_eq!(value["tsMs"], json!(1_765_650_000_000_u64));
    }
}
