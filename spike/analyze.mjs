// node analyze.mjs <video exportado> <cuadros de la fuente> [vista-previa.rgba]
// Decodifica con ffmpeg y compara con lo que tenía que salir. Con "source" como tercer argumento analiza la fuente.
import { execFileSync, spawn } from "node:child_process";
import { closeSync, openSync, readFileSync, readSync, writeFileSync } from "node:fs";
import { FPS, PATCHES, film, instants, look, outTotal, patchAt, readId, source } from "./timeline.js";

const [file, totalText, preview] = process.argv.slice(2);
const total = Number(totalText), isSource = preview === "source";
const probe = JSON.parse(execFileSync("ffprobe", ["-v", "error", "-show_entries", "stream=codec_type,codec_name,profile,width,height,color_range,color_space,color_transfer,color_primaries,has_b_frames,start_time,duration,nb_frames,bit_rate", "-of", "json", file])).streams;
const video = probe.find((s) => s.codec_type === "video"), { width: W, height: H } = video;
const report = { file, streams: probe };
const read = async (args, size, each) => {
  const child = spawn("ffmpeg", ["-v", "error", ...args, "-"], { stdio: ["ignore", "pipe", "inherit"] });
  let rest = Buffer.alloc(size), filled = 0, i = 0;
  for await (const chunk of child.stdout)
    for (let p = 0; p < chunk.length;) {
      const n = Math.min(size - filled, chunk.length - p);
      chunk.copy(rest, filled, p, p + n); filled += n; p += n;
      if (filled === size) { each(rest, i++); filled = 0; }
    }
  return i;
};

// 1. Número de cuadro de la pantalla y de la cámara en todos los cuadros, y sus tiempos.
const pts = String(execFileSync("ffprobe", ["-v", "error", "-select_streams", "v", "-show_entries", "packet=pts_time", "-of", "csv=p=0", file], { maxBuffer: 1 << 28 })).split("\n").map(parseFloat).filter((x) => !Number.isNaN(x)).sort((a, b) => a - b);
const w = Math.min(W, 1920), h = Math.round(w * 9 / 16), flashes = [], bad = [];
const still = { zoom: 1 };
let screenOk = 0, cameraOk = 0, lit = false;
const count = await read(["-i", file, "-map", "0:v", "-fps_mode", "passthrough", "-vf", `scale=${w}:${h}:flags=area`, "-pix_fmt", "gray", "-f", "rawvideo"], w * h, (px, k) => {
  const l = isSource ? still : look(k, total), light = (x, y) => px[Math.floor(y * h) * w + Math.floor(x * w)];
  const a = readId("screen", l, light), want = isSource ? k & 65535 : source(k) & 65535;
  if (a === want) screenOk++;
  const b = isSource ? want : readId("camera", l, light);
  if (b === want) cameraOk++;
  if (a !== want || b !== want) bad.push({ k, want, a, b });
  const [x, y] = [0.5, 0.56 + (0.65 - 0.56) * l.zoom], on = light(x, y) > 128 * (l.light ?? 1);
  if (on && !lit) flashes.push(pts[k]);
  lit = on;
});
report.frames = { count, expected: isSource ? total : outTotal(total), screenOk, cameraOk, bad: bad.slice(0, 20), badCount: bad.length, maxPtsErrorMs: Math.max(...pts.map((t, k) => Math.abs(t - k / FPS))) * 1000 };

// 2. Destello contra pitido.
if (probe.some((s) => s.codec_type === "audio")) {
  const rate = 48000, beeps = [];
  let quiet = rate, n = 0;
  await read(["-i", file, "-map", "0:a", "-af", "aresample=async=1:first_pts=0", "-ac", "1", "-ar", String(rate), "-f", "f32le"], 4096, (buf) => {
    for (let i = 0; i < 1024; i++, n++) if (Math.abs(buf.readFloatLE(i * 4)) > 0.1) { if (quiet > rate / 4) beeps.push(n / rate); quiet = 0; } else quiet++;
  });
  const offsets = flashes.map((f) => { const b = beeps.reduce((x, y) => (Math.abs(y - f) < Math.abs(x - f) ? y : x), Infinity); return { at: f, ms: (b - f) * 1000 }; }).filter((o) => Math.abs(o.ms) < 1000);
  const ms = offsets.map((o) => o.ms);
  report.sync = { flashes: flashes.length, beeps: beeps.length, matched: ms.length, first: offsets[0], last: offsets.at(-1), minMs: Math.min(...ms), maxMs: Math.max(...ms), driftMs: ms.at(-1) - ms[0] };
}

// 3. Vista previa contra cuadro exportado.
if (preview && !isSource) {
  const list = instants(total), pick = list.map((k) => `eq(n\\,${k})`).join("+");
  for (const [name, format] of [["yuv", "yuv420p"], ["rgb", "gbrp"]]) {
    const to = `scale=out_color_matrix=bt709:out_range=${name === "yuv" ? "tv" : "pc"}:flags=accurate_rnd+full_chroma_int+bicubic,format=${format}`;
    const stats = `${file}.${name}.ssim`;
    execFileSync("ffmpeg", ["-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", `${W}x${H}`, "-r", "30", "-i", preview, "-i", file, "-filter_complex",
      `[0]vflip,${to},setpts=N[a];[1:v]select='${pick}',${to},setpts=N[b];[a][b]ssim=stats_file=${stats}`, "-f", "null", "-"], { stdio: ["ignore", "ignore", "inherit"] });
    const all = readFileSync(stats, "utf8").trim().split("\n").map((l) => Number(/All:([\d.]+)/.exec(l)[1]));
    const min = Math.min(...all);
    report[`ssim_${name}`] = { n: all.length, mean: all.reduce((a, b) => a + b) / all.length, min, minAtFrame: list[all.indexOf(min)], all };
  }
  // Colores: promedio de 5x5 en el centro de cada parche, fuera de los fundidos.
  const size = W * H * 4, fd = openSync(preview, "r"), pre = Buffer.alloc(size);
  const mean = (px, flip, [x, y]) => {
    const sum = [0, 0, 0], cx = Math.floor(x * W), cy = Math.floor(y * H);
    for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) for (let c = 0; c < 3; c++) sum[c] += px[((flip ? H - 1 - cy - dy : cy + dy) * W + cx + dx) * 4 + c];
    return sum.map((v) => v / 25);
  };
  const worst = {};
  const note = (key, i, a, b, k) => { const d = Math.max(...a.map((v, c) => Math.abs(v - b[c]))); const over = (worst[key]?.over3 ?? 0) + (d > 3), n = (worst[key]?.n ?? 0) + 1; if (!(worst[key]?.diff >= d)) worst[key] = { fails: worst[key]?.fails, diff: d, patch: i, frame: k, got: a, want: b }; Object.assign(worst[key], { over3: over, n }); if (d > 3) (worst[key].fails ??= []).push([k, i, +d.toFixed(1)]); };
  await read(["-i", file, "-map", "0:v", "-vf", `select='${pick}',scale=in_color_matrix=bt709:flags=accurate_rnd+full_chroma_int+bicubic`, "-fps_mode", "passthrough", "-pix_fmt", "rgba", "-f", "rawvideo"], size, (out, i) => {
    const k = list[i], l = look(k, total);
    if (l.light < 1) return;
    readSync(fd, pre, 0, size, i * size);
    for (const who of ["screen", "camera"]) PATCHES.forEach((color, p) => {
      const at = patchAt(who, p, l), a = mean(pre, true, at), b = mean(out, false, at);
      const ideal = who === "camera" ? film(color.map((v) => v / 255)).map((v) => v * 255) : color;
      note(`${who}: exportado contra vista previa`, p, b, a, k);
      note(`${who}: vista previa contra color original`, p, a, ideal, k);
      note(`${who}: exportado contra color original`, p, b, ideal, k);
    });
  });
  closeSync(fd);
  report.patches = worst;
}
writeFileSync(`${file}.json`, JSON.stringify(report, null, 1));
const { ssim_yuv, ssim_rgb } = report;
console.log(JSON.stringify({ ...report, ssim_yuv: ssim_yuv && { ...ssim_yuv, all: undefined }, ssim_rgb: ssim_rgb && { ...ssim_rgb, all: undefined } }));
