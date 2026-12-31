/** Fondos con dibujo, en tonos oscuros. Se pintan acá: no hay imágenes que descargar ni licenciar. */
type Context = CanvasRenderingContext2D;
type Paint = (context: Context, width: number, height: number) => void;

function base(context: Context, width: number, height: number, ...stops: string[]) {
  const gradient = context.createLinearGradient(0, 0, 0, height);
  stops.forEach((color, i) => gradient.addColorStop(i / Math.max(stops.length - 1, 1), color));
  context.fillStyle = gradient;
  context.fillRect(0, 0, width, height);
}

/** Mancha de luz. El centro va de 0 a 1 y el radio es parte del lado mayor. */
function glow(
  context: Context,
  width: number,
  height: number,
  [x, y, radius]: [number, number, number],
  color: string,
  opacity: number,
) {
  const r = radius * Math.max(width, height);
  const gradient = context.createRadialGradient(x * width, y * height, 0, x * width, y * height, r);
  // El mismo color transparente: hacia `transparent` a secas se ensucia de gris.
  const alpha = (value: number) =>
    color + Math.round(value * 255).toString(16).padStart(2, "0");
  gradient.addColorStop(0, alpha(opacity));
  gradient.addColorStop(0.5, alpha(opacity * 0.35));
  gradient.addColorStop(1, alpha(0));
  context.fillStyle = gradient;
  context.fillRect(0, 0, width, height);
}

/** Siempre los mismos números: el fondo no puede cambiar en cada redibujo. */
function randoms(seed: number) {
  let state = seed;
  return () => {
    state = (state * 16807) % 2147483647;
    return state / 2147483647;
  };
}

function stars(context: Context, width: number, height: number, count: number, until = 1) {
  const random = randoms(7);
  const size = Math.max(width, height) / 1600;
  for (let i = 0; i < count; i++) {
    context.fillStyle = `rgb(255 255 255 / ${20 + random() * 60}%)`;
    context.beginPath();
    context.arc(
      random() * width,
      random() * height * until,
      size * (0.4 + random()),
      0,
      2 * Math.PI,
    );
    context.fill();
  }
}

/** Lomas que se superponen, de la más lejana a la más cercana. */
function hills(context: Context, width: number, height: number, from: number, layers: string[]) {
  layers.forEach((color, i) => {
    const top = height * (from + ((1 - from) * i) / layers.length);
    const swing = height * 0.07;
    context.fillStyle = color;
    context.beginPath();
    context.moveTo(0, height);
    for (let step = 0; step <= 60; step++) {
      const t = step / 60;
      const wave = Math.sin(t * (4 + i * 1.3) + i * 2.1) + 0.5 * Math.sin(t * 9 + i * 4.7);
      context.lineTo(t * width, top + wave * swing);
    }
    context.lineTo(width, height);
    context.fill();
  });
}

export const wallpapers: Record<string, { label: string; paint: Paint }> = {
  aurora: {
    label: "Aurora",
    paint(c, w, h) {
      base(c, w, h, "#050a18", "#0a1626");
      glow(c, w, h, [0.2, 0.15, 0.55], "#1fbf8f", 0.55);
      glow(c, w, h, [0.75, 0.05, 0.6], "#5b3df5", 0.6);
      glow(c, w, h, [0.5, 0.95, 0.5], "#0e5a7a", 0.5);
      stars(c, w, h, 70, 0.6);
    },
  },
  nebula: {
    label: "Nebulosa",
    paint(c, w, h) {
      base(c, w, h, "#0a0514", "#12071f");
      glow(c, w, h, [0.3, 0.6, 0.5], "#7127ff", 0.6);
      glow(c, w, h, [0.72, 0.35, 0.42], "#d12f8a", 0.5);
      glow(c, w, h, [0.9, 0.95, 0.4], "#2347c9", 0.5);
      stars(c, w, h, 170);
    },
  },
  night: {
    label: "Noche en la sierra",
    paint(c, w, h) {
      base(c, w, h, "#070b1c", "#1a2348", "#3a3566");
      stars(c, w, h, 110, 0.5);
      glow(c, w, h, [0.78, 0.22, 0.18], "#dfe6ff", 0.45);
      hills(c, w, h, 0.6, ["#232a55", "#171d3f", "#0d1228", "#070a18"]);
    },
  },
  forest: {
    label: "Bosque",
    paint(c, w, h) {
      base(c, w, h, "#07130f", "#143026", "#2b5a45");
      glow(c, w, h, [0.25, 0.3, 0.45], "#8fe0b0", 0.25);
      hills(c, w, h, 0.45, ["#1f4a38", "#16382a", "#0e261d", "#081711"]);
    },
  },
  dunes: {
    label: "Dunas",
    paint(c, w, h) {
      base(c, w, h, "#1a0f1e", "#4a1f33", "#8a3b35");
      glow(c, w, h, [0.7, 0.42, 0.35], "#ffb06a", 0.45);
      hills(c, w, h, 0.5, ["#5e2a34", "#43202c", "#2a1521", "#170b14"]);
    },
  },
  embers: {
    label: "Brasas",
    paint(c, w, h) {
      base(c, w, h, "#0d0707", "#170a0a");
      glow(c, w, h, [0.15, 0.95, 0.6], "#ff5a26", 0.55);
      glow(c, w, h, [0.8, 1, 0.5], "#c4202f", 0.55);
      glow(c, w, h, [0.6, 0.1, 0.45], "#5a1a4a", 0.5);
    },
  },
  deep: {
    label: "Mar profundo",
    paint(c, w, h) {
      base(c, w, h, "#0b3a5c", "#072338", "#030d18");
      glow(c, w, h, [0.5, -0.1, 0.6], "#3fb7e8", 0.5);
      // Rayos de luz que entran desde arriba.
      for (const [x, spread] of [
        [0.3, 0.1],
        [0.48, 0.16],
        [0.7, 0.09],
      ]) {
        const light = c.createLinearGradient(0, 0, 0, h * 0.85);
        light.addColorStop(0, "#9fe4ff30");
        light.addColorStop(1, "#9fe4ff00");
        c.fillStyle = light;
        c.beginPath();
        c.moveTo(x * w, 0);
        c.lineTo((x + 0.04) * w, 0);
        c.lineTo((x + spread) * w, h);
        c.lineTo((x - spread) * w, h);
        c.fill();
      }
    },
  },
  waves: {
    label: "Olas",
    paint(c, w, h) {
      base(c, w, h, "#150c2e", "#0b0714");
      hills(c, w, h, 0.15, ["#22124d", "#321a70", "#4a23a6", "#5e2bd1", "#3a1c84", "#1c0f42"]);
    },
  },
  grid: {
    label: "Cuadrícula",
    paint(c, w, h) {
      base(c, w, h, "#0c0a14", "#0c0a14");
      const step = Math.max(w, h) / 28;
      c.strokeStyle = "#ffffff14";
      c.lineWidth = Math.max(1, step / 40);
      c.beginPath();
      for (let x = step / 2; x < w; x += step) {
        c.moveTo(x, 0);
        c.lineTo(x, h);
      }
      for (let y = step / 2; y < h; y += step) {
        c.moveTo(0, y);
        c.lineTo(w, y);
      }
      c.stroke();
      glow(c, w, h, [0.5, 0, 0.55], "#7127ff", 0.45);
    },
  },
  graphite: {
    label: "Grafito",
    paint(c, w, h) {
      base(c, w, h, "#26262c", "#121216");
      // Franjas en diagonal, apenas visibles.
      const step = Math.max(w, h) / 7;
      for (let i = -7; i < 14; i += 2) {
        c.fillStyle = "#ffffff08";
        c.beginPath();
        c.moveTo(i * step, 0);
        c.lineTo((i + 1) * step, 0);
        c.lineTo((i + 1) * step + h * 0.6, h);
        c.lineTo(i * step + h * 0.6, h);
        c.fill();
      }
      glow(c, w, h, [0.2, 0, 0.5], "#8b8ba0", 0.25);
    },
  },
};
