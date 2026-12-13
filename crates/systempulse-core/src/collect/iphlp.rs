//! Tabla de interfaces de red con `GetIfTable2` (IP Helper, tarea 2.6).
//!
//! Junto con [`pdh`](super::pdh), [`power`](super::power) y
//! [`psapi`](super::psapi), es uno de los únicos sitios del núcleo con
//! `unsafe`: una tabla que reserva Windows y hay que liberar con
//! `FreeMibTable`.
//!
//! Aquí solo se copian los campos que hacen falta a [`InterfaceRow`], un tipo
//! propio y seguro; el filtro de interfaces vive en
//! [`network`](super::network), donde se puede probar sin la API.

#![allow(unsafe_code)]

use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::core::GUID;

use crate::error::CollectError;

/// Bit `HardwareInterface` de `InterfaceAndOperStatusFlags` (`netioapi.h`).
const HARDWARE_INTERFACE: u8 = 1 << 0;
/// Bit `FilterInterface`: filtros NDIS que se apilan sobre otra interfaz.
const FILTER_INTERFACE: u8 = 1 << 1;
/// `IF_TYPE_SOFTWARE_LOOPBACK` (`ipifcons.h`).
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;

/// Lo que se usa de una fila de `MIB_IF_ROW2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceRow {
    /// GUID de la interfaz, en minúsculas: no cambia al renombrarla.
    pub guid: String,
    /// Nombre visible (`Wi-Fi`, `Ethernet`); el usuario puede cambiarlo.
    pub alias: String,
    /// Descripción del adaptador (fabricante y modelo).
    pub description: String,
    /// Windows declara que la interfaz es de hardware (no Hyper-V, VPN,
    /// miniport WAN, túnel…).
    pub hardware: bool,
    /// Filtro NDIS apilado sobre otra interfaz (duplicaría su tráfico).
    pub filter: bool,
    pub loopback: bool,
    /// Estado operativo `Up`.
    pub up: bool,
    /// Bytes recibidos desde que arrancó el sistema o se activó la interfaz.
    pub in_octets: u64,
    /// Bytes enviados, ídem.
    pub out_octets: u64,
}

/// Lee todas las interfaces con `GetIfTable2`.
///
/// # Errors
///
/// [`CollectError::Os`] si la llamada falla.
pub fn interfaces() -> Result<Vec<InterfaceRow>, CollectError> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: `table` es un puntero de salida válido; si la llamada tiene
    // éxito, Windows lo apunta a una tabla que liberamos con `FreeMibTable`.
    let status = unsafe { GetIfTable2(&raw mut table) };
    if status.is_err() || table.is_null() {
        return Err(CollectError::Os {
            api: "GetIfTable2",
            code: status.0,
        });
    }
    let guard = MibTable(table);
    // SAFETY: la tabla es válida hasta que `guard` la libera; `NumEntries`
    // indica cuántas filas siguen a `Table` en la misma reserva.
    let rows = unsafe {
        let count = (*guard.0).NumEntries as usize;
        std::slice::from_raw_parts((&raw const (*guard.0).Table).cast::<MIB_IF_ROW2>(), count)
    };
    Ok(rows.iter().map(row_from).collect())
}

/// Libera la tabla al salir del ámbito, también si algo entra en pánico.
struct MibTable(*mut MIB_IF_TABLE2);

impl Drop for MibTable {
    fn drop(&mut self) {
        // SAFETY: el puntero viene de `GetIfTable2` y solo se libera aquí.
        unsafe { FreeMibTable(self.0.cast_const().cast()) };
    }
}

fn row_from(row: &MIB_IF_ROW2) -> InterfaceRow {
    let flags = row.InterfaceAndOperStatusFlags._bitfield;
    InterfaceRow {
        guid: guid_string(&row.InterfaceGuid),
        alias: wide_to_string(&row.Alias),
        description: wide_to_string(&row.Description),
        hardware: flags & HARDWARE_INTERFACE != 0,
        filter: flags & FILTER_INTERFACE != 0,
        loopback: row.Type == IF_TYPE_SOFTWARE_LOOPBACK,
        up: row.OperStatus == IfOperStatusUp,
        in_octets: row.InOctets,
        out_octets: row.OutOctets,
    }
}

/// Cadena UTF-16 terminada en 0 dentro de un array de tamaño fijo.
fn wide_to_string(wide: &[u16]) -> String {
    let len = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..len])
}

/// `69f712e4-3440-41ef-833f-3e877d03f7da`.
fn guid_string(guid: &GUID) -> String {
    let d4 = guid.data4;
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        guid.data1, guid.data2, guid.data3, d4[0], d4[1], d4[2], d4[3], d4[4], d4[5], d4[6], d4[7]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_interface_table() {
        let rows = interfaces().unwrap();
        assert!(!rows.is_empty());
        // Toda máquina con Windows tiene la interfaz de loopback.
        assert!(rows.iter().any(|row| row.loopback), "{rows:?}");
        assert!(rows.iter().all(|row| row.guid.len() == 36));
    }

    #[test]
    fn guids_are_formatted_like_windows() {
        let guid = GUID::from_u128(0x69f7_12e4_3440_41ef_833f_3e87_7d03_f7da);
        assert_eq!(guid_string(&guid), "69f712e4-3440-41ef-833f-3e877d03f7da");
    }

    #[test]
    fn wide_strings_stop_at_the_first_nul() {
        let mut wide = [0u16; 8];
        for (slot, c) in wide.iter_mut().zip("Wi-Fi".encode_utf16()) {
            *slot = c;
        }
        assert_eq!(wide_to_string(&wide), "Wi-Fi");
        assert_eq!(wide_to_string(&[]), "");
    }
}
