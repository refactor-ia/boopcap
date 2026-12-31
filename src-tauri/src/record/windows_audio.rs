//! El micrófono y el audio del sistema, con WASAPI.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::Duration,
};

use wasapi::*;
use windows::Win32::System::Com::CoIncrementMTAUsage;

use super::{
    Audio, CHANNELS, Device, OnInterrupted, Recording, SAMPLE_RATE, start_media_foundation,
};

/// Cada cuánto se busca audio nuevo.
const PERIOD: Duration = Duration::from_millis(20);
/// Lo que guarda el sistema si la app se demora: un segundo, en unidades de 100 ns.
const BUFFER: i64 = 10_000_000;

/// Mientras exista, graba los sonidos elegidos.
pub struct Sounds {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct Input {
    name: &'static str,
    client: AudioClient,
    capture: AudioCaptureClient,
}

impl Sounds {
    pub fn start(
        audio: Audio,
        recording: Arc<Mutex<Recording>>,
        on_interrupted: Arc<OnInterrupted>,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (ready, started) = mpsc::channel();
        // Los objetos de WASAPI no pueden cambiar de hilo.
        let thread = std::thread::spawn(move || {
            let inputs = match open(audio) {
                Ok(inputs) => inputs,
                Err(e) => return drop(ready.send(Err(e))),
            };
            let _ = ready.send(Ok(()));
            let mut bytes = VecDeque::new();
            while !stopped.load(Ordering::Relaxed) {
                std::thread::sleep(PERIOD);
                if let Err(reason) = read(&inputs, &recording, &mut bytes) {
                    return on_interrupted(reason);
                }
            }
        });
        // Si falla, descartarlo espera al hilo, que todavía tiene abierto el archivo.
        let sounds = Self {
            stop,
            thread: Some(thread),
        };
        started
            .recv()
            .map_err(|_| "no se pudo iniciar el audio".to_string())??;
        Ok(sounds)
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn devices() -> Result<DeviceEnumerator, WasapiError> {
    // Alcanza con una vez para todos los hilos, y la ventana pide la lista todo el tiempo.
    static COM: Once = Once::new();
    // SAFETY: solo inicia los servicios del sistema. Si falla, falla también lo que sigue.
    COM.call_once(|| drop(unsafe { CoIncrementMTAUsage() }));
    DeviceEnumerator::new()
}

/// Los micrófonos conectados.
pub fn microphones() -> Result<Vec<Device>, String> {
    let list = || -> Result<Vec<Device>, WasapiError> {
        devices()?
            .get_device_collection(Direction::Capture)?
            .into_iter()
            .map(|device| {
                let device = device?;
                Ok(Device {
                    id: device.get_id()?,
                    name: device.get_friendlyname()?,
                })
            })
            .collect()
    };
    list().map_err(|e| format!("No se pudieron listar los micrófonos: {e}"))
}

/// `None` si no está conectado. Windows recuerda también los que ya no están.
pub fn find_microphone(id: &str) -> Option<wasapi::Device> {
    let device = devices().ok()?.get_device(id).ok()?;
    (device.get_state().ok()? == DeviceState::Active).then_some(device)
}

/// En el orden de las pistas del mezclador.
fn open(audio: Audio) -> Result<Vec<Input>, String> {
    // SAFETY: solo inicia los servicios del sistema.
    unsafe { start_media_foundation() }.map_err(|e| e.message())?;
    let mut inputs = Vec::new();
    if audio.microphone {
        inputs.push(input(
            "el micrófono",
            Direction::Capture,
            audio.chosen(find_microphone)?,
        )?);
    }
    if audio.system {
        inputs.push(input("el audio del sistema", Direction::Render, None)?);
    }
    Ok(inputs)
}

/// Sin uno elegido, usa el del sistema. Un dispositivo de salida abierto para capturar entrega lo
/// que está sonando.
fn input(
    name: &'static str,
    direction: Direction,
    chosen: Option<wasapi::Device>,
) -> Result<Input, String> {
    let open = || -> Result<Input, WasapiError> {
        let device = match chosen {
            Some(device) => device,
            None => DeviceEnumerator::new()?.get_default_device(direction)?,
        };
        let mut client = device.get_iaudioclient()?;
        let format = WaveFormat::new(
            32,
            32,
            SampleType::Float,
            SAMPLE_RATE as usize,
            CHANNELS,
            None,
        );
        let mode = StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns: BUFFER,
        };
        client.initialize_client(&format, Direction::Capture, mode, None)?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        Ok(Input {
            name,
            client,
            capture,
        })
    };
    open().map_err(|e| {
        format!(
            "No se pudo grabar {name}: {e}. Revisá que esté conectado y que Windows lo permita en \
             Configuración > Privacidad y seguridad."
        )
    })
}

fn read(
    inputs: &[Input],
    recording: &Mutex<Recording>,
    bytes: &mut VecDeque<u8>,
) -> Result<(), String> {
    for (track, input) in inputs.iter().enumerate() {
        let lost = |e| format!("se perdió {}: {e}", input.name);
        while input.capture.get_next_packet_size().map_err(lost)? > Some(0) {
            bytes.clear();
            let info = input
                .capture
                .read_from_device_to_deque(bytes)
                .map_err(lost)?;
            let samples: Vec<f32> = bytes
                .make_contiguous()
                .as_chunks()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            let time = (!info.flags.timestamp_error).then_some(info.timestamp as i64);
            recording.lock().unwrap().add_audio(track, time, &samples);
        }
    }
    let written = recording.lock().unwrap().write_audio();
    written.map_err(|e| e.message())
}

impl Drop for Input {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}
