/** Anotaciones sobre una captura. Son objetos, no píxeles: se pueden mover, cambiar y borrar. */
export type Point = { x: number; y: number };

export const shapes = {
  arrow: "Flecha",
  line: "Línea",
  rect: "Rectángulo",
  ellipse: "Elipse",
  block: "Resaltar un bloque",
  highlight: "Resaltador a mano",
  pen: "Dibujo a mano",
  text: "Texto",
  blur: "Difuminar",
} as const;

export type Shape = keyof typeof shapes;

/** Los puntos están en píxeles de la captura: cambiar el fondo no mueve las marcas. */
export type Mark = {
  shape: Shape;
  color: string;
  /** Posición en `weights`. En un difuminado es el nivel. */
  weight: number;
  points: Point[];
  text?: string;
  /** Opacidad del relleno, de 0 a 100. */
  fill?: number;
};

export const colors: Record<string, string> = {
  "#ff4d6d": "Rojo",
  "#ffb547": "Ámbar",
  "#ffe14d": "Amarillo",
  "#3cdc96": "Verde",
  "#4f9dff": "Azul",
  "#a77dff": "Violeta",
  "#ffffff": "Blanco",
  "#111014": "Negro",
};

export const weights = ["Muy fino", "Fino", "Medio", "Grueso", "Muy grueso"];
export const levels = ["Suave", "Medio", "Fuerte", "Muy fuerte", "Tapar"];

const STROKES = [1.2, 2.2, 3.8, 6.5, 10];
const MARKERS = [12, 18, 26, 38, 54];
const FONTS = [14, 18, 26, 38, 54];
/** Lado de los bloques del difuminado, en píxeles. El último nivel tapa todo con un color. */
const CELLS = [8, 14, 22, 36, Infinity];
const COVER = "#3a3a42";
const MARKER_OPACITY = 0.4;

/** Lo que mide una unidad: así un trazo se ve igual en una captura chica y en una enorme. */
export const unitOf = (width: number, height: number) => Math.max(width, height, 600) / 1000;

const strokeOf = (mark: Mark, unit: number) =>
  (mark.shape === "highlight" ? MARKERS : STROKES)[mark.weight] * unit;

export const fontSize = (weight: number, unit: number) => FONTS[weight] * unit;
export const LINE_HEIGHT = 1.25;
const fontOf = (mark: Mark, unit: number) =>
  `500 ${fontSize(mark.weight, unit)}px Inter, system-ui, sans-serif`;

export const isPath = (shape: Shape) => shape === "highlight" || shape === "pen";
export const isMarker = (shape: string) => shape === "highlight" || shape === "block";
export const isFillable = (shape: string) => shape === "rect" || shape === "ellipse";

/** Los trazos a mano guardan todo el recorrido; las demás formas, solo el principio y el final. */
export function extend(mark: Mark, point: Point): Mark {
  return {
    ...mark,
    points: isPath(mark.shape) ? [...mark.points, point] : [mark.points[0], point],
  };
}

export const move = (mark: Mark, dx: number, dy: number): Mark => ({
  ...mark,
  points: mark.points.map(({ x, y }) => ({ x: x + dx, y: y + dy })),
});

/** Como apretando cada vez más: el trazo empieza fino y termina grueso. */
const pressure = (t: number) => 0.45 + 0.95 * t;
const THICKEST = pressure(1);
/** En una forma cerrada engrosa y vuelve a afinar: el final tiene el ancho del principio. */
const closedPressure = (t: number) => pressure((1 - Math.cos(2 * Math.PI * t)) / 2);

function drawPressed(
  context: CanvasRenderingContext2D,
  path: Point[],
  stroke: number,
  width = pressure,
) {
  const lengths = path.map((p, i) => (i ? Math.hypot(p.x - path[i - 1].x, p.y - path[i - 1].y) : 0));
  const total = lengths.reduce((a, b) => a + b, 0) || 1;
  let done = 0;
  let before = (stroke * width(0)) / 2;
  path.forEach((point, i) => {
    done += lengths[i];
    const radius = (stroke * width(done / total)) / 2;
    // Cada tramo es una sola pieza que se ensancha, para que el borde quede liso.
    if (lengths[i] > 0) {
      const from = path[i - 1];
      const nx = (from.y - point.y) / lengths[i];
      const ny = (point.x - from.x) / lengths[i];
      context.beginPath();
      context.moveTo(from.x + nx * before, from.y + ny * before);
      context.lineTo(point.x + nx * radius, point.y + ny * radius);
      context.lineTo(point.x - nx * radius, point.y - ny * radius);
      context.lineTo(from.x - nx * before, from.y - ny * before);
      context.fill();
    }
    // Redondea las puntas y une los tramos.
    context.beginPath();
    context.arc(point.x, point.y, radius, 0, 2 * Math.PI);
    context.fill();
    before = radius;
  });
}

function arc(center: Point, rx: number, ry: number, from: number, sweep: number, steps: number) {
  return Array.from({ length: steps + 1 }, (_, i) => {
    const angle = from + (sweep * i) / steps;
    return { x: center.x + rx * Math.cos(angle), y: center.y + ry * Math.sin(angle) };
  });
}

/** Contorno de un rectángulo o una elipse, en el orden en que se dibujaría a mano. */
function outlineOf(mark: Mark, stroke: number): Point[] {
  const { x, y, width, height } = boxOf(mark.points);
  if (mark.shape === "ellipse") {
    const center = { x: x + width / 2, y: y + height / 2 };
    return arc(center, width / 2, height / 2, -0.6 * Math.PI, 2 * Math.PI, 72);
  }
  const r = Math.min(stroke * 1.5, width / 2, height / 2);
  const corner = (cx: number, cy: number, turn: number) =>
    arc({ x: cx, y: cy }, r, r, (turn * Math.PI) / 2, Math.PI / 2, 6);
  const start = { x: x + r, y };
  const path = [
    start,
    ...corner(x + width - r, y + r, 3),
    ...corner(x + width - r, y + height - r, 0),
    ...corner(x + r, y + height - r, 1),
    ...corner(x + r, y + r, 2),
    start,
  ];
  // Los lados van en tramos, para que el grosor cambie de a poco también en el medio.
  return path.flatMap((point, i) => {
    if (i === 0) return [point];
    const from = path[i - 1];
    const share = Math.hypot(point.x - from.x, point.y - from.y) / (width + height || 1);
    const pieces = Math.max(1, Math.ceil(share * 40));
    return Array.from({ length: pieces }, (_, j) => ({
      x: from.x + ((point.x - from.x) * (j + 1)) / pieces,
      y: from.y + ((point.y - from.y) * (j + 1)) / pieces,
    }));
  });
}

/** Largo de la punta de una flecha, y qué parte de él mide cada ala. */
const headOf = (stroke: number, length: number) =>
  Math.min(stroke * 3 + length * 0.04 + 4 * Math.sqrt(stroke), length);
const WING = 0.52;

/** Puntos por tramo de una flecha curva. Par, para que haya uno justo en el medio. */
const STEPS = 24;

/** Recorrido de una flecha: recto, o una curva suave que pasa por sus desvíos. */
function routeOf({ points }: Mark): Point[] {
  if (points.length < 3) return points;
  // Con la raíz de la distancia, dos desvíos muy juntos no hacen un rulo.
  const spans = points.slice(1).map((p, i) => {
    return Math.max(Math.sqrt(Math.hypot(p.x - points[i].x, p.y - points[i].y)), 0.001);
  });
  const slopesOf = (axis: "x" | "y") => {
    const steps = spans.map((span, i) => (points[i + 1][axis] - points[i][axis]) / span);
    const inner = steps.slice(1).map((step, i) => {
      return (steps[i] * spans[i + 1] + step * spans[i]) / (spans[i] + spans[i + 1]);
    });
    const last = steps.length - 1;
    return [2 * steps[0] - inner[0], ...inner, 2 * steps[last] - inner[last - 1]];
  };
  const slopes = { x: slopesOf("x"), y: slopesOf("y") };
  const at = (axis: "x" | "y", i: number, t: number) => {
    const [from, to] = [points[i][axis], points[i + 1][axis]];
    const [out, into] = [slopes[axis][i] * spans[i], slopes[axis][i + 1] * spans[i]];
    const back = 1 - t;
    return (
      from * (1 + 2 * t) * back * back +
      out * t * back * back +
      to * t * t * (3 - 2 * t) -
      into * t * t * back
    );
  };
  const curve = spans.flatMap((_, i) =>
    Array.from({ length: STEPS }, (_, j) => ({ x: at("x", i, j / STEPS), y: at("y", i, j / STEPS) })),
  );
  return [...curve, points[points.length - 1]];
}

/** La punta: cuánto mide, para dónde mira y qué parte del recorrido queda antes. */
function headAt(route: Point[], stroke: number) {
  const lengths = route.slice(1).map((p, i) => Math.hypot(p.x - route[i].x, p.y - route[i].y));
  const head = headOf(stroke, lengths.reduce((a, b) => a + b, 0));
  const tip = route[route.length - 1];
  let left = head * NECK;
  let i = lengths.length - 1;
  while (i > 0 && lengths[i] < left) left -= lengths[i--];
  const share = lengths[i] ? Math.min(left / lengths[i], 1) : 0;
  const base = {
    x: route[i + 1].x + (route[i].x - route[i + 1].x) * share,
    y: route[i + 1].y + (route[i].y - route[i + 1].y) * share,
  };
  const angle = Math.atan2(tip.y - base.y, tip.x - base.x);
  return { head, angle, body: [...route.slice(0, i + 1), base] };
}

/** Dónde se junta la punta con la línea, en partes de su largo. */
const NECK = 0.82;

function drawArrow(context: CanvasRenderingContext2D, route: Point[], stroke: number) {
  const { head, angle, body } = headAt(route, stroke);
  const [tail, neck] = [stroke * 0.25, (stroke * THICKEST) / 2];
  const border = Math.max(stroke * 0.5, 1);
  const tip = route[route.length - 1];
  const wing = head * WING;
  drawPressed(context, body, 1, (t) => 2 * (tail + (neck - tail) * t) + border);
  context.save();
  // De costado, con la punta en cero: después se gira y se lleva a su lugar.
  context.translate(tip.x, tip.y);
  context.rotate(angle);
  context.beginPath();
  context.moveTo(-head * NECK, -neck);
  context.lineTo(-head, -wing);
  context.lineTo(0, 0);
  context.lineTo(-head, wing);
  context.lineTo(-head * NECK, neck);
  context.closePath();
  context.fill();
  // Redondea las puntas.
  context.lineWidth = border;
  context.stroke();
  context.restore();
}

/** Zona de un difuminado, hacia afuera y sin salir de la captura: no queda un borde sin tapar. */
function blurArea(mark: Mark, image: ImageBitmap): Box {
  const box = boxOf(mark.points);
  const x = Math.max(0, Math.floor(box.x));
  const y = Math.max(0, Math.floor(box.y));
  return {
    x,
    y,
    width: Math.max(0, Math.min(image.width, Math.ceil(box.x + box.width)) - x),
    height: Math.max(0, Math.min(image.height, Math.ceil(box.y + box.height)) - y),
  };
}

/** Las marcas no se modifican, se reemplazan: cada una se promedia una sola vez. */
const blurred = new WeakMap<Mark, HTMLCanvasElement>();

/** La zona en bloques promediados. No es un filtro que se pueda deshacer. */
function blocksOf(mark: Mark, area: Box, unit: number, image: ImageBitmap): HTMLCanvasElement {
  const known = blurred.get(mark);
  if (known) return known;
  const cell = CELLS[mark.weight] * Math.max(1, unit / 2);
  const columns = Math.max(1, Math.round(area.width / cell));
  const rows = Math.max(1, Math.round(area.height / cell));
  let blocks: HTMLCanvasElement;
  let source: CanvasImageSource = image;
  let { x, y, width, height } = area;
  // De a mitades: achicar de un salto saltearía píxeles en vez de promediarlos.
  do {
    const [w, h] = [Math.max(columns, width >> 1), Math.max(rows, height >> 1)];
    blocks = document.createElement("canvas");
    blocks.width = w;
    blocks.height = h;
    blocks.getContext("2d")!.drawImage(source, x, y, width, height, 0, 0, w, h);
    source = blocks;
    [x, y, width, height] = [0, 0, w, h];
  } while (width > columns || height > rows);
  const context = blocks.getContext("2d")!;
  if (mark.weight === CELLS.length - 1) {
    // Un color fijo: el promedio daría una pista de lo que había.
    context.fillStyle = COVER;
    context.fillRect(0, 0, width, height);
  } else {
    // Opaco: donde la captura es transparente, lo original se vería a través.
    const pixels = context.getImageData(0, 0, width, height);
    for (let i = 3; i < pixels.data.length; i += 4) pixels.data[i] = 255;
    context.putImageData(pixels, 0, 0);
  }
  blurred.set(mark, blocks);
  return blocks;
}

/** Dibuja en orden: un difuminado tapa también las marcas que ya estaban. */
export function drawMarks(
  context: CanvasRenderingContext2D,
  marks: Mark[],
  unit: number,
  image: ImageBitmap,
  frame: Path2D,
) {
  const drawBlur = (mark: Mark, only?: Box) => {
    const area = blurArea(mark, image);
    if (!area.width || !area.height) return;
    context.save();
    // Con las esquinas redondeadas, no asoma sobre el fondo.
    context.clip(frame);
    if (only) {
      context.beginPath();
      context.rect(only.x, only.y, only.width, only.height);
      context.clip();
    }
    context.imageSmoothingQuality = "high";
    const blocks = blocksOf(mark, area, unit, image);
    context.drawImage(blocks, area.x, area.y, area.width, area.height);
    context.restore();
  };
  const blurs: Mark[] = [];
  for (const mark of marks) {
    if (mark.shape !== "blur") {
      drawMark(context, mark, unit);
      continue;
    }
    drawBlur(mark);
    // Donde se superponen gana el nivel más alto: uno suave no puede destapar a uno fuerte.
    const area = blurArea(mark, image);
    const stronger = blurs.filter(({ weight }) => weight > mark.weight);
    stronger.sort((a, b) => a.weight - b.weight).forEach((other) => drawBlur(other, area));
    blurs.push(mark);
  }
}

function drawMark(context: CanvasRenderingContext2D, mark: Mark, unit: number) {
  const [start] = mark.points;
  const end = mark.points[mark.points.length - 1];
  const stroke = strokeOf(mark, unit);
  context.save();
  context.strokeStyle = context.fillStyle = mark.color;
  context.lineWidth = stroke;
  context.lineCap = context.lineJoin = "round";
  switch (mark.shape) {
    case "blur":
      break;
    case "arrow":
      drawArrow(context, routeOf(mark), stroke);
      break;
    case "line":
      drawPressed(context, [start, end], stroke);
      break;
    case "pen":
      drawPressed(context, mark.points, stroke);
      break;
    case "rect":
    case "ellipse": {
      const outline = outlineOf(mark, stroke);
      if (mark.fill) {
        context.globalAlpha = mark.fill / 100;
        context.beginPath();
        for (const { x, y } of outline) context.lineTo(x, y);
        context.fill();
        context.globalAlpha = 1;
      }
      drawPressed(context, outline, stroke, closedPressure);
      break;
    }
    case "block": {
      const box = boxOf(mark.points);
      context.globalAlpha = MARKER_OPACITY;
      context.beginPath();
      context.roundRect(box.x, box.y, box.width, box.height, Math.min(3 * unit, box.height / 4));
      context.fill();
      break;
    }
    case "highlight":
      context.globalAlpha = MARKER_OPACITY;
      context.beginPath();
      for (const { x, y } of mark.points) context.lineTo(x, y);
      context.stroke();
      break;
    case "text":
      context.font = fontOf(mark, unit);
      context.textBaseline = "top";
      (mark.text ?? "").split("\n").forEach((line, i) => {
        // Centrado en su renglón, igual que lo muestra el campo donde se escribe.
        const top = i * LINE_HEIGHT + (LINE_HEIGHT - 1) / 2;
        context.fillText(line, start.x, start.y + top * fontSize(mark.weight, unit));
      });
  }
  context.restore();
}

export type Box = Point & { width: number; height: number };

function boxOf(points: Point[]): Box {
  const xs = points.map(({ x }) => x);
  const ys = points.map(({ y }) => y);
  // Con `reduce`: un trazo largo tiene más puntos de los que acepta `Math.min(...)`.
  const least = (values: number[]) => values.reduce((a, b) => Math.min(a, b));
  const most = (values: number[]) => values.reduce((a, b) => Math.max(a, b));
  const [x, y] = [least(xs), least(ys)];
  return { x, y, width: most(xs) - x, height: most(ys) - y };
}

/** Rectángulo que ocupa la marca, con su trazo. */
export function bounds(context: CanvasRenderingContext2D, mark: Mark, unit: number): Box {
  if (mark.shape === "text") {
    context.save();
    context.font = fontOf(mark, unit);
    const lines = (mark.text ?? "").split("\n");
    const width = lines.reduce((w, line) => Math.max(w, context.measureText(line).width), 0);
    context.restore();
    const height = lines.length * fontSize(mark.weight, unit) * LINE_HEIGHT;
    return { ...mark.points[0], width, height };
  }
  const route = mark.shape === "arrow" ? routeOf(mark) : mark.points;
  const box = boxOf(route);
  if (mark.shape === "block" || mark.shape === "blur") return box;
  const stroke = strokeOf(mark, unit);
  const margin =
    mark.shape === "arrow" ? WING * headAt(route, stroke).head : (stroke / 2) * THICKEST;
  return {
    x: box.x - margin,
    y: box.y - margin,
    width: box.width + 2 * margin,
    height: box.height + 2 * margin,
  };
}

/**
 * Tirador: `side` dice qué borde mueve, de -1 a 1. En una línea o flecha, `end` es el punto que
 * mueve; con `bend`, ese punto todavía no existe y al tirar se agrega un desvío.
 */
export type Handle = Point & { side: Point; end?: number; bend?: boolean };

/** Los del medio de cada lado solo entran si hay lugar: `room` es ese mínimo. */
export function handlesOf(mark: Mark, room: number): Handle[] {
  if (mark.shape === "text") return [];
  if (mark.shape === "arrow" || mark.shape === "line") {
    const side = { x: 0, y: 0 };
    const ends: Handle[] = mark.points.map((point, end) => ({ ...point, side, end }));
    if (mark.shape === "line") return ends;
    // Uno en el medio de cada tramo, para curvarla.
    const route = routeOf(mark);
    const bends = mark.points.slice(1).flatMap((to, i): Handle[] => {
      const from = mark.points[i];
      if (Math.hypot(to.x - from.x, to.y - from.y) < room) return [];
      const middle =
        route.length > 2
          ? route[i * STEPS + STEPS / 2]
          : { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };
      return [{ ...middle, side, end: i + 1, bend: true }];
    });
    return [...ends, ...bends];
  }
  const box = boxOf(mark.points);
  const handles: Handle[] = [];
  for (const y of [-1, 0, 1])
    for (const x of [-1, 0, 1]) {
      if (!x && !y) continue;
      if ((!x && box.width < room) || (!y && box.height < room)) continue;
      const at = { x: box.x + ((x + 1) / 2) * box.width, y: box.y + ((y + 1) / 2) * box.height };
      handles.push({ ...at, side: { x, y } });
    }
  return handles;
}

/**
 * La marca con ese tirador llevado a `to`. Un trazo a mano se estira entero. Un desvío a menos de
 * `snap` de la línea recta se quita.
 */
export function stretch(mark: Mark, { side, end, bend }: Handle, to: Point, snap = 0): Mark {
  if (end !== undefined) {
    const points = [...mark.points];
    points.splice(end, bend ? 0 : 1, to);
    const [before, after] = [points[end - 1], points[end + 1]];
    if (before && after) {
      if (distance(to, before, after) < snap) points.splice(end, 1);
    } else if (points.length > 2) {
      // Un extremo encima de un desvío: los dos en el mismo lugar harían un quiebre.
      const bend = before ?? after;
      if (Math.hypot(bend.x - to.x, bend.y - to.y) < snap) points.splice(before ? end - 1 : 1, 1);
    }
    return { ...mark, points };
  }
  const box = boxOf(mark.points);
  const from = { x: side.x < 0 ? to.x : box.x, y: side.y < 0 ? to.y : box.y };
  const until = {
    x: side.x > 0 ? to.x : box.x + box.width,
    y: side.y > 0 ? to.y : box.y + box.height,
  };
  if (!isPath(mark.shape)) return { ...mark, points: [from, until] };
  const scaled = (value: number, start: number, length: number, a: number, b: number) =>
    length ? a + ((value - start) / length) * (b - a) : value;
  return {
    ...mark,
    points: mark.points.map(({ x, y }) => ({
      x: scaled(x, box.x, box.width, from.x, until.x),
      y: scaled(y, box.y, box.height, from.y, until.y),
    })),
  };
}

const distance = (p: Point, a: Point, b: Point) => {
  const [dx, dy] = [b.x - a.x, b.y - a.y];
  const length = dx * dx + dy * dy;
  const t = length && Math.min(1, Math.max(0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / length));
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
};

/** Si `point` toca la marca. Las formas vacías se agarran del borde: adentro puede haber otra. */
export function touches(
  context: CanvasRenderingContext2D,
  mark: Mark,
  point: Point,
  unit: number,
): boolean {
  const solid = ["text", "block", "blur"].includes(mark.shape) || !!mark.fill;
  if (solid) {
    const box = bounds(context, mark, unit);
    return (
      point.x >= box.x &&
      point.y >= box.y &&
      point.x <= box.x + box.width &&
      point.y <= box.y + box.height
    );
  }
  const reach = strokeOf(mark, unit) / 2 + 8 * unit;
  let path = isFillable(mark.shape) ? outlineOf(mark, strokeOf(mark, unit)) : mark.points;
  if (mark.shape === "arrow") {
    path = routeOf(mark);
    // La punta es más ancha que la línea.
    const { head, angle } = headAt(path, strokeOf(mark, unit));
    const tip = path[path.length - 1];
    const [dx, dy] = [tip.x - point.x, tip.y - point.y];
    const back = dx * Math.cos(angle) + dy * Math.sin(angle);
    const aside = Math.abs(dy * Math.cos(angle) - dx * Math.sin(angle));
    if (back >= 0 && back <= head && aside <= Math.max(reach, back * WING)) return true;
  }
  return path.some((p, i) => distance(point, path[Math.max(i - 1, 0)], p) <= reach);
}
