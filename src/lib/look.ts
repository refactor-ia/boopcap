/** Estilo de la cámara. Los valores son los que entiende `camera.rs`. */
export const options = {
  shape: { circle: "Círculo", square: "Cuadrado", wide: "Horizontal, 16:9", tall: "Vertical, 9:16" },
  size: { small: "Chica", medium: "Mediana", large: "Grande" },
  halo: { none: "Sin halo", border: "Borde", glow: "Brillo" },
  color: { violet: "Violeta", amber: "Ámbar", green: "Verde", white: "Blanco" },
  filter: {
    none: "Sin filtro",
    warm: "Cálido",
    cool: "Frío",
    film: "Cine",
    vintage: "Gastado",
    vivid: "Vívido",
    mono: "Blanco y negro",
    custom: "Mi LUT…",
  },
} as const;

type Options = typeof options;
export type Look = { -readonly [K in keyof Options]: keyof Options[K] };

export const colors: Record<Look["color"], string> = {
  violet: "var(--video-accent)",
  amber: "var(--accent-spark)",
  green: "var(--video-signal-ok)",
  white: "var(--text)",
};

const KEY = "camera-look";
const usual: Look = {
  shape: "circle",
  size: "medium",
  halo: "none",
  color: "violet",
  filter: "none",
};

export function loadLook(): Look {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    // Un valor que ya no existe vuelve al de siempre.
    const valid = Object.entries(saved).filter(
      ([key, value]) => Object.hasOwn(options, key) &&
        Object.hasOwn(options[key as keyof Options], String(value)),
    );
    return { ...usual, ...Object.fromEntries(valid) };
  } catch {
    return { ...usual };
  }
}

export function saveLook(look: Look) {
  localStorage.setItem(KEY, JSON.stringify(look));
}
