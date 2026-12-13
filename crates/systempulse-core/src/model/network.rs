use serde::Serialize;
use ts_rs::TS;

/// Tráfico de una interfaz de red física y activa (RF-05).
///
/// Solo se listan las interfaces que Windows marca como de hardware y están
/// activas: sin Hyper-V, VPN, miniport WAN, túneles ni loopback.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NetworkMetrics {
    /// Identificador estable entre muestras: el GUID de la interfaz, en
    /// minúsculas. No cambia si el usuario la renombra.
    pub id: String,
    /// Nombre visible de la interfaz, por ejemplo `Wi-Fi`.
    pub name: String,
    /// Adaptador (fabricante y modelo), como lo muestra el Administrador de
    /// tareas bajo el nombre.
    pub adapter: String,
    /// Recepción en bytes/s durante el último intervalo. `None` en la primera
    /// muestra de la interfaz o si el contador retrocede.
    pub rx_bps: Option<f64>,
    /// Envío en bytes/s durante el último intervalo. Ídem.
    pub tx_bps: Option<f64>,
    /// Bytes recibidos desde que arrancó el sistema o se activó la interfaz.
    pub rx_total_bytes: u64,
    /// Bytes enviados, ídem.
    pub tx_total_bytes: u64,
}
