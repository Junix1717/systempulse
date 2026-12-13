use serde::Serialize;
use ts_rs::TS;

/// Tráfico de una interfaz de red física (RF-05).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NetworkMetrics {
    /// Identificador estable de la interfaz entre muestras (se decide en la tarea 2.6).
    pub id: String,
    /// Nombre visible del adaptador, por ejemplo `Wi-Fi`.
    pub name: String,
    /// Recepción en bytes/s durante el último intervalo.
    pub rx_bps: Option<f64>,
    /// Envío en bytes/s durante el último intervalo.
    pub tx_bps: Option<f64>,
    /// Bytes recibidos desde el arranque del sistema.
    pub rx_total_bytes: u64,
    /// Bytes enviados desde el arranque del sistema.
    pub tx_total_bytes: u64,
}
