/** Qué se ve en cada cuadro. Funciones puras: las usan la página y el analizador. */
export const FPS = 30;
export const CUT = [637, 751]; // cuadros que se sacan; ninguno es clave
export const outTotal = (total) => total - (CUT[1] - CUT[0]);
export const source = (k) => (k < CUT[0] ? k : k + CUT[1] - CUT[0]);

const ramp = (t, a, b) => { const x = Math.min(1, Math.max(0, (t - a) / (b - a))); return x * x * (3 - 2 * x); };
export const FOCUS = [0.5, 0.56];
export function look(k, total) {
  const t = (source(k) / FPS) % 60;
  return {
    zoom: 1 + 0.8 * (ramp(t, 5, 6.5) - ramp(t, 14, 15.5) + ramp(t, 30, 31.5) - ramp(t, 44, 45.5)),
    label: ramp(t, 1, 1.5) - ramp(t, 18, 18.5),
    light: Math.min(1, (k + 1) / 15, (outTotal(total) - k) / 15),
  };
}

/** Círculo de la cámara, en fracciones del alto. */
export const CAMERA = { x: 0.9 * 16 / 9, y: 0.83, r: 0.13 };
/** De un punto de la fuente (0 a 1) a uno del cuadro compuesto (0 a 1). */
const place = {
  screen: (u, v, { zoom }) => [FOCUS[0] + (u - FOCUS[0]) * zoom, FOCUS[1] + (v - FOCUS[1]) * zoom],
  camera: (u, v) => [(CAMERA.x + (u - 0.5) * (16 / 9) * 2 * CAMERA.r) * 9 / 16, CAMERA.y + (v - 0.5) * 2 * CAMERA.r],
};
const spots = { // primera celda, paso, alturas de las dos filas, altura de los colores
  screen: { u: 0.34, w: 0.32, rows: [0.455, 0.485], patch: 0.56 },
  camera: { u: 0.35, w: 0.3, rows: [0.42, 0.46], patch: 0.56 },
};
export const PATCHES = [[255, 255, 255], [0, 0, 0], [128, 128, 128], [200, 40, 40], [40, 160, 60], [40, 70, 200], [230, 180, 40], [214, 160, 130]];
export const patchAt = (who, i, l) => place[who](spots[who].u + spots[who].w * (i + 0.5) / 8, spots[who].patch, l);
/** Lee el número de cuadro con `light(x, y)`. Devuelve -1 si algún bit no se entiende. */
export function readId(who, l, light) {
  const { u, w, rows } = spots[who];
  let id = 0;
  for (let i = 0; i < 16; i++) {
    const [a, b] = rows.map((v) => light(...place[who](u + w * (i + 0.5) / 16, v, l)));
    if (Math.abs(a - b) < 6) return -1;
    if (a > b) id |= 1 << i;
  }
  return id;
}

/** Los 30 instantes de la comparación, elegidos antes de medir: parejos, más fundidos y bordes del corte. */
export const instants = (total) => {
  const n = outTotal(total);
  return [...Array.from({ length: 26 }, (_, i) => Math.floor((i + 0.5) * n / 26)), 7, CUT[0] - 1, CUT[0], n - 8].sort((a, b) => a - b);
};

/** El filtro `film` de src/lib/lut.ts, calculado con 33 pasos. */
const clamp = (v) => Math.min(1, Math.max(0, v)), mix = (a, b, t) => a + (b - a) * t;
export function film(color) {
  const light = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
  const [r, g, b] = color.map((v) => mix(light, v, 1.08)).map((v) => mix(v, v * v * (3 - 2 * v), 0.45));
  return [r + mix(-0.04, 0.05, light), g + mix(0.01, 0.012, light), b + mix(0.055, -0.045, light)].map(clamp);
}
export function filmLut(size = 33) {
  const data = new Uint8Array(size ** 3 * 3);
  let i = 0;
  for (let b = 0; b < size; b++) for (let g = 0; g < size; g++) for (let r = 0; r < size; r++)
    for (const v of film([r, g, b].map((x) => x / (size - 1)))) data[i++] = Math.round(v * 255);
  return { size, data };
}
