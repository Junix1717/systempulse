//! Comandos de comprobación de la comunicación frontend ↔ backend (tarea 1.7).
//!
//! `ping` prueba una llamada simple (petición → respuesta) y `start_heartbeat`
//! prueba el streaming del backend al frontend por `tauri::ipc::Channel`, que es
//! el mecanismo que usará el motor de métricas en la Fase 2.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tauri::State;
use tauri::ipc::Channel;

/// Intervalo entre ticks del heartbeat.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(1);

/// Estado compartido del heartbeat, registrado con `Builder::manage`.
///
/// Guarda la *generación* vigente: cada `start_heartbeat` la incrementa y cada
/// hilo sigue vivo solo mientras la suya sea la actual. Hace falta porque, tras
/// recargar la página, `Channel::send` sigue devolviendo `Ok` aunque nadie
/// escuche: sin esto, cada recarga dejaría un hilo huérfano.
#[derive(Default)]
pub struct HeartbeatState {
    // `Arc` (contador de referencias atómico) permite que el estado y el hilo
    // compartan el mismo `AtomicU64`; el atómico permite leerlo y modificarlo
    // desde varios hilos sin `Mutex`.
    generation: Arc<AtomicU64>,
}

/// Responde con la versión del núcleo. Confirma que el IPC funciona y que la
/// app enlaza con `systempulse-core`.
#[tauri::command]
pub fn ping() -> String {
    tracing::debug!("ping");
    format!("pong · systempulse-core {}", systempulse_core::VERSION)
}

/// Arranca un hilo que envía un contador por `on_tick` cada segundo.
///
/// Solo hay un heartbeat activo a la vez: arrancar uno nuevo (por ejemplo, al
/// recargar la página) detiene el anterior en su siguiente tick. El hilo
/// también termina si el envío por el canal falla.
///
/// # Errors
///
/// Devuelve un error si el sistema operativo no puede crear el hilo.
#[tauri::command]
pub fn start_heartbeat(
    state: State<'_, HeartbeatState>,
    on_tick: Channel<u64>,
) -> Result<(), String> {
    spawn_ticker(
        Arc::clone(&state.generation),
        HEARTBEAT_INTERVAL,
        move |seq| on_tick.send(seq).is_ok(),
    )
    .map(|_handle| ())
    .map_err(|err| {
        tracing::error!(%err, "could not spawn the heartbeat thread");
        format!("no se pudo crear el hilo del heartbeat: {err}")
    })
}

/// Inicia una generación nueva y lanza su hilo de ticks.
///
/// El hilo se detiene cuando otra llamada inicia una generación posterior o
/// cuando `send` devuelve `false`.
fn spawn_ticker(
    generation: Arc<AtomicU64>,
    interval: Duration,
    mut send: impl FnMut(u64) -> bool + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    // `fetch_add` devuelve el valor anterior: la generación de este hilo es la siguiente.
    let mine = generation.fetch_add(1, Ordering::SeqCst) + 1;
    tracing::info!(generation = mine, "heartbeat started");
    thread::Builder::new()
        .name(format!("heartbeat-{mine}"))
        // `move` transfiere al hilo nuevo la propiedad de `generation` y `send`
        // (que contiene el `Channel`). `Send + 'static` en la firma es lo que el
        // compilador exige para poder moverlos de forma segura a otro hilo.
        .spawn(move || {
            run_ticker(interval, |seq| {
                generation.load(Ordering::SeqCst) == mine && send(seq)
            });
            tracing::debug!(generation = mine, "heartbeat stopped");
        })
}

/// Llama a `emit` con 0, 1, 2… cada `interval`, hasta que `emit` devuelva `false`.
///
/// Usa temporización por *deadline*: el tick N se programa en `inicio + N·interval`
/// en lugar de dormir `interval` después de cada envío. Así el tiempo que tarda
/// `emit` no se acumula como retraso (el mismo patrón usará el sampler, PHASE0 §8).
fn run_ticker(interval: Duration, mut emit: impl FnMut(u64) -> bool) {
    let mut deadline = Instant::now();
    for seq in 0_u64.. {
        if !emit(seq) {
            return;
        }
        deadline += interval;
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_includes_core_version() {
        assert!(ping().ends_with(systempulse_core::VERSION));
    }

    #[test]
    fn ticker_emits_consecutive_values_and_stops_when_emit_fails() {
        let mut seen = Vec::new();
        run_ticker(Duration::from_millis(1), |seq| {
            seen.push(seq);
            seq < 4
        });
        assert_eq!(seen, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn starting_a_new_ticker_stops_the_previous_one() {
        let generation = Arc::new(AtomicU64::new(0));
        // `send` siempre devuelve true: el primer hilo solo puede parar por la generación.
        let first = spawn_ticker(Arc::clone(&generation), Duration::from_millis(1), |_| true)
            .expect("crear el primer hilo");
        let second = spawn_ticker(Arc::clone(&generation), Duration::from_millis(1), |seq| {
            seq < 3
        })
        .expect("crear el segundo hilo");

        // Espera con límite en lugar de `join()`: si el fallo volviera, la prueba
        // fallaría en vez de quedarse colgada.
        let limit = Instant::now() + Duration::from_secs(2);
        while !first.is_finished() && Instant::now() < limit {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(first.is_finished(), "el hilo anterior siguió vivo");
        second.join().expect("el segundo hilo no debe hacer panic");
    }

    #[test]
    fn ticker_does_not_accumulate_delay() {
        // Cada `emit` tarda 40 ms en un intervalo de 50 ms (5 emits, 4 esperas).
        // - Con deadlines: 4 intervalos + el último emit = ~240 ms.
        // - Si se durmiera `interval` tras cada envío: 4 × (40 + 50) + 40 = ~400 ms.
        // Los límites dejan ~100 ms de margen para el temporizador de Windows
        // (~15 ms de resolución) y para runners de CI cargados.
        let interval = Duration::from_millis(50);
        let start = Instant::now();
        run_ticker(interval, |seq| {
            thread::sleep(Duration::from_millis(40));
            seq < 4
        });
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(235),
            "demasiado rápido: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_millis(340),
            "acumula retraso: {elapsed:?}"
        );
    }
}
