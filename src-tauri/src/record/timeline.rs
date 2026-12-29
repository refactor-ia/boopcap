//! Convierte el reloj del sistema en el tiempo del video, que no avanza durante las pausas.

use std::ops::Range;

use super::mixer::SAMPLE_RATE;

pub struct Timeline {
    /// Unidades por segundo del reloj.
    rate: i64,
    /// Comienzo y fin de cada pausa. La que está en curso termina en `i64::MAX`.
    pauses: Vec<(i64, i64)>,
}

impl Timeline {
    pub fn new(rate: i64) -> Self {
        Self {
            rate,
            pauses: Vec::new(),
        }
    }

    pub fn is_paused(&self) -> bool {
        self.pauses.last().is_some_and(|(_, end)| *end == i64::MAX)
    }

    pub fn pause(&mut self, now: i64) {
        if !self.is_paused() {
            // Dos relojes apenas corridos no pueden encimar dos pausas.
            let start = self.pauses.last().map_or(now, |(_, end)| now.max(*end));
            self.pauses.push((start, i64::MAX));
        }
    }

    pub fn resume(&mut self, now: i64) {
        if let Some((start, end)) = self.pauses.last_mut()
            && *end == i64::MAX
        {
            *end = now.max(*start);
        }
    }

    /// Qué momento del video corresponde a `time`. Durante una pausa es siempre el de su comienzo.
    pub fn at(&self, time: i64) -> i64 {
        let paused: i64 = self
            .pauses
            .iter()
            .map(|(start, end)| (time.min(*end) - start).max(0))
            .sum();
        time - paused
    }

    /// Los tramos de un sonido de `count` muestras que quedan fuera de las pausas, cada uno con su
    /// momento en el video.
    pub fn pieces(&self, time: i64, count: usize) -> Vec<(i64, Range<usize>)> {
        let rate = i128::from(self.rate);
        let samples = i128::from(SAMPLE_RATE);
        let index = |moment: i64| {
            let index = (i128::from(moment) - i128::from(time)) * samples / rate;
            index.clamp(0, count as i128) as usize
        };
        let mut pieces = Vec::new();
        let mut add = |range: Range<usize>| {
            if !range.is_empty() {
                let offset = (range.start as i128 * rate / samples) as i64;
                pieces.push((self.at(time + offset), range));
            }
        };
        let mut from = 0;
        for (start, end) in &self.pauses {
            add(from..index(*start));
            from = from.max(index(*end));
        }
        add(from..count);
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: i64 = SAMPLE_RATE as i64;

    #[test]
    fn el_video_no_avanza_durante_las_pausas() {
        let mut timeline = Timeline::new(RATE);
        assert_eq!(timeline.at(150), 150);
        timeline.pause(100);
        assert_eq!((timeline.at(90), timeline.at(150)), (90, 100));
        timeline.resume(200);
        timeline.pause(250);
        timeline.resume(300);
        assert_eq!((timeline.at(210), timeline.at(280)), (110, 150));
        assert_eq!(timeline.at(310), 160);
    }

    #[test]
    fn pausar_o_reanudar_dos_veces_no_cambia_nada() {
        let mut timeline = Timeline::new(RATE);
        timeline.resume(50);
        timeline.pause(100);
        timeline.pause(150);
        assert!(timeline.is_paused());
        timeline.resume(200);
        timeline.resume(300);
        assert!(!timeline.is_paused());
        assert_eq!(timeline.at(400), 300);
    }

    #[test]
    fn el_sonido_de_la_pausa_no_entra() {
        let mut timeline = Timeline::new(RATE);
        assert_eq!(timeline.pieces(0, 10), [(0, 0..10)]);
        timeline.pause(100);
        // Llega tarde, pero sonó antes de la pausa.
        assert_eq!(timeline.pieces(80, 10), [(80, 0..10)]);
        assert_eq!(timeline.pieces(95, 10), [(95, 0..5)]);
        assert_eq!(timeline.pieces(120, 10), []);
        timeline.resume(200);
        assert_eq!(timeline.pieces(195, 10), [(100, 5..10)]);
        // Una pausa entera adentro del mismo sonido.
        assert_eq!(timeline.pieces(90, 120), [(90, 0..10), (100, 110..120)]);
    }

    #[test]
    fn respeta_la_unidad_del_reloj() {
        // Windows cuenta de a 100 ns.
        let mut timeline = Timeline::new(10_000_000);
        timeline.pause(5_000_000);
        timeline.resume(7_500_000);
        let half = SAMPLE_RATE as usize / 2;
        assert_eq!(
            timeline.pieces(0, 2 * half),
            [(0, 0..half), (5_000_000, half + half / 2..2 * half)]
        );
    }
}
