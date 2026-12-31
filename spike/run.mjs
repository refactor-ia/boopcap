// node run.mjs <webkit|chrome> <carpeta> "test=export&set=4k&name=x"
// Sirve la página, abre el motor escondido, espera el resultado y lo cierra.
import { spawn } from "node:child_process";
import { createReadStream, mkdtempSync, openSync, statSync, writeFileSync, writeSync, ftruncateSync } from "node:fs";
import { createServer } from "node:http";
import { loadavg, tmpdir } from "node:os";
import { basename, dirname, extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const [engine, dir, query] = process.argv.slice(2);
const here = dirname(fileURLToPath(import.meta.url));
const params = new URLSearchParams(query), name = params.get("name") ?? `${params.get("test")}-${params.get("set") ?? "4k"}`;
params.set("name", `${engine}-${name}`);
const types = { ".js": "text/javascript", ".mjs": "text/javascript", ".html": "text/html", ".mp4": "video/mp4" };
const files = new Map(), started = new Date().toISOString(), load = loadavg()[0]; // carga de la máquina antes de empezar
const body = async (req) => { const parts = []; for await (const p of req) parts.push(p); return Buffer.concat(parts); };
let finish;
const done = new Promise((r) => (finish = r));
const server = createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  if (req.method === "POST") {
    const data = await body(req);
    if (url.pathname === "/log") console.log(String(data));
    if (url.pathname === "/done") finish(JSON.parse(data));
    if (url.pathname === "/put") {
      const file = join(dir, basename(url.searchParams.get("name")));
      if (!files.has(file)) { const fd = openSync(file, "w"); ftruncateSync(fd); files.set(file, fd); }
      writeSync(files.get(file), data, 0, data.length, Number(url.searchParams.get("pos")));
    }
    return res.end();
  }
  const file = url.pathname.startsWith("/m/") ? join(dir, basename(url.pathname)) : join(here, normalize(url.pathname));
  let size; try { size = statSync(file).size; } catch { return res.writeHead(404).end(); }
  const [, a, b] = /bytes=(\d+)-(\d*)/.exec(req.headers.range ?? "") ?? [];
  const start = Number(a ?? 0), end = b ? Math.min(Number(b), size - 1) : size - 1;
  res.writeHead(a ? 206 : 200, { "content-type": types[extname(file)] ?? "application/octet-stream", "content-length": end - start + 1, "accept-ranges": "bytes", ...(a && { "content-range": `bytes ${start}-${end}/${size}` }) });
  const stream = createReadStream(file, { start, end }).on("error", () => res.destroy());
  res.on("close", () => stream.destroy());
  stream.pipe(res);
}).listen(0, "127.0.0.1", () => {
  const page = `http://127.0.0.1:${server.address().port}/index.html?${params}`;
  const child = engine === "webkit"
    ? spawn(process.env.HOST ?? join(dir, "host"), [page], { stdio: ["ignore", "pipe", "inherit"] })
    : spawn(process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", ["--headless=new", `--user-data-dir=${mkdtempSync(join(tmpdir(), "motor-chrome-"))}`, "--no-first-run", "--mute-audio", ...(process.env.CHROME_ARGS?.split(" ") ?? []), page], { stdio: "ignore" });
  const samples = [];
  child.stdout?.on("data", (d) => { for (const line of String(d).split("\n")) try { samples.push(JSON.parse(line)); } catch {} });
  const limit = setTimeout(() => finish({ error: "Se agotó el tiempo de la prueba" }), Number(process.env.LIMIT ?? 900) * 1000);
  done.then((result) => {
    clearTimeout(limit);
    child.kill(); child.on("exit", () => process.exit(result.error ? 1 : 0));
    const peak = (key) => Math.max(...samples.map((s) => s[key]));
    const memory = samples.length ? { webPeakMB: peak("webMB"), gpuPeakMB: peak("gpuMB"), webCPUs: samples.at(-1).webCPU, gpuCPUs: samples.at(-1).gpuCPU, every5s: samples.filter((_, i) => i % 10 === 0) } : undefined;
    const report = { engine, query, started, load, loadEnd: loadavg()[0], result, memory };
    writeFileSync(join(dir, `${engine}-${name}.json`), JSON.stringify(report, null, 1));
    console.log(JSON.stringify({ result, memory: memory && { ...memory, every5s: undefined } }, null, 1));
  });
});
