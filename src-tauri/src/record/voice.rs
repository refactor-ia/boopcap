//! Lleva la voz a un volumen parejo mientras se graba. En los silencios vuelve al nivel original,
//! para no subir el ruido de fondo.

use std::collections::VecDeque;

use super::mixer::{CHANNELS, SAMPLE_RATE};

/// Se mide de a 20 ms.
const BLOCK: usize = SAMPLE_RATE as usize / 50;
const BLOCKS_PER_SECOND: usize = 50;

/// Energía media buscada, en decibeles. Da unos -17 LUFS, lo habitual en los videos para compartir.
const TARGET: f32 = -17.0;
const MAX_BOOST: f32 = 20.0;
const MAX_CUT: f32 = -10.0;

/// Cuánto tiene que superar la voz al ruido de fondo.
const ABOVE_NOISE: f32 = 9.0;
/// Por debajo no hay ni ruido: el micrófono está arrancando o el sistema manda silencio.
const SILENCE: f32 = -75.0;
/// El fondo es lo más bajo que se oyó en este tiempo. Al hablar siempre hay pausas cortas.
const NOISE_WINDOW: usize = 15 * BLOCKS_PER_SECOND;
/// Antes de este tiempo no se sabe cuál es el fondo.
const NOISE_START: usize = BLOCKS_PER_SECOND / 2;

/// El volumen de la voz se promedia sobre lo último que se habló.
const VOICE_WINDOW: f32 = 3.0 * BLOCKS_PER_SECOND as f32;
/// Cuánto se espera antes de tomar una pausa como silencio.
const HOLD: usize = BLOCKS_PER_SECOND * 2 / 5;

/// Lo que tarda en subir al empezar a hablar y en volver en los silencios, en segundos.
const RISE: f32 = 0.015;
const FALL: f32 = 0.2;
/// Lo que tarda en recuperarse después de contener un pico.
const RECOVER: f32 = 0.1;
/// Ningún pico amplificado pasa de acá: deja lugar para la compresión del video.
const CEILING: f32 = 0.89;

pub struct Leveler {
    /// Del bloque que se está midiendo.
    energy: f32,
    frames: usize,
    /// Decibeles de los últimos bloques.
    heard: VecDeque<f32>,
    /// Energía media de la voz y cuántos bloques de voz hubo.
    voice: f32,
    voiced: f32,
    /// Bloques que faltan para tomar la pausa como silencio.
    hold: usize,
    /// Factores: al que se va, el de ahora y el que contiene los picos.
    target: f32,
    gain: f32,
    limit: f32,
}

impl Leveler {
    pub fn new() -> Self {
        Self {
            energy: 0.0,
            frames: 0,
            heard: VecDeque::new(),
            voice: 0.0,
            voiced: 0.0,
            hold: 0,
            target: 1.0,
            gain: 1.0,
            limit: 1.0,
        }
    }

    /// Estéreo intercalado. No demora el sonido: cada bloque se escucha con lo medido hasta el
    /// anterior.
    pub fn process(&mut self, samples: &mut [f32]) {
        let [rise, fall, recover] = [RISE, FALL, RECOVER].map(step);
        for frame in samples.as_chunks_mut::<CHANNELS>().0 {
            self.energy += frame.iter().map(|s| s * s).sum::<f32>() / CHANNELS as f32;
            self.frames += 1;
            if self.frames == BLOCK {
                self.measure();
            }
            let pace = if self.target > self.gain { rise } else { fall };
            self.gain += (self.target - self.gain) * pace;
            self.limit += (1.0 - self.limit) * recover;
            let peak = frame.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
            // Lo que ya venía fuerte no se toca: solo se contiene lo que se sube.
            let ceiling = CEILING.max(peak.min(1.0));
            if peak * self.gain * self.limit > ceiling {
                self.limit = ceiling / (peak * self.gain);
            }
            for sample in frame {
                *sample *= self.gain * self.limit;
            }
        }
    }

    fn measure(&mut self) {
        let energy = self.energy / BLOCK as f32;
        let level = 10.0 * energy.max(1e-12).log10();
        self.energy = 0.0;
        self.frames = 0;
        if level > SILENCE {
            self.heard.push_back(level);
            if self.heard.len() > NOISE_WINDOW {
                self.heard.pop_front();
            }
        }
        if self.heard.len() >= NOISE_START && level > self.noise() + ABOVE_NOISE {
            self.voiced = (self.voiced + 1.0).min(VOICE_WINDOW);
            self.voice += (energy - self.voice) / self.voiced;
            self.hold = HOLD;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        self.target = if self.hold > 0 {
            let boost = TARGET - 10.0 * self.voice.log10();
            10f32.powf(boost.clamp(MAX_CUT, MAX_BOOST) / 20.0)
        } else {
            1.0
        };
    }

    /// Casi el mínimo: los más bajos pueden ser del arranque del micrófono.
    fn noise(&self) -> f32 {
        let mut heard: Vec<f32> = self.heard.iter().copied().collect();
        let low = 1 + heard.len() / 50;
        *heard.select_nth_unstable_by(low, f32::total_cmp).1
    }
}

/// Fracción de la diferencia que se recorre en cada muestra.
fn step(seconds: f32) -> f32 {
    1.0 - (-1.0 / (seconds * SAMPLE_RATE as f32)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = SAMPLE_RATE as usize * CHANNELS;

    /// Ruido parejo, siempre igual.
    fn noise(amplitude: f32, len: usize) -> Vec<f32> {
        let mut seed = 1u32;
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * amplitude
            })
            .collect()
    }

    /// Sílabas de 300 ms separadas por 100 ms, sobre un ruido de fondo.
    fn speech(amplitude: f32, len: usize) -> Vec<f32> {
        let mut samples = noise(0.005, len);
        for (i, sample) in samples.iter_mut().enumerate() {
            let time = (i / CHANNELS) as f32 / SAMPLE_RATE as f32;
            if time % 0.4 < 0.3 {
                *sample += (time * 200.0 * std::f32::consts::TAU).sin() * amplitude;
            }
        }
        samples
    }

    fn level(samples: &[f32]) -> f32 {
        10.0 * (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).log10()
    }

    #[test]
    fn el_ruido_parejo_queda_igual() {
        let original = noise(0.02, SECOND * 20);
        let mut samples = original.clone();
        Leveler::new().process(&mut samples);
        assert_eq!(samples, original);
    }

    #[test]
    fn lleva_la_voz_baja_y_la_fuerte_al_mismo_volumen() {
        let last = |amplitude| {
            let mut samples = speech(amplitude, SECOND * 6);
            Leveler::new().process(&mut samples);
            level(&samples[SECOND * 4..])
        };
        let (quiet, loud) = (last(0.04), last(0.4));
        // Con las pausas, la media queda algo por debajo del objetivo.
        assert!((quiet - TARGET).abs() < 2.0, "{quiet}");
        assert!((quiet - loud).abs() < 1.0, "{quiet} {loud}");
    }

    #[test]
    fn no_sube_el_ruido_en_los_silencios() {
        let mut leveler = Leveler::new();
        leveler.process(&mut speech(0.04, SECOND * 5));
        assert!(leveler.gain > 2.0);
        let original = noise(0.005, SECOND * 3);
        let mut samples = original.clone();
        leveler.process(&mut samples);
        let rest = SECOND * 2..;
        assert!((level(&samples[rest.clone()]) - level(&original[rest])).abs() < 0.1);
    }

    #[test]
    fn un_grito_no_satura() {
        let mut leveler = Leveler::new();
        leveler.process(&mut speech(0.04, SECOND * 5));
        let mut samples = speech(0.5, SECOND);
        leveler.process(&mut samples);
        assert!(samples.iter().all(|s| s.abs() <= CEILING + 0.001));
    }

    /// Audio real: `BOOPCAP_RAW` es estéreo f32 a 48 kHz; deja el resultado al lado, en `.out`.
    #[test]
    #[ignore = "necesita un archivo"]
    fn nivela_un_archivo() {
        let path = std::env::var("BOOPCAP_RAW").unwrap();
        let mut samples: Vec<f32> = std::fs::read(&path)
            .unwrap()
            .as_chunks()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let mut leveler = Leveler::new();
        let started = std::time::Instant::now();
        // Como llega del sistema: en tramos que no coinciden con los bloques.
        for piece in samples.chunks_mut(1024) {
            leveler.process(piece);
        }
        println!("{:?}", started.elapsed());
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        std::fs::write(format!("{path}.out"), bytes).unwrap();
    }
}
