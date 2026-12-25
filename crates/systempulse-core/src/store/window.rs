//! Agrupa los snapshots en ventanas de almacenamiento (5 s por defecto).
//!
//! Lógica pura: sin SQLite, hilos ni reloj. El momento de cada muestra es su
//! `ts_ms`, así que una prueba puede simular horas en microsegundos.

use crate::model::Snapshot;

/// Media y máximo de una métrica. Las muestras sin dato no cuentan.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Stat {
    sum: f64,
    count: u32,
    max: f64,
}

impl Stat {
    fn add(&mut self, value: Option<f64>) {
        let Some(value) = value else { return };
        self.max = if self.count == 0 {
            value
        } else {
            self.max.max(value)
        };
        self.sum += value;
        self.count += 1;
    }

    /// `None` si no hubo ningún dato: nunca 0.
    pub fn avg(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / f64::from(self.count))
    }

    pub fn max(&self) -> Option<f64> {
        (self.count > 0).then_some(self.max)
    }
}

/// CPU, memoria y totales de disco y red de una ventana.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct SystemStats {
    /// Muestras de la ventana.
    pub n: u32,
    pub cpu: Stat,
    pub freq: Stat,
    pub mem_used: Stat,
    /// Último valor visto: no cambia dentro de una ventana, salvo rarezas.
    pub mem_total: u64,
    pub commit: Stat,
    pub commit_limit: u64,
    pub disk_read: Stat,
    pub disk_write: Stat,
    pub net_rx: Stat,
    pub net_tx: Stat,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct DiskStats {
    pub mount_point: String,
    pub label: String,
    /// Muestras en las que la unidad estaba montada.
    pub n: u32,
    pub read: Stat,
    pub write: Stat,
    /// Últimos valores vistos.
    pub used_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct NetStats {
    pub guid: String,
    pub name: String,
    pub n: u32,
    pub rx: Stat,
    pub tx: Stat,
}

/// Una ventana: acumula mientras está abierta y después se guarda tal cual.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Window {
    /// Inicio en ms Unix UTC, múltiplo de la duración.
    pub ts: u64,
    pub system: SystemStats,
    pub disks: Vec<DiskStats>,
    pub networks: Vec<NetStats>,
}

impl Window {
    fn new(ts: u64) -> Self {
        Self {
            ts,
            ..Self::default()
        }
    }

    fn add(&mut self, snapshot: &Snapshot) {
        let system = &mut self.system;
        system.n += 1;
        system.cpu.add(snapshot.cpu.total_pct.map(f64::from));
        system
            .freq
            .add(snapshot.cpu.effective_freq_mhz.map(f64::from));
        system.mem_used.add(Some(snapshot.memory.used_bytes as f64));
        system.mem_total = snapshot.memory.total_bytes;
        system
            .commit
            .add(Some(snapshot.memory.commit_used_bytes as f64));
        system.commit_limit = snapshot.memory.commit_limit_bytes;
        // El total se calcula en cada muestra: el máximo de la suma no es la
        // suma de los máximos, que pueden no coincidir en el tiempo.
        let disks = &snapshot.disks;
        system
            .disk_read
            .add(total(disks.iter().map(|d| d.read_bps)));
        system
            .disk_write
            .add(total(disks.iter().map(|d| d.write_bps)));
        let networks = &snapshot.networks;
        system.net_rx.add(total(networks.iter().map(|n| n.rx_bps)));
        system.net_tx.add(total(networks.iter().map(|n| n.tx_bps)));

        for disk in disks {
            let stats = find_or_insert(
                &mut self.disks,
                |s| s.mount_point == disk.mount_point && s.label == disk.label,
                || DiskStats {
                    mount_point: disk.mount_point.clone(),
                    label: disk.label.clone(),
                    n: 0,
                    read: Stat::default(),
                    write: Stat::default(),
                    used_bytes: None,
                    total_bytes: None,
                },
            );
            stats.n += 1;
            stats.read.add(disk.read_bps);
            stats.write.add(disk.write_bps);
            if let (Some(total), Some(available)) = (disk.total_bytes, disk.available_bytes) {
                stats.total_bytes = Some(total);
                stats.used_bytes = Some(total.saturating_sub(available));
            }
        }
        for network in networks {
            let stats = find_or_insert(
                &mut self.networks,
                |s| s.guid == network.id,
                || NetStats {
                    guid: network.id.clone(),
                    name: String::new(),
                    n: 0,
                    rx: Stat::default(),
                    tx: Stat::default(),
                },
            );
            stats.n += 1;
            stats.name.clone_from(&network.name);
            stats.rx.add(network.rx_bps);
            stats.tx.add(network.tx_bps);
        }
    }
}

/// Suma de los valores conocidos; `None` si no hay ninguno. La misma regla que
/// los totales de la vista general.
fn total(values: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    values.flatten().reduce(|a, b| a + b)
}

fn find_or_insert<T>(
    items: &mut Vec<T>,
    matches: impl Fn(&T) -> bool,
    create: impl FnOnce() -> T,
) -> &mut T {
    let index = items.iter().position(matches).unwrap_or_else(|| {
        items.push(create());
        items.len() - 1
    });
    &mut items[index]
}

/// Reparte los snapshots en ventanas y entrega cada una al completarse.
#[derive(Debug)]
pub(super) struct WindowBuilder {
    width_ms: u64,
    /// Duración pedida que aún no se puede usar.
    next_width_ms: Option<u64>,
    open: Option<Window>,
}

impl WindowBuilder {
    /// `width_ms` de 0 se trata como 1.
    pub fn new(width_ms: u64) -> Self {
        Self {
            width_ms: width_ms.max(1),
            next_width_ms: None,
            open: None,
        }
    }

    /// Cambia la duración de las ventanas siguientes.
    ///
    /// Al alargarla se espera al próximo límite de la nueva: a mitad de un minuto,
    /// una ventana de 60 s empezaría a la misma hora que una corta ya guardada, y se
    /// descartaría entera por repetida.
    pub fn set_width(&mut self, width_ms: u64) {
        self.next_width_ms = Some(width_ms.max(1));
    }

    fn adopt_width(&mut self, ts_ms: u64) {
        let Some(next) = self.next_width_ms else {
            return;
        };
        let start = ts_ms - ts_ms % next;
        if self.open.as_ref().is_none_or(|open| start >= open.ts) {
            self.width_ms = next;
            self.next_width_ms = None;
        }
    }

    /// Añade una muestra. Si pertenece a otra ventana, devuelve la anterior.
    ///
    /// Una ventana sin muestras (app en pausa, equipo suspendido) no existe: el
    /// hueco se queda como hueco.
    pub fn push(&mut self, snapshot: &Snapshot) -> Option<Window> {
        self.adopt_width(snapshot.ts_ms);
        let start = snapshot.ts_ms - snapshot.ts_ms % self.width_ms;
        if let Some(open) = &mut self.open {
            // Windows ajusta el reloj unos milisegundos de vez en cuando. Si eso
            // devuelve una muestra a la ventana anterior, se queda en la abierta:
            // cerrarla dejaría dos ventanas a medias con el mismo inicio.
            let slightly_back = start < open.ts && open.ts - snapshot.ts_ms < self.width_ms;
            if open.ts == start || slightly_back {
                open.add(snapshot);
                return None;
            }
        }
        let mut window = Window::new(start);
        window.add(snapshot);
        self.open.replace(window)
    }

    /// Entrega la ventana abierta aunque no esté completa (al cerrar la app).
    pub fn finish(&mut self) -> Option<Window> {
        self.open.take()
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_util::{disk, network, snapshot};
    use super::*;

    fn windows(width_ms: u64, snapshots: &[Snapshot]) -> Vec<Window> {
        let mut builder = WindowBuilder::new(width_ms);
        let mut done: Vec<_> = snapshots.iter().filter_map(|s| builder.push(s)).collect();
        done.extend(builder.finish());
        done
    }

    #[test]
    fn five_samples_make_one_window_with_mean_and_maximum() {
        let samples: Vec<_> = [0.0, 0.0, 100.0, 0.0, 0.0]
            .iter()
            .enumerate()
            .map(|(i, cpu)| snapshot(10_000 + i as u64 * 1000, Some(*cpu)))
            .collect();
        let done = windows(5_000, &samples);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].ts, 10_000);
        assert_eq!(done[0].system.n, 5);
        // El pico de 1 s se conserva en el máximo (D16).
        assert_eq!(done[0].system.cpu.avg(), Some(20.0));
        assert_eq!(done[0].system.cpu.max(), Some(100.0));
    }

    #[test]
    fn windows_are_aligned_to_multiples_of_their_width() {
        let samples: Vec<_> = (0..4)
            .map(|i| snapshot(13_400 + i * 1000, Some(1.0)))
            .collect();
        let done = windows(5_000, &samples);
        let summary: Vec<_> = done.iter().map(|w| (w.ts, w.system.n)).collect();
        assert_eq!(summary, [(10_000, 2), (15_000, 2)]);
    }

    /// Cambiar la duración no pierde muestras ni repite una hora de inicio.
    #[test]
    fn the_width_changes_without_losing_samples() {
        let mut builder = WindowBuilder::new(5_000);
        let mut done = Vec::new();
        for second in 0..200 {
            match second {
                23 => builder.set_width(60_000),
                143 => builder.set_width(5_000),
                _ => {}
            }
            done.extend(builder.push(&snapshot(second * 1000, Some(1.0))));
        }
        done.extend(builder.finish());
        let summary: Vec<_> = done
            .iter()
            .map(|w| (w.ts / 1000, w.system.n))
            .filter(|(_, n)| *n != 5)
            .collect();
        // 5 s hasta el minuto siguiente; 60 s; y de vuelta en el segundo 143.
        assert_eq!(summary, [(60, 60), (120, 23), (140, 2)]);
        assert!(done.windows(2).all(|w| w[0].ts < w[1].ts));
        assert_eq!(done.iter().map(|w| w.system.n).sum::<u32>(), 200);
    }

    #[test]
    fn missing_values_are_ignored_and_never_count_as_zero() {
        let samples = [
            snapshot(0, Some(30.0)),
            snapshot(1000, None),
            snapshot(2000, Some(50.0)),
        ];
        let done = windows(5_000, &samples);
        assert_eq!(done[0].system.n, 3);
        assert_eq!(done[0].system.cpu.avg(), Some(40.0));

        let empty = windows(5_000, &[snapshot(0, None)]);
        assert_eq!(empty[0].system.cpu.avg(), None);
        assert_eq!(empty[0].system.cpu.max(), None);
        assert_eq!(empty[0].system.disk_read.avg(), None, "sin unidades");
    }

    #[test]
    fn a_gap_leaves_no_windows_in_between() {
        // Suspendido entre el segundo 4 y el 3600.
        let samples = [snapshot(4_000, Some(1.0)), snapshot(3_600_000, Some(2.0))];
        let starts: Vec<_> = windows(5_000, &samples).iter().map(|w| w.ts).collect();
        assert_eq!(starts, [0, 3_600_000]);
    }

    #[test]
    fn a_small_clock_adjustment_does_not_split_the_window() {
        let samples = [
            snapshot(5_005, Some(1.0)),
            snapshot(4_990, Some(2.0)),
            snapshot(6_000, Some(3.0)),
        ];
        let done = windows(5_000, &samples);
        assert_eq!(done.len(), 1);
        assert_eq!((done[0].ts, done[0].system.n), (5_000, 3));
    }

    #[test]
    fn a_big_clock_jump_back_starts_another_window() {
        let samples = [snapshot(100_000, Some(1.0)), snapshot(40_000, Some(2.0))];
        let starts: Vec<_> = windows(5_000, &samples).iter().map(|w| w.ts).collect();
        assert_eq!(starts, [100_000, 40_000]);
    }

    /// El máximo del total no es la suma de los máximos de cada unidad.
    #[test]
    fn the_total_peak_is_measured_per_sample() {
        let mut first = snapshot(0, None);
        first.disks = vec![disk("C:\\", "", Some(100.0)), disk("D:\\", "", Some(0.0))];
        let mut second = snapshot(1000, None);
        second.disks = vec![disk("C:\\", "", Some(0.0)), disk("D:\\", "", Some(100.0))];
        let done = windows(5_000, &[first, second]);
        assert_eq!(done[0].system.disk_read.max(), Some(100.0));
        assert_eq!(done[0].disks[0].read.max(), Some(100.0));
        assert_eq!(done[0].disks[1].read.max(), Some(100.0));
    }

    #[test]
    fn devices_are_told_apart_by_their_identity() {
        let mut first = snapshot(0, None);
        first.disks = vec![disk("E:\\", "FOTOS", Some(10.0))];
        first.networks = vec![network("guid-1", "Wi-Fi", Some(5.0))];
        // Otro pendrive en la misma letra, y la interfaz renombrada.
        let mut second = snapshot(1000, None);
        second.disks = vec![disk("E:\\", "MUSICA", Some(20.0))];
        second.networks = vec![network("guid-1", "Casa", Some(7.0))];
        let done = windows(5_000, &[first, second]);
        let disks: Vec<_> = done[0].disks.iter().map(|d| (&*d.label, d.n)).collect();
        assert_eq!(disks, [("FOTOS", 1), ("MUSICA", 1)]);
        assert_eq!(done[0].networks.len(), 1);
        assert_eq!(done[0].networks[0].name, "Casa");
        assert_eq!(done[0].networks[0].rx.avg(), Some(6.0));
        // Capacidad 1000 y 400 libres.
        assert_eq!(done[0].disks[0].used_bytes, Some(600));
    }
}
