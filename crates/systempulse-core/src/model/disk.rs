use serde::Serialize;
use ts_rs::TS;

/// Tipo de unidad de almacenamiento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DiskKind {
    Ssd,
    Hdd,
    Removable,
    /// El sistema no informa del tipo.
    Unknown,
}

/// Estado de un volumen montado (RF-04).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiskMetrics {
    /// Identificador estable del volumen entre muestras. Qué se usa exactamente
    /// (letra o GUID del volumen) se decide en la tarea 2.5.
    pub id: String,
    /// Punto de montaje, por ejemplo `C:\`.
    pub mount_point: String,
    /// Etiqueta del volumen; puede estar vacía.
    pub label: String,
    pub kind: DiskKind,
    pub total_bytes: u64,
    pub available_bytes: u64,
    /// Lectura en bytes/s durante el último intervalo.
    pub read_bps: Option<f64>,
    /// Escritura en bytes/s durante el último intervalo.
    pub write_bps: Option<f64>,
}
