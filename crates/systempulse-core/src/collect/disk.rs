//! Recolector de discos (tarea 2.5).
//!
//! | Métrica | Fuente (vía `sysinfo` `Disks`) |
//! | --- | --- |
//! | Volúmenes, etiqueta, sistema de archivos | `FindFirstVolumeW`, `GetVolumePathNamesForVolumeNameW`, `GetVolumeInformationW` |
//! | Tipo | `GetDriveTypeW` (extraíble) y *seek penalty* del dispositivo (SSD o HDD) |
//! | Capacidad y libre | `GetDiskFreeSpaceExW` |
//! | Lectura y escritura | Bytes acumulados de `IOCTL_DISK_PERFORMANCE` por volumen → tasa con [`rate_per_sec`] |
//!
//! **E/S por volumen, no por disco físico:** el modelo es por volumen (letra) y
//! en el equipo de desarrollo `IOCTL_DISK_PERFORMANCE` sobre `C:` coincidió con
//! PDH `LogicalDisk(C:)` con < 1 % de diferencia en cada segundo de una
//! escritura de 1 GB, sin permisos de administrador. El Administrador de
//! tareas muestra discos físicos; con un solo volumen por disco son iguales.
//!
//! La lista se reconstruye en cada muestra: un volumen que aparece da `None` en
//! las tasas la primera vez, y uno que desaparece deja de listarse sin error.

use std::collections::HashMap;
use std::time::Instant;

use sysinfo::{DiskRefreshKind, Disks};
use tracing::warn;

use super::{Collector, SampleContext, rate_per_sec};
use crate::error::CollectError;
use crate::model::{DiskKind, DiskMetrics};

/// Recolector de la lista de [`DiskMetrics`].
#[derive(Debug)]
pub struct DiskCollector {
    disks: Disks,
    /// Última lectura de E/S de cada volumen, por `id`.
    previous: HashMap<String, IoReading>,
    /// Volúmenes cuya capacidad no se pudo leer en la muestra anterior, para
    /// registrar un solo `warn!` y no uno por ciclo.
    without_capacity: Vec<String>,
}

/// Lectura de un volumen, independiente de sysinfo (para poder probar la
/// lógica sin discos reales).
#[derive(Debug, Clone, PartialEq)]
struct VolumeReading {
    mount_point: String,
    label: String,
    file_system: String,
    kind: DiskKind,
    total_bytes: u64,
    available_bytes: u64,
    total_read_bytes: u64,
    total_written_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct IoReading {
    read: u64,
    written: u64,
    at: Instant,
}

fn refresh_kind() -> DiskRefreshKind {
    DiskRefreshKind::nothing()
        .with_kind()
        .with_storage()
        .with_io_usage()
}

impl DiskCollector {
    /// Enumera los volúmenes y toma la primera lectura de E/S, de modo que la
    /// primera llamada a [`Collector::collect`] ya tiene tasas.
    ///
    /// # Errors
    ///
    /// [`CollectError::Unavailable`] si sysinfo no puede crear la lista.
    pub fn new() -> Result<Self, CollectError> {
        let disks = Disks::new_with_refreshed_list_specifics(refresh_kind()).map_err(|err| {
            CollectError::Unavailable {
                what: "lista de volúmenes",
                reason: err.to_string(),
            }
        })?;
        let now = Instant::now();
        let previous = disks
            .iter()
            .map(|disk| {
                let reading = reading_from(disk);
                (volume_id(&reading.mount_point), io_of(&reading, now))
            })
            .collect();
        Ok(Self {
            disks,
            previous,
            without_capacity: Vec::new(),
        })
    }
}

impl Collector for DiskCollector {
    type Output = Vec<DiskMetrics>;

    fn collect(&mut self, ctx: &SampleContext) -> Result<Vec<DiskMetrics>, CollectError> {
        // `true`: quita de la lista los volúmenes que ya no están montados.
        self.disks.refresh_specifics(true, refresh_kind());
        let readings: Vec<VolumeReading> = self.disks.iter().map(reading_from).collect();
        let metrics = build_metrics(&readings, &mut self.previous, ctx.now);

        // Un volumen sin capacidad legible: avisar solo cuando empieza.
        let failing: Vec<String> = metrics
            .iter()
            .filter(|disk| disk.total_bytes.is_none())
            .map(|disk| disk.id.clone())
            .collect();
        for id in &failing {
            if !self.without_capacity.contains(id) {
                warn!(volume = %id, "no se pudo leer la capacidad del volumen: el campo será null");
            }
        }
        self.without_capacity = failing;

        // Una lista vacía es válida (no debería pasar en Windows, pero no es un
        // error del recolector): la UI mostrará «sin unidades».
        Ok(metrics)
    }
}

fn reading_from(disk: &sysinfo::Disk) -> VolumeReading {
    let usage = disk.usage();
    VolumeReading {
        mount_point: disk.mount_point().to_string_lossy().into_owned(),
        label: disk.name().to_string_lossy().into_owned(),
        file_system: disk.file_system().to_string_lossy().into_owned(),
        kind: kind_of(disk.kind(), disk.is_removable()),
        total_bytes: disk.total_space(),
        available_bytes: disk.available_space(),
        total_read_bytes: usage.total_read_bytes,
        total_written_bytes: usage.total_written_bytes,
    }
}

/// Construye las métricas y deja en `previous` solo los volúmenes actuales:
/// los que desaparecieron se olvidan, y uno que vuelva empezará sin tasas.
fn build_metrics(
    readings: &[VolumeReading],
    previous: &mut HashMap<String, IoReading>,
    now: Instant,
) -> Vec<DiskMetrics> {
    let mut current = HashMap::with_capacity(readings.len());
    let metrics = readings
        .iter()
        .map(|reading| {
            let id = volume_id(&reading.mount_point);
            let io = io_of(reading, now);
            let prev = previous.get(&id);
            let read_bps = rate_per_sec(prev.map(|p| (p.read, p.at)), (io.read, now));
            let write_bps = rate_per_sec(prev.map(|p| (p.written, p.at)), (io.written, now));
            current.insert(id.clone(), io);
            // sysinfo deja la capacidad a 0 si `GetDiskFreeSpaceExW` falla: un
            // volumen montado nunca mide 0 bytes, así que eso es «no disponible».
            let capacity_known = reading.total_bytes > 0;
            DiskMetrics {
                id,
                mount_point: reading.mount_point.clone(),
                label: reading.label.clone(),
                file_system: reading.file_system.clone(),
                kind: reading.kind,
                total_bytes: capacity_known.then_some(reading.total_bytes),
                available_bytes: capacity_known.then_some(reading.available_bytes),
                read_bps,
                write_bps,
            }
        })
        .collect();
    *previous = current;
    metrics
}

fn io_of(reading: &VolumeReading, at: Instant) -> IoReading {
    IoReading {
        read: reading.total_read_bytes,
        written: reading.total_written_bytes,
        at,
    }
}

/// `C:\` → `C:`; una carpeta de montaje (`D:\Montajes\Datos\`) pierde solo la
/// barra final.
fn volume_id(mount_point: &str) -> String {
    let trimmed = mount_point.trim_end_matches('\\');
    if trimmed.is_empty() {
        mount_point.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Lo extraíble manda sobre la tecnología: un SSD por USB es «extraíble».
fn kind_of(kind: sysinfo::DiskKind, removable: bool) -> DiskKind {
    if removable {
        return DiskKind::Removable;
    }
    match kind {
        sysinfo::DiskKind::SSD => DiskKind::Ssd,
        sysinfo::DiskKind::HDD => DiskKind::Hdd,
        sysinfo::DiskKind::Unknown(_) => DiskKind::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const GB: u64 = 1 << 30;

    fn volume(mount: &str, read: u64, written: u64) -> VolumeReading {
        VolumeReading {
            mount_point: mount.to_owned(),
            label: String::new(),
            file_system: "NTFS".to_owned(),
            kind: DiskKind::Ssd,
            total_bytes: 500 * GB,
            available_bytes: 100 * GB,
            total_read_bytes: read,
            total_written_bytes: written,
        }
    }

    #[test]
    fn rates_come_from_the_previous_reading_of_the_same_volume() {
        let t0 = Instant::now();
        let mut previous = HashMap::new();
        let first = build_metrics(&[volume(r"C:\", 1_000, 0)], &mut previous, t0);
        assert_eq!(first[0].read_bps, None, "primera muestra: sin tasa");

        let t1 = t0 + Duration::from_secs(2);
        let second = build_metrics(&[volume(r"C:\", 5_000, GB)], &mut previous, t1);
        assert_eq!(second[0].read_bps, Some(2_000.0));
        assert_eq!(second[0].write_bps, Some(GB as f64 / 2.0));
    }

    #[test]
    fn a_new_volume_starts_without_rates_and_a_removed_one_is_forgotten() {
        let t0 = Instant::now();
        let mut previous = HashMap::new();
        build_metrics(&[volume(r"C:\", 0, 0)], &mut previous, t0);

        // Se conecta un pendrive.
        let t1 = t0 + Duration::from_secs(1);
        let with_usb = build_metrics(
            &[volume(r"C:\", 10, 10), volume(r"E:\", 500, 500)],
            &mut previous,
            t1,
        );
        assert_eq!(with_usb.len(), 2);
        assert!(with_usb[0].write_bps.is_some());
        assert_eq!(with_usb[1].id, "E:");
        assert_eq!(with_usb[1].write_bps, None);

        // Se quita: deja de listarse y no queda estado suyo.
        let t2 = t1 + Duration::from_secs(1);
        let without_usb = build_metrics(&[volume(r"C:\", 20, 20)], &mut previous, t2);
        assert_eq!(without_usb.len(), 1);
        assert!(!previous.contains_key("E:"));

        // Si vuelve, empieza de cero (sus contadores pueden haberse reiniciado).
        let t3 = t2 + Duration::from_secs(1);
        let back = build_metrics(
            &[volume(r"C:\", 30, 30), volume(r"E:\", 0, 0)],
            &mut previous,
            t3,
        );
        assert_eq!(back[1].read_bps, None);
    }

    #[test]
    fn a_counter_that_goes_back_gives_no_rate() {
        let t0 = Instant::now();
        let mut previous = HashMap::new();
        build_metrics(&[volume(r"C:\", 1_000, 1_000)], &mut previous, t0);
        let after = build_metrics(
            &[volume(r"C:\", 10, 10)],
            &mut previous,
            t0 + Duration::from_secs(1),
        );
        assert_eq!(after[0].read_bps, None);
        assert_eq!(after[0].write_bps, None);
    }

    #[test]
    fn zero_capacity_means_unavailable_not_zero() {
        let mut unreadable = volume(r"C:\", 0, 0);
        unreadable.total_bytes = 0;
        unreadable.available_bytes = 0;
        let metrics = build_metrics(&[unreadable], &mut HashMap::new(), Instant::now());
        assert_eq!(metrics[0].total_bytes, None);
        assert_eq!(metrics[0].available_bytes, None);

        // Un disco lleno sí es 0 libre: la capacidad se conoce.
        let mut full = volume(r"D:\", 0, 0);
        full.available_bytes = 0;
        let metrics = build_metrics(&[full], &mut HashMap::new(), Instant::now());
        assert_eq!(metrics[0].available_bytes, Some(0));
    }

    #[test]
    fn volume_ids_drop_the_trailing_backslash() {
        assert_eq!(volume_id(r"C:\"), "C:");
        assert_eq!(volume_id(r"D:\Montajes\Datos\"), r"D:\Montajes\Datos");
        assert_eq!(volume_id(r"\"), r"\");
    }

    #[test]
    fn removable_wins_over_the_technology() {
        assert_eq!(kind_of(sysinfo::DiskKind::SSD, true), DiskKind::Removable);
        assert_eq!(kind_of(sysinfo::DiskKind::SSD, false), DiskKind::Ssd);
        assert_eq!(kind_of(sysinfo::DiskKind::HDD, false), DiskKind::Hdd);
        assert_eq!(
            kind_of(sysinfo::DiskKind::Unknown(-1), false),
            DiskKind::Unknown
        );
    }
}
