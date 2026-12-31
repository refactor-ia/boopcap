import { CAMERA, FOCUS, filmLut } from "./timeline.js";

const VERTEX = `#version 300 es
in vec2 corner; out vec2 spot;
void main() { spot = vec2(corner.x, 1.0 - corner.y); gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0); }`;
const FRAGMENT = `#version 300 es
precision highp float; precision highp sampler3D;
uniform sampler2D screen, camera, label; uniform sampler3D lut;
uniform float zoom, labelAlpha, light, lutSize, height; uniform vec2 focus; uniform vec3 circle;
in vec2 spot; out vec4 color;
void main() {
  vec3 c = texture(screen, focus + (spot - focus) / zoom).rgb;
  vec2 p = vec2(spot.x * 16.0 / 9.0, spot.y) - circle.xy;            // en altos
  vec3 cam = texture(camera, vec2(0.5 + p.x / (2.0 * circle.z) * 9.0 / 16.0, 0.5 + p.y / (2.0 * circle.z))).rgb;
  cam = texture(lut, (cam * (lutSize - 1.0) + 0.5) / lutSize).rgb;
  c = mix(c, cam, clamp((circle.z - length(p)) * height + 0.5, 0.0, 1.0));
  vec2 q = (spot - vec2(0.03, 0.05)) / vec2(0.3, 0.09);
  vec4 l = texture(label, q);
  if (all(greaterThan(q, vec2(0.0))) && all(lessThan(q, vec2(1.0)))) c = mix(c, l.rgb, l.a * labelAlpha);
  color = vec4(c * light, 1.0);
}`;

/** Un solo compositor: la vista previa y la exportación llaman al mismo `draw`. */
export function createCompositor(canvas) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, powerPreference: "high-performance" });
  if (!gl) throw new Error("No hay WebGL 2.");
  const program = gl.createProgram();
  for (const [type, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, text); gl.compileShader(shader); gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(gl.getAttribLocation(program, "corner"));
  gl.vertexAttribPointer(gl.getAttribLocation(program, "corner"), 2, gl.FLOAT, false, 0, 0);
  const at = (name) => gl.getUniformLocation(program, name);
  ["screen", "camera", "label", "lut"].forEach((name, unit) => {
    const target = name === "lut" ? gl.TEXTURE_3D : gl.TEXTURE_2D;
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(target, gl.createTexture());
    for (const f of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(target, f, gl.LINEAR);
    for (const s of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T, gl.TEXTURE_WRAP_R]) gl.texParameteri(target, s, gl.CLAMP_TO_EDGE);
    gl.uniform1i(at(name), unit);
  });
  const { size, data } = filmLut();
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB8, size, size, size, 0, gl.RGB, gl.UNSIGNED_BYTE, data);
  gl.uniform1f(at("lutSize"), size);
  gl.uniform1f(at("height"), canvas.height);
  gl.uniform2f(at("focus"), ...FOCUS);
  gl.uniform3f(at("circle"), CAMERA.x, CAMERA.y, CAMERA.r);

  const text = document.createElement("canvas");
  text.width = canvas.width * 0.3; text.height = canvas.height * 0.09;
  const c = text.getContext("2d");
  c.fillStyle = "rgba(20,24,32,0.85)"; c.beginPath(); c.roundRect(0, 0, text.width, text.height, text.height / 4); c.fill();
  c.fillStyle = "#fff"; c.font = `600 ${text.height * 0.5}px sans-serif`; c.textBaseline = "middle";
  c.fillText("Título de prueba ñ", text.height * 0.4, text.height / 2);
  gl.activeTexture(gl.TEXTURE2);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, text);

  const u = { zoom: at("zoom"), labelAlpha: at("labelAlpha"), light: at("light") };
  const pixel = new Uint8Array(4);
  return {
    gl,
    draw(screen, camera, look) {
      gl.activeTexture(gl.TEXTURE0); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, screen);
      gl.activeTexture(gl.TEXTURE1); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, camera);
      gl.uniform1f(u.zoom, look.zoom); gl.uniform1f(u.labelAlpha, look.label); gl.uniform1f(u.light, look.light);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    },
    /** Verde del punto (x, y). También obliga a la placa a terminar. */
    green(x, y) {
      gl.readPixels(Math.floor(x * canvas.width), canvas.height - 1 - Math.floor(y * canvas.height), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
      return pixel[1];
    },
    lost: () => gl.isContextLost(),
  };
}
