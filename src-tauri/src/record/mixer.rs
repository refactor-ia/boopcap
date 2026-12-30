//! Suma el micrófono y el audio del sistema en una sola pista, porque muchos reproductores solo
//! hacen sonar la primera.

use std::collections::VecDeque;

use super::voice::Leveler;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

/// Los tiempos del sistema tiemblan un poco. Por debajo de 20 ms se consideran seguidos: corregir
/// cada temblor metería ruidos.
const TOLERANCE: i64 = SAMPLE_RATE as i64 / 50;

/// Lo máximo que puede adelantarse un sonido a lo ya entregado. Sin límite, un tiempo equivocado o un
/// codificador frenado llenarían la memoria.
const MAX_AHEAD: i64 = SAMPLE_RATE as i64 * 10;

/// Las posiciones se cuentan en muestras por canal desde el comienzo del video.
pub struct Mixer {
    tracks: Vec<Track>,
    /// Hasta dónde ya se entregó.
    position: i64,
}

#[derive(Default)]
struct Track {
    /// Intercaladas. La primera corresponde a `Mixer::position`.
    samples: VecDeque<f32>,
    /// Solo el micrófono.
    leveler: Option<Leveler>,
}

impl Mixer {
    pub fn new(tracks: usize) -> Self {
        Self {
            tracks: (0..tracks).map(|_| Track::default()).collect(),
            position: 0,
        }
    }

    /// Nivela la voz de esa pista.
    pub fn level_voice(mut self, track: usize) -> Self {
        self.tracks[track].leveler = Some(Leveler::new());
        self
    }

    /// Hasta dónde hay audio en una pista.
    pub fn end(&self, track: usize) -> i64 {
        self.position + (self.tracks[track].samples.len() / CHANNELS) as i64
    }

    /// Agrega audio estéreo intercalado que empezó a sonar en `at`.
    pub fn push(&mut self, track: usize, at: i64, samples: &[f32]) {
        let expected = self.end(track);
        if at.max(expected).saturating_sub(self.position) > MAX_AHEAD {
            return;
        }
        let track = &mut self.tracks[track];
        let gap = at.saturating_sub(expected);
        // Con la pista vacía no hay nada que seguir: vale el tiempo exacto.
        let late = if gap.unsigned_abs() < TOLERANCE as u64 && !track.samples.is_empty() {
            0
        } else if gap > 0 {
            let silence = track.samples.len() + gap as usize * CHANNELS;
            track.samples.resize(silence, 0.0);
            0
        } else {
            // Ese tramo ya está ocupado o ya se entregó.
            (gap.unsigned_abs() as usize).saturating_mul(CHANNELS)
        };
        let mut samples: Vec<f32> = samples.iter().skip(late).copied().collect();
        if let Some(leveler) = &mut track.leveler {
            leveler.process(&mut samples);
        }
        track.samples.extend(samples);
    }

    /// Entrega la mezcla hasta `until`, de a un segundo como máximo. Lo que no llegó a tiempo queda
    /// en silencio.
    pub fn take(&mut self, until: i64) -> Vec<f32> {
        let until = until.min(self.position + i64::from(SAMPLE_RATE));
        let mut mix = vec![0.0; (until - self.position).max(0) as usize * CHANNELS];
        for track in &mut self.tracks {
            let ready = mix.len().min(track.samples.len());
            for (out, sample) in mix.iter_mut().zip(track.samples.drain(..ready)) {
                *out += sample;
            }
        }
        for sample in &mut mix {
            *sample = sample.clamp(-1.0, 1.0);
        }
        self.position = self.position.max(until);
        mix
    }

    pub fn position(&self) -> i64 {
        self.position
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(mix: &[f32]) -> Vec<f32> {
        mix.iter().step_by(CHANNELS).copied().collect()
    }

    #[test]
    fn suma_las_pistas_sin_pasarse_del_maximo() {
        let mut mixer = Mixer::new(2);
        mixer.push(0, 0, &[0.25, 0.75, 0.25, 0.75]);
        mixer.push(1, 0, &[0.5, 0.5]);
        assert_eq!(mixer.take(2), [0.75, 1.0, 0.25, 0.75]);
    }

    #[test]
    fn cada_sonido_cae_en_su_momento() {
        let mut mixer = Mixer::new(1);
        mixer.push(0, 2, &[0.5; 4]);
        assert_eq!(left(&mixer.take(5)), [0.0, 0.0, 0.5, 0.5, 0.0]);
        // Un hueco largo, como el del sistema cuando no suena nada.
        mixer.push(0, 5 + TOLERANCE, &[0.5; 2]);
        let mix = left(&mixer.take(6 + TOLERANCE));
        assert_eq!(mix.iter().position(|s| *s == 0.5), Some(TOLERANCE as usize));
    }

    #[test]
    fn un_tiempo_absurdo_no_llena_la_memoria() {
        let mut mixer = Mixer::new(1);
        for at in [i64::MAX, i64::MIN, MAX_AHEAD + 1] {
            mixer.push(0, at, &[0.5; 2]);
            assert_eq!(mixer.end(0), 0);
        }
        // Una pausa larga, como la de una compu suspendida, sale de a tramos.
        assert_eq!(mixer.take(i64::MAX).len(), SAMPLE_RATE as usize * CHANNELS);
        mixer.push(0, i64::from(SAMPLE_RATE), &[0.5; 2]);
        assert_eq!(mixer.take(i64::from(SAMPLE_RATE) + 1), [0.5; 2]);
    }

    #[test]
    fn descarta_lo_que_llega_despues_de_entregado() {
        let mut mixer = Mixer::new(1);
        assert_eq!(mixer.take(3).len(), 3 * CHANNELS);
        mixer.push(0, 1, &[0.1, 0.1, 0.2, 0.2, 0.3, 0.3]);
        assert_eq!(left(&mixer.take(4)), [0.3]);
        assert_eq!(mixer.position(), 4);
    }

    #[test]
    fn un_temblor_en_los_tiempos_no_mete_silencios() {
        let mut mixer = Mixer::new(1);
        mixer.push(0, 0, &[0.5; 200]);
        mixer.push(0, 103, &[0.5; 200]);
        mixer.push(0, 197, &[0.5; 200]);
        assert!(mixer.take(300).iter().all(|s| *s == 0.5));
    }

    #[test]
    fn corrige_cuando_el_reloj_se_corre_mucho() {
        let mut mixer = Mixer::new(1);
        let block = vec![0.5; TOLERANCE as usize * CHANNELS];
        mixer.push(0, 0, &block);
        mixer.push(0, TOLERANCE * 3, &block);
        let mix = left(&mixer.take(TOLERANCE * 4));
        assert_eq!(mix[TOLERANCE as usize], 0.0);
        assert_eq!(mix[TOLERANCE as usize * 3], 0.5);
    }
}
