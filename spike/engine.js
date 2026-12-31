import { ALL_FORMATS, AudioSample, AudioSampleSink, AudioSampleSource, EncodedPacket, EncodedPacketSink, EncodedVideoPacketSource, Input, Mp4OutputFormat, Output, StreamTarget, UrlSource } from "/node_modules/mediabunny/dist/bundles/mediabunny.min.mjs";
import { CUT, FPS, look, outTotal, source } from "./timeline.js";

/** Cuadros decodificados en orden, con cola acotada. */
export class Track {
  static async open(url, hardware = "prefer-hardware") {
    const t = new Track();
    t.input = new Input({ formats: ALL_FORMATS, source: new UrlSource(url, { maxCacheSize: 32 << 20 }) });
    t.track = await t.input.getPrimaryVideoTrack();
    t.sink = new EncodedPacketSink(t.track);
    t.config = { ...(await t.track.getDecoderConfig()), hardwareAcceleration: hardware };
    return t;
  }
  async seek(time) {
    this.close();
    const run = (this.run = { ready: [], fed: 0, out: 0 });
    run.decoder = new VideoDecoder({
      output: (frame) => { if (this.run !== run) return frame.close(); run.ready.push(frame); run.out++; run.wake?.(); this.fill(run); },
      error: (e) => { run.error = e; run.wake?.(); },
    });
    run.decoder.configure(this.config);
    run.packets = this.sink.packets(await this.sink.getKeyPacket(time + 1e-4));
    this.fill(run);
  }
  async fill(run) {
    if (run.busy) return;
    run.busy = true;
    try {
      while (this.run === run && !run.ended && run.fed - run.out < 12 && run.ready.length < 4) {
        const { value, done } = await run.packets.next();
        if (this.run !== run) return;
        if (done) { await run.decoder.flush(); run.ended = true; run.wake?.(); break; }
        run.decoder.decode(value.toEncodedVideoChunk()); run.fed++;
      }
    } catch (e) { run.error = e; run.wake?.(); }
    run.busy = false;
  }
  /** El cuadro que se ve en `time`. Quien lo pide lo cierra. */
  async frameAt(time) {
    const run = this.run;
    for (;;) {
      if (run.error) throw run.error;
      const frame = run.ready.shift();
      if (frame) {
        this.fill(run);
        if (frame.timestamp >= time * 1e6 - 5e5 / FPS) return frame;
        frame.close();
      } else if (run.ended) throw new Error(`No hay cuadro en ${time}`);
      else await new Promise((wake) => (run.wake = wake));
    }
  }
  close() {
    const run = this.run; this.run = undefined;
    run?.ready.forEach((f) => f.close());
    run?.packets?.return(); // si no, el iterador abandonado retiene los paquetes que adelantó
    if (run && run.decoder.state !== "closed") run.decoder.close();
  }
}

/** El sonido, con el mismo corte, muestra por muestra. */
async function* cutAudio(track, seconds) {
  const sink = new AudioSampleSink(track);
  for (const [from, to, shift] of [[0, CUT[0] / FPS, 0], [CUT[1] / FPS, seconds, (CUT[1] - CUT[0]) / FPS]])
    for await (const sample of sink.samples(from, to)) {
      const { sampleRate: rate, numberOfChannels: channels, numberOfFrames: n } = sample;
      const start = Math.round(sample.timestamp * rate);
      const a = Math.max(0, Math.round(from * rate) - start), b = Math.min(n, Math.round(to * rate) - start);
      if (b > a) {
        const data = new Float32Array((b - a) * channels);
        for (let c = 0; c < channels; c++)
          sample.copyTo(data.subarray(c * (b - a), (c + 1) * (b - a)), { planeIndex: c, format: "f32-planar", frameOffset: a, frameCount: b - a });
        yield new AudioSample({ data, format: "f32-planar", numberOfChannels: channels, sampleRate: rate, timestamp: (start + a) / rate - shift });
      }
      sample.close();
    }
}

/** Qué hacer lo decide `steps`: sacando pasos se ve cuánto cuesta cada uno. */
export async function exportVideo({ screen, camera, canvas, compositor, total, bitrate, file, latencyMode = "realtime", hardware = "prefer-hardware", steps = "decode,compose,encode,mux", queue = 4, fixRange = true, onProgress }) {
  const has = Object.fromEntries(steps.split(",").map((s) => [s, true]));
  const frames = outTotal(total);
  const info = { steps, latencyMode, hardware, queue, frames, bitrate, wait: { decode: 0, compose: 0, encode: 0, mux: 0 }, audio: "no se pidió" };
  let failure, wake, encoded = 0, bytes = 0, chain = Promise.resolve();
  const fail = (e) => { failure ??= e; wake?.(); };
  let output, videoOut, audioOut, audio;
  if (has.mux) {
    const writable = new WritableStream({ write: ({ data, position }) => fetch(`/put?name=${file}&pos=${position}`, { method: "POST", body: data }).then((r) => { if (!r.ok) throw new Error("No se pudo escribir"); }) });
    output = new Output({ format: new Mp4OutputFormat({ fastStart: false }), target: new StreamTarget(writable, { chunked: true, chunkSize: 4 << 20 }) });
    videoOut = new EncodedVideoPacketSource("avc");
    output.addVideoTrack(videoOut, { frameRate: FPS });
    const track = await screen.input.getPrimaryAudioTrack();
    const aac = await AudioEncoder?.isConfigSupported({ codec: "mp4a.40.2", sampleRate: 48000, numberOfChannels: 2, bitrate: 160000 }).catch(() => ({}));
    if (track && aac?.supported) {
      audioOut = new AudioSampleSource({ codec: "aac", bitrate: 160000 });
      output.addAudioTrack(audioOut);
      audio = cutAudio(track, total / FPS);
      info.audio = "AAC por WebCodecs";
    } else info.audio = "no hay AudioEncoder AAC";
    await output.start();
  }
  let audioTime = 0;
  const audioUntil = async (time) => {
    while (audio && audioTime < time) {
      const { value, done } = await audio.next();
      if (done) { audio = undefined; audioOut.close(); return; }
      audioTime = value.timestamp + value.duration;
      await audioOut.add(value); value.close();
    }
  };
  let encoder;
  if (has.encode) {
    encoder = new VideoEncoder({
      output: (chunk, meta) => {
        encoded++; bytes += chunk.byteLength;
        if (meta?.decoderConfig) info.decoderConfig ??= { codec: meta.decoderConfig.codec, colorSpace: meta.decoderConfig.colorSpace?.toJSON?.() ?? meta.decoderConfig.colorSpace };
        // WebKit dice rango completo pero codifica en rango limitado: sin esto el blanco sale 235.
        if (meta?.decoderConfig?.colorSpace && fixRange) meta = { ...meta, decoderConfig: { ...meta.decoderConfig, colorSpace: { ...info.decoderConfig.colorSpace, fullRange: false } } };
        if (videoOut) chain = chain.then(() => videoOut.add(EncodedPacket.fromEncodedChunk(chunk), meta)).catch(fail);
        wake?.();
      },
      error: fail,
    });
    encoder.configure({ codec: canvas.height > 1088 ? "avc1.640033" : "avc1.640028", width: canvas.width, height: canvas.height, bitrate, framerate: FPS, latencyMode, hardwareAcceleration: hardware, avc: { format: "avc" } });
  }
  // Si en 20 s no sale nada nuevo, el codificador se colgó.
  let seen = -1;
  const watchdog = encoder && setInterval(() => { if (encoded === seen) fail(new Error(`Codificador colgado: ${encoded} cuadros en 20 s sin avance`)); seen = encoded; }, 20000);
  const begin = performance.now();
  let clock = begin;
  const lap = (name) => { const now = performance.now(); info.wait[name] += now - clock; clock = now; };
  try {
    let last = -2;
    for (let k = 0; k < frames; k++) {
      if (failure) throw failure;
      const n = source(k), state = look(k, total);
      let a, b;
      if (has.decode) {
        if (n !== last + 1) await Promise.all([screen.seek(n / FPS), camera.seek(n / FPS)]);
        last = n;
        [a, b] = await Promise.all([screen.frameAt(n / FPS), camera.frameAt(n / FPS)]);
      }
      lap("decode");
      if (has.compose) { compositor.draw(a, b, state); if (!has.encode) compositor.green(0.5, 0.5); }
      else if (has.encode) { const { gl } = compositor; gl.clearColor((k % 60) / 60, 0.4, 0.6, 1); gl.clear(gl.COLOR_BUFFER_BIT); }
      a?.close(); b?.close();
      lap("compose");
      if (encoder) {
        const frame = new VideoFrame(canvas, { timestamp: Math.round(k * 1e6 / FPS), duration: Math.round(1e6 / FPS) });
        encoder.encode(frame, { keyFrame: k % 60 === 0 }); frame.close();
        while (encoder.encodeQueueSize > queue || k - encoded > 30) {
          if (failure) throw failure;
          await new Promise((resolve) => { wake = resolve; encoder.addEventListener("dequeue", resolve, { once: true }); });
        }
      }
      lap("encode");
      if (has.mux && k % 15 === 0) { await Promise.all([chain, audioUntil(k / FPS + 1)]); lap("mux"); }
      if (k % 900 === 0) onProgress?.(k, performance.now() - begin);
    }
    if (encoder) { await Promise.race([encoder.flush(), new Promise((_, no) => (wake = () => failure && no(failure)))]); lap("encode"); }
    if (output) { await audioUntil(Infinity); await chain; await output.finalize(); lap("mux"); }
    if (failure) throw failure;
  } catch (e) { info.error = String(e); }
  clearInterval(watchdog);
  screen?.close(); camera?.close();
  if (encoder && encoder.state !== "closed") encoder.close();
  info.seconds = (performance.now() - begin) / 1000;
  info.encoded = encoded; info.bytes = bytes;
  info.secondsPerMinute = info.seconds / (frames / FPS / 60);
  return info;
}
