import { createCompositor } from "./compositor.js";
import { Track, exportVideo } from "./engine.js";
import { FPS, instants, look, outTotal, readId, source } from "./timeline.js";

const q = Object.fromEntries(new URLSearchParams(location.search));
const post = (path, body) => fetch(path, { method: "POST", body });
const log = (...x) => post("/log", x.map((v) => (typeof v === "string" ? v : JSON.stringify(v))).join(" "));
const SETS = {
  "4k": { screen: "screen-4k", camera: "camera", total: 1800, w: 3840, h: 2160, bitrate: 40e6 },
  "4k5": { screen: "screen-4k5", camera: "camera5", total: 9000, w: 3840, h: 2160, bitrate: 40e6 },
  // Con 12 Mbps los colores de la cámara no pasan (hasta 8/255); con 24 sí, y tarda lo mismo.
  "1080": { screen: "screen-1080", camera: "camera", total: 1800, w: 1920, h: 1080, bitrate: 24e6 },
  "4k-1080": { screen: "screen-4k", camera: "camera", total: 1800, w: 1920, h: 1080, bitrate: 12e6 },
  long: { screen: "screen-long", camera: "camera-long", total: 54000, w: 960, h: 540, bitrate: 3e6 },
};
const set = SETS[q.set ?? "4k"];
const canvas = document.createElement("canvas");
canvas.width = set.w; canvas.height = set.h;
canvas.style.width = "100%";
document.body.append(canvas);
const open = () => Promise.all([set.screen, set.camera].map((name) => Track.open(`/m/${name}.mp4`, q.dec)));

const tests = {
  async probe() {
    const ask = (C, config) => C ? Promise.race([C.isConfigSupported(config).then((r) => r.supported, (e) => String(e)), new Promise((r) => setTimeout(r, 5000, "sin respuesta"))]) : "no existe";
    const out = { ua: navigator.userAgent, secure: isSecureContext, visibility: document.visibilityState, focus: document.hasFocus(), cores: navigator.hardwareConcurrency };
    const gl = canvas.getContext("webgl2"), dbg = gl.getExtension("WEBGL_debug_renderer_info");
    out.gpu = gl.getParameter(dbg ? dbg.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
    out.maxTexture = gl.getParameter(gl.MAX_TEXTURE_SIZE);
    for (const hardwareAcceleration of ["prefer-hardware", "prefer-software"]) for (const [w, h, codec] of [[3840, 2160, "avc1.640033"], [1920, 1080, "avc1.640028"]]) {
      out[`decode ${h} ${hardwareAcceleration}`] = await ask(window.VideoDecoder, { codec, codedWidth: w, codedHeight: h, hardwareAcceleration });
      for (const latencyMode of ["quality", "realtime"])
        out[`encode ${h} ${hardwareAcceleration} ${latencyMode}`] = await ask(window.VideoEncoder, { codec, width: w, height: h, bitrate: 2e7, framerate: 30, latencyMode, hardwareAcceleration });
    }
    out["encode hevc 2160"] = await ask(window.VideoEncoder, { codec: "hvc1.1.6.L153.B0", width: 3840, height: 2160, bitrate: 2e7, framerate: 30 });
    const aac = { codec: "mp4a.40.2", sampleRate: 48000, numberOfChannels: 2 };
    out["decode aac"] = await ask(window.AudioDecoder, aac);
    out["encode aac"] = await ask(window.AudioEncoder, { ...aac, bitrate: 160000 });
    // ¿Frena por estar escondida?
    const count = (next) => new Promise((done) => { let n = 0; const end = performance.now() + 2000; (function step() { performance.now() < end ? (n++, next(step)) : done(n / 2); })(); });
    const raf = await Promise.race([count(requestAnimationFrame), new Promise((r) => setTimeout(r, 4000, 0))]);
    out.rafPerSecond = raf; out.timersPerSecond = await count((f) => setTimeout(f, 10));
    return out;
  },
  /** Exporta una o más veces seguidas en la misma página. */
  async export() {
    const compositor = createCompositor(canvas), runs = [];
    for (let i = 0; i < Number(q.times ?? 1); i++) {
      const [screen, camera] = q.steps?.includes("decode") === false ? [] : await open();
      const file = `${q.name}${i || ""}.mp4`;
      const run = await exportVideo({ screen, camera, canvas, compositor, total: Number(q.total ?? set.total), bitrate: Number(q.mbps) * 1e6 || set.bitrate, file, latencyMode: q.latency, hardware: q.enc, steps: q.steps, queue: Number(q.queue ?? 4), onProgress: (k, ms) => log(`${file} cuadro ${k} a los ${(ms / 1000).toFixed(1)} s`) });
      screen?.input.dispose(); camera?.input.dispose();
      run.file = file; run.contextLost = compositor.lost();
      runs.push(run); await log(run);
    }
    return runs;
  },
  /** Vista previa: ir a cada instante, componer y guardar lo que quedó en el lienzo. */
  async preview() {
    const compositor = createCompositor(canvas), { gl } = compositor, [screen, camera] = await open(), pixels = new Uint8Array(set.w * set.h * 4);
    for (const [i, k] of instants(set.total).entries()) {
      await show(compositor, screen, camera, k);
      gl.readPixels(0, 0, set.w, set.h, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      await post(`/put?name=${q.name}.rgba&pos=${i * pixels.length}`, pixels);
    }
    return { instants: instants(set.total) };
  },
  /** 100 saltos a cuadros al azar (semilla fija), 20 de ellos pegados al corte. */
  async seek() {
    const compositor = createCompositor(canvas), [screen, camera] = await open(), n = outTotal(set.total), wrong = [], ms = [];
    let seed = 7;
    for (let i = 0; i < 100; i++) {
      seed = (seed * 48271) % 2147483647;
      const k = i < 20 ? 627 + i : seed % n, start = performance.now();
      await show(compositor, screen, camera, k);
      const state = look(k, set.total), light = (x, y) => compositor.green(x, y), got = [readId("screen", state, light), readId("camera", state, light)];
      ms.push(performance.now() - start);
      if (got.some((id) => id !== source(k))) wrong.push({ k, expected: source(k), got });
    }
    ms.sort((a, b) => a - b);
    return { right: 100 - wrong.length, wrong, msMedian: ms[50], msP95: ms[95], msMax: ms[99] };
  },
};
async function show(compositor, screen, camera, k) {
  const time = source(k) / FPS;
  await Promise.all([screen.seek(time), camera.seek(time)]);
  const [a, b] = await Promise.all([screen.frameAt(time), camera.frameAt(time)]);
  compositor.draw(a, b, look(k, set.total));
  a.close(); b.close();
}

let result;
try { result = await tests[q.test](); } catch (e) { result = { error: String(e), stack: e?.stack }; }
await post("/done", JSON.stringify(result, null, 1));
