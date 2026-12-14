//! Recolector de procesos y detalle bajo demanda (tarea 2.7).
//!
//! | Métrica | Fuente |
//! | --- | --- |
//! | PID, nombre | `NtQuerySystemInformation(SystemProcessInformation)` |
//! | CPU (%) | Tiempo de CPU acumulado → [`rate_per_sec`], **dividido entre los procesadores lógicos** |
//! | Memoria | Conjunto de trabajo privado (la columna «Memoria» del Administrador de tareas) |
//! | Detalle | Padre y hora de inicio de la misma tabla; ruta y usuario abriendo el proceso |
//!
//! Una sola llamada lee los ~300 procesos en ~3 ms sin abrir ninguno, así que
//! los servicios de otros usuarios también tienen CPU y memoria. `sysinfo`
//! abre cada proceso y, sin elevación, dejaba 173 de 310 a 0 en el equipo de
//! desarrollo (y la suma del CPU de los procesos en 1–10 % con el total en
//! 8–34 %). Detalles y riesgos en [`ntproc`](super::ntproc).
//!
//! El *System Idle Process* (PID 0) no se lista: su «CPU» es el tiempo libre.

use std::collections::HashMap;
use std::time::Instant;

use super::ntproc::{ProcessRow, logical_processors, process_access, processes};
use super::{Collector, SampleContext, rate_per_sec};
use crate::error::CollectError;
use crate::model::{ProcessDetail, ProcessMetrics};

/// PID del *System Idle Process*.
const IDLE_PID: u32 = 0;
/// Unidades de 100 ns por segundo.
const TICKS_PER_SEC: f64 = 10_000_000.0;
/// Unidades de 100 ns entre 1601-01-01 (`FILETIME`) y 1970-01-01 (Unix).
const UNIX_EPOCH_AS_FILETIME: u64 = 116_444_736_000_000_000;

/// Recolector de la lista de [`ProcessMetrics`].
#[derive(Debug)]
pub struct ProcessCollector {
    /// Búfer de `NtQuerySystemInformation`, reutilizado entre ciclos.
    buffer: Vec<u64>,
    /// Último tiempo de CPU de cada proceso, por (PID, hora de creación): si
    /// Windows reutiliza un PID, el proceso nuevo no hereda la lectura del viejo.
    previous: HashMap<(u32, u64), (u64, Instant)>,
    logical_processors: u32,
}

impl ProcessCollector {
    /// Lee la tabla una vez, de modo que la primera llamada a
    /// [`Collector::collect`] ya tiene porcentajes de CPU.
    ///
    /// # Errors
    ///
    /// [`CollectError::Os`] si `NtQuerySystemInformation` falla.
    pub fn new() -> Result<Self, CollectError> {
        let mut collector = Self {
            buffer: Vec::new(),
            previous: HashMap::new(),
            logical_processors: logical_processors(),
        };
        let rows = processes(&mut collector.buffer)?;
        build_metrics(
            &rows,
            &mut collector.previous,
            Instant::now(),
            collector.logical_processors,
        );
        Ok(collector)
    }
}

impl Collector for ProcessCollector {
    type Output = Vec<ProcessMetrics>;

    fn collect(&mut self, ctx: &SampleContext) -> Result<Vec<ProcessMetrics>, CollectError> {
        let rows = processes(&mut self.buffer)?;
        Ok(build_metrics(
            &rows,
            &mut self.previous,
            ctx.now,
            self.logical_processors,
        ))
    }
}

/// Detalle de un proceso, para `get_process_detail` (bajo demanda, no en cada
/// ciclo). `Ok(None)` si el proceso no existe (o es el PID 0).
///
/// Los procesos protegidos o de otros usuarios niegan la ruta y el usuario
/// sin elevación: esos campos quedan a `None` y `partial` a `true`. Nunca se
/// pide elevación.
///
/// # Errors
///
/// [`CollectError::Os`] si no se puede leer la tabla de procesos.
pub fn process_detail(pid: u32) -> Result<Option<ProcessDetail>, CollectError> {
    if pid == IDLE_PID {
        return Ok(None);
    }
    let rows = processes(&mut Vec::new())?;
    let Some(row) = rows.iter().find(|row| row.pid == pid) else {
        return Ok(None);
    };
    let access = process_access(pid);
    Ok(Some(ProcessDetail {
        pid,
        name: row.name.clone(),
        parent_pid: live_parent(&rows, row),
        start_time_ms: filetime_to_unix_ms(row.create_time),
        partial: access.exe_path.is_none() || access.user.is_none(),
        exe_path: access.exe_path,
        user: access.user,
    }))
}

fn build_metrics(
    rows: &[ProcessRow],
    previous: &mut HashMap<(u32, u64), (u64, Instant)>,
    now: Instant,
    logical_processors: u32,
) -> Vec<ProcessMetrics> {
    let mut current = HashMap::with_capacity(rows.len());
    let metrics = rows
        .iter()
        .filter(|row| row.pid != IDLE_PID)
        .map(|row| {
            let key = (row.pid, row.create_time);
            let cpu_pct = rate_per_sec(previous.get(&key).copied(), (row.cpu_time, now))
                .map(|ticks_per_sec| cpu_percent(ticks_per_sec, logical_processors));
            current.insert(key, (row.cpu_time, now));
            ProcessMetrics {
                pid: row.pid,
                name: row.name.clone(),
                cpu_pct,
                memory_bytes: row.private_working_set,
            }
        })
        .collect();
    // Los procesos que terminaron se olvidan.
    *previous = current;
    metrics
}

/// De «100 ns de CPU por segundo» a % del equipo: 1 núcleo ocupado en un
/// equipo de 12 procesadores lógicos es 8,3 %, como en el Administrador de tareas.
#[allow(clippy::cast_possible_truncation)] // 0–100 cabe en f32 de sobra.
fn cpu_percent(ticks_per_sec: f64, logical_processors: u32) -> f32 {
    let busy_processors = ticks_per_sec / TICKS_PER_SEC;
    (busy_processors / f64::from(logical_processors.max(1)) * 100.0).clamp(0.0, 100.0) as f32
}

/// El padre solo cuenta si sigue vivo **y** es más antiguo que el hijo: si no,
/// su PID puede pertenecer ya a otro proceso.
fn live_parent(rows: &[ProcessRow], child: &ProcessRow) -> Option<u32> {
    rows.iter()
        .find(|row| {
            row.pid == child.parent_pid
                && row.pid != IDLE_PID
                && row.create_time <= child.create_time
        })
        .map(|row| row.pid)
}

/// `None` si la hora es anterior a 1970 (procesos del arranque sin hora real).
fn filetime_to_unix_ms(filetime: u64) -> Option<u64> {
    filetime
        .checked_sub(UNIX_EPOCH_AS_FILETIME)
        .filter(|since_epoch| *since_epoch > 0)
        .map(|since_epoch| since_epoch / 10_000)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn row(pid: u32, created: u64, cpu_time: u64) -> ProcessRow {
        ProcessRow {
            pid,
            parent_pid: 0,
            name: format!("p{pid}.exe"),
            create_time: created,
            cpu_time,
            private_working_set: 1024,
        }
    }

    #[test]
    fn cpu_is_normalized_by_logical_processors() {
        // Un núcleo entero (10^7 unidades de 100 ns por segundo) en 12 hilos.
        assert!((cpu_percent(TICKS_PER_SEC, 12) - 8.333).abs() < 0.01);
        assert!((cpu_percent(12.0 * TICKS_PER_SEC, 12) - 100.0).abs() < f32::EPSILON);
        // Nunca pasa de 100 aunque las lecturas se desfasen.
        assert!((cpu_percent(20.0 * TICKS_PER_SEC, 12) - 100.0).abs() < f32::EPSILON);
    }

    #[test]
    fn first_sample_of_a_process_has_no_cpu() {
        let t0 = Instant::now();
        let mut previous = HashMap::new();
        let first = build_metrics(&[row(8, 1, 0)], &mut previous, t0, 4);
        assert_eq!(first[0].cpu_pct, None);
        assert_eq!(first[0].memory_bytes, 1024);

        // Medio segundo de CPU en 1 s con 4 procesadores lógicos: 12,5 %.
        let second = build_metrics(
            &[row(8, 1, 5_000_000)],
            &mut previous,
            t0 + Duration::from_secs(1),
            4,
        );
        assert_eq!(second[0].cpu_pct, Some(12.5));
    }

    #[test]
    fn a_reused_pid_does_not_inherit_the_old_cpu_time() {
        let t0 = Instant::now();
        let mut previous = HashMap::new();
        build_metrics(&[row(8, 1, 90_000_000)], &mut previous, t0, 4);
        // Mismo PID, otra hora de creación: es otro proceso.
        let reused = build_metrics(
            &[row(8, 2, 1_000)],
            &mut previous,
            t0 + Duration::from_secs(1),
            4,
        );
        assert_eq!(reused[0].cpu_pct, None);
        assert_eq!(previous.len(), 1, "el proceso viejo se olvida");
    }

    #[test]
    fn the_idle_process_is_not_listed() {
        let metrics = build_metrics(
            &[row(0, 0, 0), row(4, 1, 0)],
            &mut HashMap::new(),
            Instant::now(),
            4,
        );
        let pids: Vec<u32> = metrics.iter().map(|m| m.pid).collect();
        assert_eq!(pids, [4]);
    }

    #[test]
    fn a_parent_must_be_alive_and_older_than_the_child() {
        let parent = row(100, 10, 0);
        let child = ProcessRow {
            parent_pid: 100,
            ..row(200, 20, 0)
        };
        let rows = [parent.clone(), child.clone()];
        assert_eq!(live_parent(&rows, &child), Some(100));

        // El PID 100 lo tiene ahora un proceso más nuevo que el hijo.
        let impostor = row(100, 30, 0);
        assert_eq!(live_parent(&[impostor, child.clone()], &child), None);
        // El padre ya terminó.
        assert_eq!(live_parent(std::slice::from_ref(&child), &child), None);
    }

    #[test]
    fn filetimes_convert_to_unix_milliseconds() {
        // 2026-01-01T00:00:00Z = 1_767_225_600_000 ms.
        let filetime = UNIX_EPOCH_AS_FILETIME + 1_767_225_600_000 * 10_000;
        assert_eq!(filetime_to_unix_ms(filetime), Some(1_767_225_600_000));
        assert_eq!(filetime_to_unix_ms(0), None);
        assert_eq!(filetime_to_unix_ms(UNIX_EPOCH_AS_FILETIME), None);
    }
}
