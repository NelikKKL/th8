// WebGL 2 viewer for ANM scripts. All game logic is on the Rust side.
const $ = (id) => document.getElementById(id);
const canvas = $("screen");
const gl = canvas.getContext("webgl2", { alpha: false });

let th08 = null;
let textures = [];

function shader(type, source) {
  const result = gl.createShader(type);
  gl.shaderSource(result, source);
  gl.compileShader(result);
  if (!gl.getShaderParameter(result, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(result));
  return result;
}

const program = gl.createProgram();
gl.attachShader(program, shader(gl.VERTEX_SHADER, `#version 300 es
layout(location = 0) in vec4 vertex;
out vec2 uv;
void main() {
  uv = vertex.zw;
  gl_Position = vec4(vertex.x / 320.0 - 1.0, 1.0 - vertex.y / 240.0, 0.0, 1.0);
}`));
gl.attachShader(program, shader(gl.FRAGMENT_SHADER, `#version 300 es
precision mediump float;
uniform sampler2D image;
uniform vec4 diffuse;
in vec2 uv;
out vec4 color;
void main() { color = texture(image, uv) * diffuse; }`));
gl.linkProgram(program);
gl.useProgram(program);
const diffuse = gl.getUniformLocation(program, "diffuse");
gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
gl.enableVertexAttribArray(0);
gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
gl.enable(gl.BLEND);

function loadTextures() {
  textures.forEach((texture) => gl.deleteTexture(texture));
  textures = [];
  for (let index = 0; index < th08.th08_anm_texture_count(); index++) {
    const size = th08.th08_anm_texture(index) >>> 0;
    const width = size >>> 16;
    const height = size & 0xffff;
    const pointer = th08.th08_output_ptr() >>> 0;
    const pixels = new Uint8Array(th08.memory.buffer, pointer, width * height * 4);
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    textures.push(texture);
  }
}

function openAnm() {
  const count = th08.th08_anm_load(Number($("anm").value));
  $("script").replaceChildren(
    ...Array.from({ length: Math.max(count, 0) }, (_, i) => new Option(`Скрипт ${i}`, i)),
  );
  loadTextures();
  restart();
}

function restart() {
  th08.th08_anm_start(Number($("script").value));
}

export function setEntries(exports, names) {
  th08 = exports;
  const options = names.flatMap((name, i) => (name.toLowerCase().endsWith(".anm") ? [new Option(name, i)] : []));
  $("anm").replaceChildren(...options);
  $("viewer").hidden = options.length === 0;
  if (options.length) openAnm();
}

$("anm").addEventListener("change", openAnm);
$("script").addEventListener("change", restart);
$("restart").addEventListener("click", restart);
$("send").addEventListener("click", () => th08.th08_anm_interrupt(Number($("interrupt").value)));

function draw() {
  gl.clearColor(0.1, 0.1, 0.15, 1);
  gl.clear(gl.COLOR_BUFFER_BIT);
  const center = $("center").checked;
  if (!th08.th08_anm_draw(center ? 320 : 0, center ? 240 : 0)) return;
  const quad = new Float32Array(th08.memory.buffer, th08.th08_anm_quad_ptr() >>> 0, 22);
  gl.bindTexture(gl.TEXTURE_2D, textures[quad[20]]);
  gl.blendFunc(gl.SRC_ALPHA, quad[21] === 1 ? gl.ONE : gl.ONE_MINUS_SRC_ALPHA);
  gl.uniform4fv(diffuse, quad.slice(16, 20));
  gl.bufferData(gl.ARRAY_BUFFER, quad.slice(0, 16), gl.STREAM_DRAW);
  gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
}

// Fixed 60 updates per second, whatever the display refresh rate is.
const step = 1000 / 60;
let previous = 0;
let pending = 0;
function frame(now) {
  pending = Math.min(pending + now - previous, 5 * step);
  previous = now;
  if (th08) {
    for (; pending >= step; pending -= step) th08.th08_anm_update();
    draw();
  }
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
