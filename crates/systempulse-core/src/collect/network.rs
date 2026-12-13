//! Recolector de red (tarea 2.6).
//!
//! | Métrica | Fuente |
//! | --- | --- |
//! | Interfaces, nombre y adaptador | `GetIfTable2` (`Alias`, `Description`, `InterfaceGuid`) |
//! | Totales recibidos y enviados | `InOctets`, `OutOctets` (contadores de 64 bits) |
//! | Recepción y envío (B/s) | Los totales → [`rate_per_sec`] |
//!
//! **Filtro de interfaces:** solo las que Windows marca como **de hardware**
//! (`HardwareInterface`), que no son filtros NDIS ni loopback y están **activas**
//! (`OperStatus = Up`). Así quedan fuera Hyper-V (`vEthernet`), VPN, los
//! miniport WAN, Wi-Fi Direct, Teredo, 6to4 y similares, sin listas de nombres.
//! En el equipo de desarrollo, de 16 interfaces queda solo la Wi-Fi; tres
//! miniport WAN están `Up`, por eso no basta con mirar el estado.
//!
//! **Por qué no `sysinfo` `Networks`:** su filtro es heurístico (velocidad de
//! enlace, MAC y GUID único) y dejaría pasar adaptadores virtuales con MAC, e
//! identifica cada interfaz por su alias, que el usuario puede renombrar.

use std::collections::HashMap;
use std::time::Instant;

use super::iphlp::{InterfaceRow, interfaces};
use super::{Collector, SampleContext, rate_per_sec};
use crate::error::CollectError;
use crate::model::NetworkMetrics;

/// Recolector de la lista de [`NetworkMetrics`].
#[derive(Debug, Default)]
pub struct NetworkCollector {
    /// Última lectura de cada interfaz, por `id` (GUID).
    previous: HashMap<String, Totals>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Totals {
    rx: u64,
    tx: u64,
    at: Instant,
}

impl NetworkCollector {
    /// Lee la tabla de interfaces una vez, de modo que la primera llamada a
    /// [`Collector::collect`] ya tiene tasas.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] si `GetIfTable2` falla.
    pub fn new() -> Result<Self, CollectError> {
        let mut collector = Self::default();
        build_metrics(&interfaces()?, &mut collector.previous, Instant::now());
        Ok(collector)
    }
}

impl Collector for NetworkCollector {
    type Output = Vec<NetworkMetrics>;

    fn collect(&mut self, ctx: &SampleContext) -> Result<Vec<NetworkMetrics>, CollectError> {
        // Sin la tabla no hay ninguna métrica: es un `Err`. Una lista vacía
        // (sin red) es un resultado válido.
        let rows = interfaces()?;
        Ok(build_metrics(&rows, &mut self.previous, ctx.now))
    }
}

/// Interfaces físicas y activas.
fn is_physical_and_up(row: &InterfaceRow) -> bool {
    row.hardware && !row.filter && !row.loopback && row.up
}

/// Construye las métricas de las interfaces que pasan el filtro y deja en
/// `previous` solo esas: una interfaz que se desactiva se olvida, y si vuelve
/// empieza sin tasas (sus contadores pueden haberse reiniciado).
fn build_metrics(
    rows: &[InterfaceRow],
    previous: &mut HashMap<String, Totals>,
    now: Instant,
) -> Vec<NetworkMetrics> {
    let mut current = HashMap::new();
    let mut metrics: Vec<NetworkMetrics> = rows
        .iter()
        .filter(|row| is_physical_and_up(row))
        .map(|row| {
            let prev = previous.get(&row.guid);
            let totals = Totals {
                rx: row.in_octets,
                tx: row.out_octets,
                at: now,
            };
            current.insert(row.guid.clone(), totals);
            NetworkMetrics {
                id: row.guid.clone(),
                name: row.alias.clone(),
                adapter: row.description.clone(),
                rx_bps: rate_per_sec(prev.map(|p| (p.rx, p.at)), (totals.rx, now)),
                tx_bps: rate_per_sec(prev.map(|p| (p.tx, p.at)), (totals.tx, now)),
                rx_total_bytes: row.in_octets,
                tx_total_bytes: row.out_octets,
            }
        })
        .collect();
    // Orden estable para la UI: por nombre visible.
    metrics.sort_by(|a, b| a.name.cmp(&b.name));
    *previous = current;
    metrics
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn row(guid: &str, alias: &str, rx: u64, tx: u64) -> InterfaceRow {
        InterfaceRow {
            guid: guid.to_owned(),
            alias: alias.to_owned(),
            description: format!("Adaptador {alias}"),
            hardware: true,
            filter: false,
            loopback: false,
            up: true,
            in_octets: rx,
            out_octets: tx,
        }
    }

    #[test]
    fn only_physical_active_interfaces_are_listed() {
        let wifi = row("a", "Wi-Fi", 0, 0);
        let hyper_v = InterfaceRow {
            hardware: false,
            ..row("b", "vEthernet (Default Switch)", 0, 0)
        };
        let wan_up = InterfaceRow {
            hardware: false,
            ..row("c", "Local Area Connection* 8", 0, 0)
        };
        let filter = InterfaceRow {
            filter: true,
            ..row("d", "Wi-Fi-WFP Native MAC Layer", 0, 0)
        };
        let loopback = InterfaceRow {
            loopback: true,
            hardware: false,
            ..row("e", "Loopback", 0, 0)
        };
        let unplugged = InterfaceRow {
            up: false,
            ..row("f", "Ethernet", 0, 0)
        };
        let metrics = build_metrics(
            &[hyper_v, wifi, wan_up, filter, loopback, unplugged],
            &mut HashMap::new(),
            Instant::now(),
        );
        let names: Vec<&str> = metrics.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Wi-Fi"]);
    }

    #[test]
    fn rates_come_from_the_previous_reading_of_the_same_guid() {
        let t0 = Instant::now();
        let mut previous = HashMap::new();
        let first = build_metrics(&[row("a", "Wi-Fi", 1_000, 500)], &mut previous, t0);
        assert_eq!(first[0].rx_bps, None, "primera muestra: sin tasa");
        assert_eq!(first[0].rx_total_bytes, 1_000);

        // Renombrar la interfaz no rompe la tasa: se identifica por GUID.
        let second = build_metrics(
            &[row("a", "Wi-Fi casa", 5_000, 2_500)],
            &mut previous,
            t0 + Duration::from_secs(2),
        );
        assert_eq!(second[0].id, "a");
        assert_eq!(second[0].rx_bps, Some(2_000.0));
        assert_eq!(second[0].tx_bps, Some(1_000.0));
    }

    #[test]
    fn an_interface_that_goes_down_is_forgotten() {
        let t0 = Instant::now();
        let mut previous = HashMap::new();
        build_metrics(
            &[row("a", "Wi-Fi", 10, 10), row("b", "Ethernet", 10, 10)],
            &mut previous,
            t0,
        );
        let down = InterfaceRow {
            up: false,
            ..row("b", "Ethernet", 20, 20)
        };
        let after = build_metrics(
            &[row("a", "Wi-Fi", 20, 20), down],
            &mut previous,
            t0 + Duration::from_secs(1),
        );
        assert_eq!(after.len(), 1);
        assert!(!previous.contains_key("b"));

        // Al volver, empieza sin tasa aunque sus contadores se hayan reiniciado.
        let back = build_metrics(
            &[row("a", "Wi-Fi", 30, 30), row("b", "Ethernet", 0, 0)],
            &mut previous,
            t0 + Duration::from_secs(2),
        );
        let ethernet = back.iter().find(|m| m.id == "b").unwrap();
        assert_eq!(ethernet.rx_bps, None);
    }

    #[test]
    fn interfaces_are_sorted_by_name() {
        let metrics = build_metrics(
            &[row("a", "Wi-Fi", 0, 0), row("b", "Ethernet", 0, 0)],
            &mut HashMap::new(),
            Instant::now(),
        );
        let names: Vec<&str> = metrics.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Ethernet", "Wi-Fi"]);
    }
}
