//! Pruebas de integración del recolector de red con lecturas reales.
//!
//! Para generar tráfico sin contactar con ningún servicio, la prueba envía
//! datagramas UDP a `192.0.2.1`, una dirección reservada para documentación
//! (RFC 5737) que nadie usa: salen por la interfaz de la ruta por defecto y el
//! router los descarta. Aquí se comprueba el envío; la recepción la comprueba
//! `scripts/network-compare.ps1` con pings al router.
#![cfg(windows)]

use std::net::UdpSocket;
use std::thread;
use std::time::Duration;

use systempulse_core::collect::{Collector, NetworkCollector, SampleContext};
use systempulse_core::model::NetworkMetrics;

const DATAGRAM: usize = 1_400;
const COUNT: usize = 2_000;

fn sent(interfaces: &[NetworkMetrics]) -> u64 {
    interfaces.iter().map(|i| i.tx_total_bytes).sum()
}

#[test]
fn listed_interfaces_are_consistent() {
    let interfaces = NetworkCollector::new()
        .unwrap()
        .collect(&SampleContext::now())
        .unwrap();
    for interface in &interfaces {
        assert_eq!(interface.id.len(), 36, "GUID: {}", interface.id);
        assert!(!interface.name.is_empty());
        assert!(!interface.name.contains("Loopback"), "{interface:?}");
    }
}

#[test]
fn sending_traffic_raises_the_transmitted_bytes() {
    let mut collector = NetworkCollector::new().unwrap();
    let before = collector.collect(&SampleContext::now()).unwrap();
    if before.is_empty() {
        // Sin interfaces físicas activas (algunas máquinas virtuales de CI):
        // no hay por dónde medir el envío.
        return;
    }
    let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
        return;
    };
    let payload = [0x5a_u8; DATAGRAM];
    let mut delivered = 0;
    for _ in 0..COUNT {
        // Sin ruta por defecto el envío falla: entonces no hay nada que medir.
        if socket.send_to(&payload, "192.0.2.1:9").is_ok() {
            delivered += DATAGRAM;
        }
    }
    if delivered == 0 {
        return;
    }
    thread::sleep(Duration::from_millis(300));
    let after = collector.collect(&SampleContext::now()).unwrap();
    let increase = sent(&after).saturating_sub(sent(&before));
    assert!(
        increase as f64 >= delivered as f64 * 0.9,
        "enviados {delivered} bytes; las interfaces suman {increase}"
    );
}
