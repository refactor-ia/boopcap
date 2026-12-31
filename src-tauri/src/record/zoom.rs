//! Decide a dónde y cuándo se acerca el video según los clics. Son solo cuentas.

/// Cuánto se agranda la imagen.
const ZOOM: f64 = 1.8;

/// Todo en segundos. Empieza antes del clic, para llegar a tiempo a lo que pasa después.
const LEAD: f64 = 0.3;
const MOVE_IN: f64 = 0.5;
const HOLD: f64 = 1.5;
const MOVE_OUT: f64 = 0.6;

/// Tramos rectos con los que se imita cada movimiento suave.
const STEPS: u32 = 12;

/// Un clic en el video: cuándo, en segundos, y dónde, en píxeles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    pub time: f64,
    pub x: f64,
    pub y: f64,
}

/// Cuánto se agranda la imagen y dónde queda su esquina, en píxeles del video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

const FULL: View = View {
    scale: 1.0,
    x: 0.0,
    y: 0.0,
};

impl View {
    /// La imagen agrandada con ese punto lo más al centro que se pueda sin mostrar más allá del borde.
    fn around(click: &Click, size: (f64, f64)) -> Self {
        let corner = |at: f64, side: f64| (side / 2.0 - at * ZOOM).clamp(side - side * ZOOM, 0.0);
        Self {
            scale: ZOOM,
            x: corner(click.x, size.0),
            y: corner(click.y, size.1),
        }
    }

    /// La vista a esa parte del camino, de 0 a 1.
    fn towards(self, to: Self, done: f64) -> Self {
        let mix = |from: f64, to: f64| from * (1.0 - done) + to * done;
        Self {
            scale: mix(self.scale, to.scale),
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
        }
    }
}

/// Un cambio parejo de una vista a otra, en segundos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    pub start: f64,
    pub end: f64,
    pub from: View,
    pub to: View,
}

/// Lo que se graba de la pantalla, en las unidades del mouse, y lo que mide en el video.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub video: (f64, f64),
}

impl Area {
    /// El píxel del video, o `None` si está afuera de lo que se graba.
    pub fn locate(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (across, down) = ((x - self.x) / self.width, (y - self.y) / self.height);
        let inside = (0.0..1.0).contains(&across) && (0.0..1.0).contains(&down);
        inside.then_some((across * self.video.0, down * self.video.1))
    }
}

/// En orden y sin encimarse. Entre uno y otro la vista queda quieta.
pub fn ramps(clicks: &[Click], size: (f64, f64), duration: f64) -> Vec<Ramp> {
    let mut ramps = Vec::new();
    let mut view = FULL;
    // Cuándo termina el último movimiento.
    let mut free = 0.0_f64;
    let mut go = |to: View, start: f64, length: f64| {
        let from = std::mem::replace(&mut view, to);
        if from != to {
            ramps.extend(steps(from, to, start, length));
        }
    };
    for (n, click) in clicks.iter().enumerate() {
        let start = free.max(click.time - LEAD);
        let next = clicks.get(n + 1).map(|next| next.time - LEAD);
        // Con clics muy seguidos va directo al último: si no, se atrasaría cada vez más.
        if next.is_some_and(|next| next <= start) {
            continue;
        }
        go(View::around(click, size), start, MOVE_IN);
        free = start + MOVE_IN;
        // Si no llega a alejarse antes del próximo clic, se queda acercado.
        let leave = free.max(click.time + HOLD);
        if next.is_none_or(|next| next > leave + MOVE_OUT) {
            go(FULL, leave, MOVE_OUT);
            free = leave + MOVE_OUT;
        }
    }
    ramps.retain(|ramp| ramp.end <= duration);
    ramps
}

/// Los tramos de un movimiento que arranca y termina despacio.
fn steps(from: View, to: View, start: f64, length: f64) -> impl Iterator<Item = Ramp> {
    let at = |step: u32| f64::from(step) / f64::from(STEPS);
    let eased = move |step: u32| from.towards(to, at(step).powi(2) * (3.0 - 2.0 * at(step)));
    (0..STEPS).map(move |step| Ramp {
        start: start + length * at(step),
        end: start + length * at(step + 1),
        from: eased(step),
        to: eased(step + 1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (1280.0, 720.0);

    fn click(time: f64, x: f64, y: f64) -> Click {
        Click { time, x, y }
    }

    /// Lo que se ve en ese momento. De paso revisa que los tramos estén en orden, dentro del video
    /// y sin mostrar nada más allá del borde.
    fn view(ramps: &[Ramp], time: f64, duration: f64) -> View {
        let mut view = FULL;
        let mut last = 0.0;
        for ramp in ramps {
            assert!(last <= ramp.start && ramp.start < ramp.end && ramp.end <= duration);
            assert_eq!(ramp.from, view, "no hay saltos");
            for View { scale, x, y } in [ramp.from, ramp.to] {
                let far = |side: f64| side - side * scale - 1e-6;
                assert!(x <= 0.0 && x >= far(SIZE.0) && y <= 0.0 && y >= far(SIZE.1));
            }
            (view, last) = (ramp.to, ramp.end);
        }
        let current = ramps.iter().rev().find(|ramp| ramp.start <= time);
        current.map_or(FULL, |ramp| {
            let done = ((time - ramp.start) / (ramp.end - ramp.start)).min(1.0);
            ramp.from.towards(ramp.to, done)
        })
    }

    fn close(value: f64, expected: f64) -> bool {
        (value - expected).abs() < 1e-6
    }

    #[test]
    fn sin_clics_no_se_mueve() {
        assert_eq!(ramps(&[], SIZE, 10.0), []);
    }

    #[test]
    fn se_acerca_al_clic_y_despues_se_aleja() {
        let ramps = ramps(&[click(3.0, 640.0, 360.0)], SIZE, 10.0);
        let at = |time| view(&ramps, time, 10.0);
        assert_eq!(at(2.69), FULL);
        for time in [3.21, 4.49] {
            assert!(close(at(time).scale, ZOOM));
            // El clic queda en el centro.
            assert!(close(640.0 * ZOOM + at(time).x, 640.0));
            assert!(close(360.0 * ZOOM + at(time).y, 360.0));
        }
        assert!(close(at(5.11).scale, 1.0));
    }

    #[test]
    fn el_acercamiento_es_suave() {
        let ramps = ramps(&[click(3.0, 640.0, 360.0)], SIZE, 10.0);
        let scale = |time| view(&ramps, time, 10.0).scale - 1.0;
        let zoom = ZOOM - 1.0;
        // Arranca y termina despacio, y a la mitad del tiempo va por la mitad.
        assert!(scale(2.75) < zoom * 0.05);
        assert!(close(scale(2.95), zoom * 0.5));
        assert!(scale(3.15) > zoom * 0.95);
    }

    #[test]
    fn un_clic_en_la_esquina_no_muestra_mas_alla_del_borde() {
        for (x, y, corner) in [
            (0.0, 0.0, (0.0, 0.0)),
            (
                1280.0,
                720.0,
                (1280.0 - 1280.0 * ZOOM, 720.0 - 720.0 * ZOOM),
            ),
        ] {
            let ramps = ramps(&[click(3.0, x, y)], SIZE, 10.0);
            let at = view(&ramps, 4.0, 10.0);
            assert!(close(at.x, corner.0) && close(at.y, corner.1));
        }
    }

    #[test]
    fn dos_clics_seguidos_no_se_alejan_en_el_medio() {
        // El segundo llega cuando ya se estaría alejando.
        let ramps = ramps(
            &[click(3.0, 400.0, 360.0), click(5.0, 800.0, 360.0)],
            SIZE,
            12.0,
        );
        let at = |time| view(&ramps, time, 12.0);
        for tenth in 33..=64 {
            assert!(close(at(f64::from(tenth) / 10.0).scale, ZOOM));
        }
        assert!(close(400.0 * ZOOM + at(4.0).x, 640.0));
        assert!(close(800.0 * ZOOM + at(5.3).x, 640.0));
        assert!(close(at(7.2).scale, 1.0));
    }

    #[test]
    fn dos_clics_lejanos_se_alejan_en_el_medio() {
        let ramps = ramps(
            &[click(2.0, 400.0, 360.0), click(7.0, 800.0, 360.0)],
            SIZE,
            12.0,
        );
        let at = |time| view(&ramps, time, 12.0);
        assert!(close(at(3.0).scale, ZOOM));
        assert!(close(at(5.0).scale, 1.0));
        assert!(close(at(8.0).scale, ZOOM));
        assert!(close(at(9.5).scale, 1.0));
    }

    #[test]
    fn muchos_clics_seguidos_no_se_atrasan() {
        let clicks: Vec<_> = (0..20)
            .map(|n| click(2.0 + f64::from(n) * 0.1, 400.0 + f64::from(n) * 20.0, 360.0))
            .collect();
        let ramps = ramps(&clicks, SIZE, 12.0);
        // El último es a los 3,9 s, en x = 780.
        assert!(close(780.0 * ZOOM + view(&ramps, 4.7, 12.0).x, 640.0));
        assert!(close(view(&ramps, 6.1, 12.0).scale, 1.0));
    }

    #[test]
    fn un_clic_cerca_de_los_extremos_no_se_sale_del_video() {
        let first = ramps(&[click(0.1, 640.0, 360.0)], SIZE, 10.0);
        assert!(close(view(&first, 0.5, 10.0).scale, ZOOM));
        let last = ramps(&[click(9.9, 640.0, 360.0)], SIZE, 10.0);
        assert!(view(&last, 10.0, 10.0).scale > 1.0);
        assert_eq!(ramps(&[click(10.4, 640.0, 360.0)], SIZE, 10.0), []);
    }

    #[test]
    fn ubica_el_mouse_en_el_video() {
        // Una zona de 800 × 400 en una pantalla a la izquierda de la principal, reducida a la mitad.
        let area = Area {
            x: -1000.0,
            y: 100.0,
            width: 800.0,
            height: 400.0,
            video: (400.0, 200.0),
        };
        assert_eq!(area.locate(-1000.0, 100.0), Some((0.0, 0.0)));
        assert_eq!(area.locate(-600.0, 200.0), Some((200.0, 50.0)));
        for (x, y) in [
            (-1001.0, 200.0),
            (-200.0, 200.0),
            (-600.0, 99.0),
            (-600.0, 500.0),
        ] {
            assert_eq!(area.locate(x, y), None);
        }
    }
}
