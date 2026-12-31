/** Filtros de color de la cámara: una tabla que dice en qué color se convierte cada color (LUT). */

/** `size` valores por canal; `data` tiene tres bytes por color, con el rojo variando primero. */
export type Lut = { size: number; data: Uint8Array };

type Color = [number, number, number];

const clamp = (value: number) => Math.min(1, Math.max(0, value));
const mix = (a: number, b: number, t: number) => a + (b - a) * t;
const lightness = ([r, g, b]: Color) => 0.2126 * r + 0.7152 * g + 0.0722 * b;
/** Curva en S: oscurece las sombras y aclara las luces. */
const contrast = (value: number, amount: number) =>
  mix(value, value * value * (3 - 2 * value), amount);
const saturate = (color: Color, amount: number) =>
  color.map((value) => mix(lightness(color), value, amount)) as Color;

const presets: Record<string, (color: Color) => Color> = {
  warm: ([r, g, b]) => [r * 1.06 + 0.02, g * 1.01 + 0.01, b * 0.88],
  cool: ([r, g, b]) => [r * 0.9, g * 0.99 + 0.01, b * 1.07 + 0.02],
  /** Sombras verdeazuladas y luces cálidas, como en cine. */
  film: (color) => {
    const light = lightness(color);
    const [r, g, b] = saturate(color, 1.08);
    return [
      contrast(r, 0.45) + mix(-0.04, 0.05, light),
      contrast(g, 0.45) + mix(0.01, 0.012, light),
      contrast(b, 0.45) + mix(0.055, -0.045, light),
    ];
  },
  vintage: (color) => {
    const [r, g, b] = saturate(color, 0.72);
    // Los negros quedan levantados, como en una foto gastada.
    return [r * 0.88 + 0.1, g * 0.86 + 0.08, b * 0.74 + 0.1];
  },
  vivid: (color) => saturate(color, 1.35).map((value) => contrast(clamp(value), 0.35)) as Color,
  mono: (color) => {
    const light = contrast(lightness(color), 0.4);
    return [light, light, light];
  },
};

const PRESET_SIZE = 17;

export function presetLut(name: string): Lut | undefined {
  if (!Object.hasOwn(presets, name)) return;
  const data = new Uint8Array(PRESET_SIZE ** 3 * 3);
  const at = (i: number) => i / (PRESET_SIZE - 1);
  let i = 0;
  for (let b = 0; b < PRESET_SIZE; b++)
    for (let g = 0; g < PRESET_SIZE; g++)
      for (let r = 0; r < PRESET_SIZE; r++)
        for (const value of presets[name]([at(r), at(g), at(b)]))
          data[i++] = Math.round(clamp(value) * 255);
  return { size: PRESET_SIZE, data };
}

const MAX_SIZE = 64;
/** Un LUT de 64 ocupa unos 7 MB de texto. */
export const MAX_FILE_SIZE = 20_000_000;

/** Lee un archivo `.cube`. Si no sirve, lanza el motivo para mostrarlo. */
export function parseCube(text: string): Lut {
  let size = 0;
  const values: number[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#") || line.startsWith("TITLE")) continue;
    const [word, ...rest] = line.split(/\s+/);
    if (word === "LUT_3D_SIZE") {
      size = Number(rest[0]);
      if (!Number.isInteger(size) || size < 2 || size > MAX_SIZE)
        throw `Ese LUT tiene un tamaño que Boopcap no admite. Puede ser de hasta ${MAX_SIZE}.`;
    } else if (word === "LUT_1D_SIZE") {
      throw "Ese archivo es un LUT 1D. Boopcap necesita uno 3D.";
    } else if (word === "DOMAIN_MIN" || word === "DOMAIN_MAX") {
      const usual = word === "DOMAIN_MIN" ? 0 : 1;
      if (rest.some((value) => Number(value) !== usual))
        throw "Ese LUT usa un rango de color que Boopcap no admite.";
    } else if (/^[-+.\d]/.test(word)) {
      const color = [word, ...rest].map(Number);
      if (color.length !== 3 || color.some((value) => !Number.isFinite(value)))
        throw "El archivo tiene una línea que no se entiende.";
      values.push(...color);
      if (values.length > MAX_SIZE ** 3 * 3) break;
    }
  }
  if (!size) throw "Ese archivo no parece un LUT .cube.";
  if (values.length !== size ** 3 * 3) throw "El archivo está incompleto: le faltan colores.";
  return { size, data: Uint8Array.from(values, (value) => Math.round(clamp(value) * 255)) };
}

/** Para mandarlo de una ventana a otra: el tamaño y después los colores. */
export function packLut({ size, data }: Lut): Uint8Array {
  const packed = new Uint8Array(1 + data.length);
  packed[0] = size;
  packed.set(data, 1);
  return packed;
}

export const unpackLut = (packed: Uint8Array): Lut => ({
  size: packed[0],
  data: packed.subarray(1),
});

const STORAGE = "camera-lut";

export const lutName = () => localStorage.getItem(`${STORAGE}-name`) ?? "";

export function saveLut(lut: Lut, name: string) {
  // De a partes: un LUT entero supera los argumentos que acepta `fromCharCode`.
  let binary = "";
  const packed = packLut(lut);
  for (let i = 0; i < packed.length; i += 4096)
    binary += String.fromCharCode(...packed.subarray(i, i + 4096));
  localStorage.setItem(STORAGE, btoa(binary));
  localStorage.setItem(`${STORAGE}-name`, name);
}

export function loadLut(): Lut | undefined {
  try {
    const saved = localStorage.getItem(STORAGE);
    if (!saved) return;
    const lut = unpackLut(Uint8Array.from(atob(saved), (c) => c.charCodeAt(0)));
    return lut.size && lut.data.length === lut.size ** 3 * 3 ? lut : undefined;
  } catch {
    return;
  }
}

const VERTEX = `#version 300 es
in vec2 corner;
out vec2 spot;
void main() {
  spot = vec2(corner.x, 1.0 - corner.y);
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
precision highp sampler3D;
uniform sampler2D frame;
uniform sampler3D lut;
uniform float size;
in vec2 spot;
out vec4 color;
void main() {
  vec3 original = texture(frame, spot).rgb;
  // Cada color de la tabla está en el centro de su celda.
  color = vec4(texture(lut, (original * (size - 1.0) + 0.5) / size).rgb, 1.0);
}`;

/** Dibuja los cuadros de un video con un filtro, en la placa de video. */
export function createFilter(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false });
  // Perdido, no falla: dibujaría en negro. Al volver se arma de nuevo.
  if (!gl || gl.isContextLost()) throw new Error("No hay WebGL 2.");
  const program = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX],
    [gl.FRAGMENT_SHADER, FRAGMENT],
  ] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS))
    throw new Error(gl.getProgramInfoLog(program) ?? "No se pudo preparar el filtro.");
  gl.useProgram(program);

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
  const corner = gl.getAttribLocation(program, "corner");
  gl.enableVertexAttribArray(corner);
  gl.vertexAttribPointer(corner, 2, gl.FLOAT, false, 0, 0);

  const texture = (unit: number, target: number) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(target, gl.createTexture());
    gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T, gl.TEXTURE_WRAP_R])
      gl.texParameteri(target, side, gl.CLAMP_TO_EDGE);
  };
  texture(0, gl.TEXTURE_2D);
  texture(1, gl.TEXTURE_3D);
  gl.uniform1i(gl.getUniformLocation(program, "frame"), 0);
  gl.uniform1i(gl.getUniformLocation(program, "lut"), 1);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);

  return {
    use({ size, data }: Lut) {
      gl.activeTexture(gl.TEXTURE1);
      const [format, bytes] = [gl.RGB, gl.UNSIGNED_BYTE];
      gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB8, size, size, size, 0, format, bytes, data);
      gl.uniform1f(gl.getUniformLocation(program, "size"), size);
    },
    draw(video: HTMLVideoElement) {
      if (!video.videoWidth) return;
      if (canvas.width !== video.videoWidth) canvas.width = video.videoWidth;
      if (canvas.height !== video.videoHeight) canvas.height = video.videoHeight;
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.activeTexture(gl.TEXTURE0);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, video);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    },
  };
}
