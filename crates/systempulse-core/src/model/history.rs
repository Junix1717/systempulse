use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Tramo del historial que se puede pedir, contado hacia atrás desde ahora.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HistoryRange {
    Hour,
    Day,
    Week,
    Month,
}

/// Nivel de resolución del que sale un dato del historial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HistoryLevel {
    /// Ventanas de pocos segundos.
    Raw,
    Minute,
    Hour,
}

/// Historial de un tramo, en una rejilla uniforme.
///
/// El punto `i` de cada serie cubre `[startMs + i·stepMs, startMs + (i+1)·stepMs)`.
/// Un `null` es un hueco: la app no estaba abierta o el dato no estaba disponible.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct History {
    pub range: HistoryRange,
    pub start_ms: u64,
    pub step_ms: u64,
    /// De dónde salen las estadísticas: el percentil 95 es el de las **medias** de
    /// ese nivel, no el de las muestras.
    pub stats_level: HistoryLevel,
    /// Uso total de CPU, en %.
    pub cpu: HistorySeries,
    /// Memoria en uso, en bytes.
    pub memory: HistorySeries,
    /// Memoria física total, para la escala. `null` si no hay datos.
    pub memory_total_bytes: Option<u64>,
    /// Lectura y escritura, en bytes/s: el total o la unidad pedida.
    pub disk_read: HistorySeries,
    pub disk_write: HistorySeries,
    /// Recepción y envío, en bytes/s: el total o la interfaz pedida.
    pub network_rx: HistorySeries,
    pub network_tx: HistorySeries,
    /// Unidades e interfaces con datos en el tramo.
    pub disks: Vec<HistoryDisk>,
    pub networks: Vec<HistoryNetwork>,
}

/// Una métrica: sus puntos y sus estadísticas en todo el tramo.
///
/// Los puntos van en `f32`: siete cifras sobran para dibujarlos y ocupan la mitad.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistorySeries {
    /// Media de cada punto.
    pub avg: Vec<Option<f32>>,
    /// Máximo real dentro de cada punto.
    pub max: Vec<Option<f32>>,
    pub stats: HistoryStats,
}

/// Estadísticas de un tramo. `null` si no hubo ningún dato.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryStats {
    pub avg: Option<f64>,
    pub max: Option<f64>,
    pub p95: Option<f64>,
}

/// Una unidad con datos. El `id` es el de la base, no la letra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryDisk {
    #[ts(type = "number")]
    pub id: i64,
    pub mount_point: String,
    pub label: String,
}

/// Una interfaz de red con datos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryNetwork {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
}
