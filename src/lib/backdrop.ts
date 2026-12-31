/** Fondo de una captura: qué hay detrás y cómo se apoya la imagen. */
type Fill = { label: string; stops: string[] };

/** Con un solo color, es liso. `none` deja la captura como está. */
export const fills: Record<string, Fill> = {
  none: { label: "Sin fondo", stops: [] },
  violet: { label: "Violeta", stops: ["#7127ff", "#2c2144"] },
  sunset: { label: "Atardecer", stops: ["#ffb547", "#ff4d6d"] },
  candy: { label: "Caramelo", stops: ["#a77dff", "#ff9ecb"] },
  mint: { label: "Menta", stops: ["#3cdc96", "#1c6fd6"] },
  sky: { label: "Cielo", stops: ["#8fd3ff", "#4f6bff"] },
  night: { label: "Noche", stops: ["#2c2144", "#0b0714"] },
  white: { label: "Blanco", stops: ["#ffffff"] },
  gray: { label: "Gris", stops: ["#d5d3dc"] },
  black: { label: "Negro", stops: ["#111014"] },
};

export const ratios: Record<string, { label: string; value?: number }> = {
  auto: { label: "Captura" },
  wide: { label: "16:9", value: 16 / 9 },
  square: { label: "1:1", value: 1 },
  tall: { label: "9:16", value: 9 / 16 },
};

/** Margen, esquinas y sombra van de 0 a 100. */
export type Backdrop = {
  fill: string;
  ratio: string;
  padding: number;
  radius: number;
  shadow: number;
};

const STORAGE = "backdrop";
const usual: Backdrop = { fill: "violet", ratio: "auto", padding: 40, radius: 30, shadow: 50 };

export function loadBackdrop(): Backdrop {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE) ?? "{}");
    const amount = (name: "padding" | "radius" | "shadow") =>
      saved[name] >= 0 && saved[name] <= 100 ? Number(saved[name]) : usual[name];
    return {
      fill: Object.hasOwn(fills, saved.fill) ? saved.fill : usual.fill,
      ratio: Object.hasOwn(ratios, saved.ratio) ? saved.ratio : usual.ratio,
      padding: amount("padding"),
      radius: amount("radius"),
      shadow: amount("shadow"),
    };
  } catch {
    return { ...usual };
  }
}

export const saveBackdrop = (backdrop: Backdrop) =>
  localStorage.setItem(STORAGE, JSON.stringify(backdrop));

/** Medidas finales y lugar de la captura, en píxeles. Nunca achica ni recorta la captura. */
export function layout(width: number, height: number, { fill, ratio, padding }: Backdrop) {
  if (fill === "none") return { width, height, x: 0, y: 0 };
  const margin = Math.round((padding / 100) * 0.2 * Math.max(width, height));
  let outWidth = width + 2 * margin;
  let outHeight = height + 2 * margin;
  const wanted = ratios[ratio].value;
  if (wanted) {
    if (outWidth / outHeight < wanted) outWidth = Math.round(outHeight * wanted);
    else outHeight = Math.round(outWidth / wanted);
  }
  return {
    width: outWidth,
    height: outHeight,
    x: Math.round((outWidth - width) / 2),
    y: Math.round((outHeight - height) / 2),
  };
}

export function draw(canvas: HTMLCanvasElement, image: ImageBitmap, backdrop: Backdrop) {
  const place = layout(image.width, image.height, backdrop);
  canvas.width = place.width;
  canvas.height = place.height;
  const context = canvas.getContext("2d")!;
  const { stops } = fills[backdrop.fill];
  if (stops.length === 0) {
    context.drawImage(image, 0, 0);
    return;
  }
  const gradient = context.createLinearGradient(0, 0, place.width, place.height);
  stops.forEach((color, i) => gradient.addColorStop(i / Math.max(stops.length - 1, 1), color));
  context.fillStyle = gradient;
  context.fillRect(0, 0, place.width, place.height);

  const short = Math.min(image.width, image.height);
  const radius = (backdrop.radius / 100) * 0.1 * short;
  const shape = new Path2D();
  shape.roundRect(place.x, place.y, image.width, image.height, radius);
  if (backdrop.shadow > 0) {
    context.save();
    context.shadowColor = `rgb(0 0 0 / ${backdrop.shadow * 0.7}%)`;
    context.shadowBlur = short * 0.08;
    context.shadowOffsetY = short * 0.025;
    context.fillStyle = gradient;
    context.fill(shape);
    context.restore();
  }
  context.save();
  context.clip(shape);
  context.drawImage(image, place.x, place.y);
  context.restore();
}
