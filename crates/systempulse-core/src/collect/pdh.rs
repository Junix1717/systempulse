//! Envoltorio seguro sobre PDH (Performance Data Helper) de Windows.
//!
//! Junto con [`power`](super::power), es el único sitio del núcleo con `unsafe`: PDH es una API de C y cada
//! llamada recibe punteros y handles crudos. Aquí se encierran en tipos seguros:
//!
//! - [`PdhQuery`] es dueño del handle de la consulta y lo cierra en `Drop`, así
//!   que no puede filtrarse ni usarse después de cerrado.
//! - Los contadores se identifican con [`CounterId`], un índice dentro de la
//!   consulta: sus handles nunca salen de este módulo.
//!
//! Los contadores se añaden siempre con `PdhAddEnglishCounterW`, que acepta los
//! nombres en inglés aunque Windows esté en otro idioma (riesgo R9).
//!
//! `PdhQuery` no es `Send` (contiene punteros crudos). El sampler (tarea 2.8),
//! que lo moverá a su hilo, decidirá cómo justificarlo.

#![allow(unsafe_code)]

use windows::Win32::System::Performance::{
    PDH_CALC_NEGATIVE_DENOMINATOR, PDH_CALC_NEGATIVE_TIMEBASE, PDH_CALC_NEGATIVE_VALUE,
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT, PDH_FMT_COUNTERVALUE,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_INVALID_DATA,
    PDH_MORE_DATA, PDH_NO_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::core::PCWSTR;

use crate::error::CollectError;

/// `PDH_FMT_NOCAP100`: no recortar a 100 los porcentajes. Hace falta para
/// `% Processor Performance`, que supera 100 con turbo. El crate `windows` no
/// define esta constante (vale `0x8000` en `pdh.h`).
const PDH_FMT_NOCAP100: u32 = 0x0000_8000;

/// Formato de lectura: `f64` sin recortar a 100.
const FORMAT: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | PDH_FMT_NOCAP100);

/// Valores de un contador con comodín: `(instancia, valor)`.
pub type InstanceValues = Vec<(String, Option<f64>)>;

/// Identificador de un contador dentro de su [`PdhQuery`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterId(usize);

/// Consulta PDH con sus contadores.
#[derive(Debug)]
pub struct PdhQuery {
    handle: PDH_HQUERY,
    counters: Vec<PDH_HCOUNTER>,
}

impl PdhQuery {
    /// Abre una consulta sobre los contadores en tiempo real del equipo local.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] si `PdhOpenQueryW` falla.
    pub fn open() -> Result<Self, CollectError> {
        let mut handle = PDH_HQUERY::default();
        // SAFETY: un origen de datos nulo pide los contadores en tiempo real y
        // `handle` es una variable local válida donde PDH escribe el handle.
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut handle) };
        check("PdhOpenQueryW", status)?;
        Ok(Self {
            handle,
            counters: Vec::new(),
        })
    }

    /// Añade un contador por su ruta en inglés, por ejemplo
    /// `\Processor Information(_Total)\% Processor Utility`. Las rutas con
    /// comodín (`(*)`) se leen con [`Self::values_by_instance`].
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] si el contador no existe en este equipo
    /// (`PDH_CSTATUS_NO_OBJECT`, `PDH_CSTATUS_NO_COUNTER`…).
    pub fn add_counter(&mut self, path: &str) -> Result<CounterId, CollectError> {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: `wide` termina en 0 y vive hasta el final de la llamada (PDH
        // copia la ruta); `self.handle` es una consulta abierta, porque solo se
        // cierra en `Drop`; `counter` es una variable local válida.
        let status = unsafe {
            PdhAddEnglishCounterW(self.handle, PCWSTR(wide.as_ptr()), 0, &raw mut counter)
        };
        check("PdhAddEnglishCounterW", status)?;
        self.counters.push(counter);
        Ok(CounterId(self.counters.len() - 1))
    }

    /// Toma una muestra de todos los contadores de la consulta.
    ///
    /// Los contadores de tasa (como los porcentajes de CPU) comparan esta
    /// muestra con la anterior: después de la **primera** no tienen valor.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] si `PdhCollectQueryData` falla.
    pub fn collect(&mut self) -> Result<(), CollectError> {
        // SAFETY: `self.handle` es una consulta abierta (se cierra solo en `Drop`).
        let status = unsafe { PdhCollectQueryData(self.handle) };
        check("PdhCollectQueryData", status)
    }

    /// Valor del contador en la última muestra.
    ///
    /// `Ok(None)` si todavía no hay dato: primera muestra de un contador de
    /// tasa o un cálculo que PDH no pudo hacer en este intervalo.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] ante cualquier otro código de error de PDH.
    pub fn value(&self, id: CounterId) -> Result<Option<f64>, CollectError> {
        let counter = self.counter(id)?;
        let mut value = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: `counter` pertenece a esta consulta, que sigue abierta;
        // `value` es una variable local válida y no se pide el tipo (`None`).
        let status = unsafe { PdhGetFormattedCounterValue(counter, FORMAT, None, &raw mut value) };
        if is_no_data(status) {
            return Ok(None);
        }
        check("PdhGetFormattedCounterValue", status)?;
        // SAFETY: con `PDH_FMT_DOUBLE`, PDH rellena la variante `doubleValue`; y la
        // union empezó a ceros, así que se lee un `f64` inicializado en cualquier caso.
        let double = unsafe { value.Anonymous.doubleValue };
        Ok(is_valid(value.CStatus).then_some(double))
    }

    /// Valores de un contador con comodín (`(*)`) en la última muestra, como
    /// pares `(instancia, valor)`, en el orden que devuelve PDH. Un valor es
    /// `None` si esa instancia todavía no tiene dato.
    ///
    /// `Ok(None)` si el contador entero todavía no tiene dato.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] ante cualquier otro código de error de PDH.
    pub fn values_by_instance(
        &self,
        id: CounterId,
    ) -> Result<Option<InstanceValues>, CollectError> {
        let counter = self.counter(id)?;
        // El número de instancias puede cambiar entre la llamada que pregunta
        // el tamaño y la que lee: se reintenta unas pocas veces.
        for _ in 0..4 {
            let mut size_bytes = 0u32;
            let mut count = 0u32;
            // SAFETY: con un búfer nulo y tamaño 0, PDH solo escribe en
            // `size_bytes` y `count` el tamaño que necesita.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    FORMAT,
                    &raw mut size_bytes,
                    &raw mut count,
                    None,
                )
            };
            if is_no_data(status) {
                return Ok(None);
            }
            if status != PDH_MORE_DATA {
                check("PdhGetFormattedCounterArrayW", status)?;
                return Ok(Some(Vec::new()));
            }

            // El búfer contiene los `count` elementos seguidos de los nombres de
            // las instancias. Se reserva en `u64` para que quede alineado a 8,
            // como exige `PDH_FMT_COUNTERVALUE_ITEM_W` (contiene un `f64`).
            let words = (size_bytes as usize).div_ceil(size_of::<u64>());
            let mut buffer = vec![0u64; words];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            // SAFETY: `buffer` tiene al menos `size_bytes` bytes, alineados a 8,
            // y vive hasta el final de esta iteración.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    FORMAT,
                    &raw mut size_bytes,
                    &raw mut count,
                    Some(items),
                )
            };
            if status == PDH_MORE_DATA {
                continue;
            }
            if is_no_data(status) {
                return Ok(None);
            }
            check("PdhGetFormattedCounterArrayW", status)?;

            // SAFETY: tras una llamada con éxito, PDH escribió `count` elementos
            // válidos al principio de `buffer`, que sigue vivo.
            let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
            let values = items
                .iter()
                .map(|item| {
                    // SAFETY: `szName` apunta a una cadena terminada en 0 dentro
                    // de `buffer`, que sigue vivo.
                    let name = unsafe { item.szName.to_string() }.unwrap_or_default();
                    // SAFETY: con `PDH_FMT_DOUBLE`, PDH rellena `doubleValue` de cada
                    // elemento escrito.
                    let double = unsafe { item.FmtValue.Anonymous.doubleValue };
                    let value = is_valid(item.FmtValue.CStatus).then_some(double);
                    (name, value)
                })
                .collect();
            return Ok(Some(values));
        }
        Err(CollectError::Unavailable {
            what: "contador PDH con comodín",
            reason: "el número de instancias cambió durante la lectura".to_owned(),
        })
    }

    fn counter(&self, id: CounterId) -> Result<PDH_HCOUNTER, CollectError> {
        self.counters
            .get(id.0)
            .copied()
            .ok_or_else(|| CollectError::Unavailable {
                what: "contador PDH",
                reason: format!("el identificador {} no es de esta consulta", id.0),
            })
    }
}

impl Drop for PdhQuery {
    fn drop(&mut self) {
        // SAFETY: `self.handle` es una consulta abierta y esta es la única vez
        // que se cierra; cierra también sus contadores.
        let status = unsafe { PdhCloseQuery(self.handle) };
        if status != 0 {
            tracing::warn!(code = format_args!("{status:#x}"), "PdhCloseQuery falló");
        }
    }
}

/// `Ok` si `status` es `ERROR_SUCCESS` (0).
fn check(api: &'static str, status: u32) -> Result<(), CollectError> {
    if status == 0 {
        Ok(())
    } else {
        Err(CollectError::Os { api, code: status })
    }
}

/// Códigos que significan «todavía no hay dato», no un fallo.
fn is_no_data(status: u32) -> bool {
    matches!(
        status,
        PDH_INVALID_DATA
            | PDH_NO_DATA
            | PDH_CALC_NEGATIVE_DENOMINATOR
            | PDH_CALC_NEGATIVE_TIMEBASE
            | PDH_CALC_NEGATIVE_VALUE
    )
}

/// Estado de un valor individual: válido o nuevo.
fn is_valid(cstatus: u32) -> bool {
    cstatus == PDH_CSTATUS_VALID_DATA || cstatus == PDH_CSTATUS_NEW_DATA
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOTAL_UTILITY: &str = r"\Processor Information(_Total)\% Processor Utility";

    #[test]
    fn rate_counter_has_no_value_after_the_first_sample() {
        let mut query = PdhQuery::open().unwrap();
        let id = query.add_counter(TOTAL_UTILITY).unwrap();
        query.collect().unwrap();
        assert_eq!(query.value(id), Ok(None));
    }

    #[test]
    fn rate_counter_has_a_value_after_the_second_sample() {
        let mut query = PdhQuery::open().unwrap();
        let id = query.add_counter(TOTAL_UTILITY).unwrap();
        query.collect().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        query.collect().unwrap();
        let value = query.value(id).unwrap().expect("valor tras dos muestras");
        assert!(value >= 0.0, "uso negativo: {value}");
    }

    #[test]
    fn wildcard_counter_returns_one_value_per_instance() {
        let mut query = PdhQuery::open().unwrap();
        let id = query
            .add_counter(r"\Processor Information(*)\Processor Frequency")
            .unwrap();
        query.collect().unwrap();
        let values = query.values_by_instance(id).unwrap().expect("valor crudo");
        let logical = std::thread::available_parallelism().unwrap().get();
        // Una instancia por procesador lógico más los totales (`_Total`, `0,_Total`…).
        assert!(values.len() > logical, "{values:?}");
        assert!(
            values
                .iter()
                .all(|(_, mhz)| mhz.is_some_and(|mhz| mhz > 0.0))
        );
    }

    #[test]
    fn unknown_counter_is_an_os_error() {
        let mut query = PdhQuery::open().unwrap();
        let err = query
            .add_counter(r"\Processor Information(_Total)\No Existe")
            .unwrap_err();
        assert!(
            matches!(
                err,
                CollectError::Os {
                    api: "PdhAddEnglishCounterW",
                    ..
                }
            ),
            "{err}"
        );
    }

    #[test]
    fn counter_id_from_another_query_is_rejected() {
        let mut other = PdhQuery::open().unwrap();
        let foreign = other.add_counter(TOTAL_UTILITY).unwrap();
        let empty = PdhQuery::open().unwrap();
        assert!(empty.value(foreign).is_err());
    }
}
