use serde::Serialize;
use ts_rs::TS;

/// Tipo de unidad de almacenamiento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DiskKind {
    Ssd,
    Hdd,
    /// Unidad extraíble (USB, tarjeta SD…), sea cual sea su tecnología.
    Removable,
    /// El sistema no informa del tipo.
    Unknown,
}

/// Estado de un volumen montado (RF-04).
///
/// Solo se listan volúmenes fijos o extraíbles con punto de montaje; las
/// unidades de red y las particiones sin letra (recuperación, EFI) no.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiskMetrics {
    /// Identificador estable entre muestras: el punto de montaje sin la barra
    /// final (`C:`), igual que la instancia de PDH `LogicalDisk`. Si el volumen
    /// cambia de letra, cuenta como uno nuevo.
    pub id: String,
    /// Punto de montaje, por ejemplo `C:\`.
    pub mount_point: String,
    /// Etiqueta del volumen; puede estar vacía.
    pub label: String,
    /// Sistema de archivos (`NTFS`, `FAT32`, `exFAT`…); puede estar vacío.
    pub file_system: String,
    pub kind: DiskKind,
    /// Capacidad del volumen. `None` si no se pudo leer.
    pub total_bytes: Option<u64>,
    /// Espacio libre disponible para el usuario actual (respeta las cuotas,
    /// como el Explorador de archivos). `None` si no se pudo leer.
    pub available_bytes: Option<u64>,
    /// Lectura en bytes/s durante el último intervalo. `None` en la primera
    /// muestra del volumen o si el contador retrocede.
    pub read_bps: Option<f64>,
    /// Escritura en bytes/s durante el último intervalo. Ídem.
    pub write_bps: Option<f64>,
}
