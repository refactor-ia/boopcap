/** Anotaciones sobre una captura. Son objetos, no píxeles: se pueden mover, cambiar y borrar. */
export type Point = { x: number; y: number };

export const shapes = {
  arrow: "Flecha",
  line: "Línea",
  rect: "Rectángulo",
  ellipse: "Elipse",
  highlight: "Resaltador",
  pen: "Dibujo a mano",
  text: "Texto",
} as const;

export type Shape = keyof typeof shapes;

/** Los puntos están en píxeles de la captura: cambiar el fondo no mueve las marcas. */
export type Mark = {
  shape: Shape;
  color: string;
  weight: number;
  points: Point[];
  text?: string;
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

export const weights = ["Fino", "Medio", "Grueso"];

/** Lo que mide una unidad: así un trazo se ve igual en una captura chica y en una enorme. */
export const unitOf = (width: number, height: number) => Math.max(width, height, 600) / 1000;

const strokeOf = (mark: Mark, unit: number) =>
  [3, 6, 10][mark.weight] * unit * (mark.shape === "highlight" ? 4 : 1);

export const fontSize = (weight: number, unit: number) => [18, 28, 44][weight] * unit;
export const LINE_HEIGHT = 1.25;
const fontOf = (mark: Mark, unit: number) =>
  `500 ${fontSize(mark.weight, unit)}px Inter, system-ui, sans-serif`;

const isPath = (shape: Shape) => shape === "highlight" || shape === "pen";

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

export function drawMark(context: CanvasRenderingContext2D, mark: Mark, unit: number) {
  const [start] = mark.points;
  const end = mark.points[mark.points.length - 1];
  const stroke = strokeOf(mark, unit);
  context.save();
  context.strokeStyle = context.fillStyle = mark.color;
  context.lineWidth = stroke;
  context.lineCap = context.lineJoin = "round";
  context.beginPath();
  switch (mark.shape) {
    case "arrow": {
      const length = Math.hypot(end.x - start.x, end.y - start.y);
      const angle = Math.atan2(end.y - start.y, end.x - start.x);
      const head = Math.min(stroke * 4, length);
      const corner = (side: number) => ({
        x: end.x - head * Math.cos(angle + side * 0.5),
        y: end.y - head * Math.sin(angle + side * 0.5),
      });
      // La línea termina adentro de la punta, para que no asome del otro lado.
      context.moveTo(start.x, start.y);
      context.lineTo(end.x - head * 0.7 * Math.cos(angle), end.y - head * 0.7 * Math.sin(angle));
      context.stroke();
      const [left, right] = [corner(1), corner(-1)];
      context.beginPath();
      context.moveTo(end.x, end.y);
      context.lineTo(left.x, left.y);
      context.lineTo(right.x, right.y);
      context.closePath();
      context.fill();
      break;
    }
    case "rect": {
      const box = boxOf(mark.points);
      context.roundRect(box.x, box.y, box.width, box.height, Math.min(stroke, box.width / 2));
      context.stroke();
      break;
    }
    case "ellipse": {
      const { x, y, width, height } = boxOf(mark.points);
      context.ellipse(x + width / 2, y + height / 2, width / 2, height / 2, 0, 0, 2 * Math.PI);
      context.stroke();
      break;
    }
    case "text": {
      context.font = fontOf(mark, unit);
      context.textBaseline = "top";
      (mark.text ?? "").split("\n").forEach((line, i) => {
        // Centrado en su renglón, igual que lo muestra el campo donde se escribe.
        const top = i * LINE_HEIGHT + (LINE_HEIGHT - 1) / 2;
        context.fillText(line, start.x, start.y + top * fontSize(mark.weight, unit));
      });
      break;
    }
    default:
      if (mark.shape === "highlight") context.globalAlpha = 0.4;
      context.moveTo(start.x, start.y);
      for (const { x, y } of mark.points) context.lineTo(x, y);
      context.stroke();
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
  const box = boxOf(mark.points);
  const margin = (strokeOf(mark, unit) / 2) * (mark.shape === "arrow" ? 3 : 1);
  return {
    x: box.x - margin,
    y: box.y - margin,
    width: box.width + 2 * margin,
    height: box.height + 2 * margin,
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
  const reach = strokeOf(mark, unit) / 2 + 8 * unit;
  if (mark.shape === "text") {
    const box = bounds(context, mark, unit);
    return (
      point.x >= box.x &&
      point.y >= box.y &&
      point.x <= box.x + box.width &&
      point.y <= box.y + box.height
    );
  }
  let path = mark.points;
  if (mark.shape === "rect" || mark.shape === "ellipse") {
    const { x, y, width, height } = boxOf(mark.points);
    const at = (h: number, v: number) => ({ x: x + h * width, y: y + v * height });
    path =
      mark.shape === "rect"
        ? [at(0, 0), at(1, 0), at(1, 1), at(0, 1), at(0, 0)]
        : Array.from({ length: 49 }, (_, i) =>
            at(0.5 + Math.cos((i * Math.PI) / 24) / 2, 0.5 + Math.sin((i * Math.PI) / 24) / 2),
          );
  }
  return path.some((p, i) => distance(point, path[Math.max(i - 1, 0)], p) <= reach);
}
