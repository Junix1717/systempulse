//! Estado de la telemetría: el sampler, los streams hacia la ventana (tarea 3.11)
//! y el historial (tarea 4.2).
//!
//! Solo une piezas del núcleo con Tauri: la lógica de los streams vive en
//! `systempulse_core::engine::stream` (ADR 0001).

use std::sync::{Mutex, MutexGuard, PoisonError};

use systempulse_core::config::Settings;
use systempulse_core::engine::{
    Sampler, SamplerConfig, SinkClosed, SnapshotSink, StreamHub, SystemSource,
};
use systempulse_core::model::{Snapshot, StaticInfo};
use systempulse_core::store::{Store, StoreConfig, StoreOptions, StoreState, StoreStatus};
use tauri::ipc::Channel;

/// El sampler y quienes leen de él, mientras la app está en marcha.
pub struct Running {
    pub sampler: Sampler,
    pub hub: StreamHub,
    /// `None` si el historial no pudo arrancar: el tiempo real funciona igual.
    store: Option<Store>,
}

impl Running {
    /// Qué está haciendo el historial. Si ni siquiera arrancó, está desactivado.
    pub fn store_status(&self) -> StoreStatus {
        self.store.as_ref().map_or_else(
            || StoreStatus {
                state: StoreState::Disabled {
                    reason: "no se pudo arrancar; el motivo está en el registro de la app"
                        .to_owned(),
                },
                ..StoreStatus::default()
            },
            Store::status,
        )
    }
}

/// Estado que Tauri inyecta en los comandos (`State<Telemetry>`).
///
/// El `Mutex<Option<…>>` permite **sacar** el sampler al salir de la app
/// (`RunEvent::Exit`) para apagarlo en orden. Los comandos lo bloquean solo lo
/// que dura cada llamada; el hilo de reparto nunca lo toca.
pub struct Telemetry {
    running: Mutex<Option<Running>>,
    /// Datos fijos del equipo, leídos una vez al arrancar.
    static_info: Result<StaticInfo, String>,
}

impl Telemetry {
    /// Arranca el sampler con los recolectores reales y los ajustes del
    /// usuario, y lee los datos fijos.
    ///
    /// Si el sampler no arranca, la app sigue abierta (para poder mostrar el
    /// error) y los comandos lo devuelven.
    pub fn start(settings: &Settings) -> Self {
        let config = SamplerConfig {
            interval: settings.sample_interval(),
            ..SamplerConfig::default()
        };
        let running = Sampler::spawn(config, SystemSource::new)
            .and_then(|sampler| {
                let hub = StreamHub::spawn(&sampler)?;
                let store = start_store(&sampler, settings.store_options());
                Ok(Running {
                    sampler,
                    hub,
                    store,
                })
            })
            .inspect_err(|err| tracing::error!(%err, "no se pudo arrancar el sampler"))
            .ok();
        let static_info = systempulse_core::collect::static_info().map_err(|err| {
            tracing::error!(%err, "sin datos fijos del equipo");
            err.to_string()
        });
        Self {
            running: Mutex::new(running),
            static_info,
        }
    }

    pub fn static_info(&self) -> Result<StaticInfo, String> {
        self.static_info.clone()
    }

    /// Ejecuta `f` con el sampler en marcha, o devuelve un error si no lo está.
    pub fn with_running<T>(&self, f: impl FnOnce(&Running) -> T) -> Result<T, String> {
        self.lock()
            .as_ref()
            .map(f)
            .ok_or_else(|| "el motor de muestreo no está en marcha".to_owned())
    }

    /// Cierra todos los streams: la página se recargó o navegó, así que nadie
    /// escucha ya los canales anteriores (`Channel::send` no lo detecta).
    pub fn close_all_streams(&self) {
        if let Some(running) = self.lock().as_ref() {
            running.hub.close_all();
        }
    }

    /// Aplica los ajustes en caliente: el intervalo del sampler (tarea 3.12) y la
    /// ventana y la retención del historial (tarea 4.7). Lo que no cambia no se toca.
    pub fn apply(&self, settings: &Settings) {
        if let Some(running) = self.lock().as_ref() {
            running.sampler.set_interval(settings.sample_interval());
            if let Some(store) = &running.store {
                store.configure(settings.store_options());
            }
        }
    }

    /// Pausa el envío a la ventana mientras está minimizada (tarea 3.8) y lo
    /// reanuda al volver. Los streams siguen abiertos y el sampler, muestreando.
    pub fn set_paused(&self, paused: bool) {
        if let Some(Running { sampler, hub, .. }) = self.lock().as_ref() {
            hub.set_paused(sampler, paused);
        }
    }

    /// Apagado ordenado: cierra los streams, detiene el sampler y espera a los
    /// hilos que leen de él; el del historial guarda antes lo pendiente.
    /// Llamarlo dos veces no hace nada.
    pub fn shutdown(&self) {
        let Some(Running {
            sampler,
            hub,
            store,
        }) = self.lock().take()
        else {
            return;
        };
        let streams = hub.close_all();
        let sent = hub.sent();
        let stats = sampler.stats();
        sampler.shutdown();
        hub.join();
        if let Some(store) = store {
            store.join();
        }
        tracing::info!(
            streams,
            sent,
            cycles = stats.cycles,
            failed = stats.failed,
            skipped = stats.skipped,
            "telemetría detenida en orden"
        );
    }

    fn lock(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Arranca el historial. Si no se puede, lo registra y la app sigue sin él.
fn start_store(sampler: &Sampler, options: StoreOptions) -> Option<Store> {
    let Some(path) = systempulse_core::paths::database_file() else {
        tracing::warn!("sin LOCALAPPDATA: el historial no se guardará");
        return None;
    };
    let config = StoreConfig {
        options,
        ..StoreConfig::new(path)
    };
    Store::spawn(sampler, config)
        .inspect_err(|err| tracing::error!(%err, "no se pudo arrancar el historial"))
        .ok()
}

/// Un `tauri::ipc::Channel` como destino de un stream del núcleo.
///
/// Ojo: `Channel::send` sigue devolviendo `Ok` tras recargar la página, así que
/// [`SinkClosed`] solo llega si falla la serialización o el webview ya no
/// existe; la cancelación real es `unsubscribe` o la recarga.
pub struct ChannelSink(pub Channel<Snapshot>);

impl SnapshotSink for ChannelSink {
    fn send(&self, snapshot: &Snapshot) -> Result<(), SinkClosed> {
        self.0.send(snapshot.clone()).map_err(|err| {
            tracing::debug!(%err, channel = self.0.id(), "no se pudo enviar el snapshot");
            SinkClosed
        })
    }
}
