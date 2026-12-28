// Stage preview: keyboard input and batched WebGL 2 drawing. The game logic
// runs in Rust, which returns a triangle list each frame.
const $ = (id) => document.getElementById(id);
const canvas = $("game");
const gl = canvas.getContext("webgl2", { alpha: false });

let th08 = null;
let running = false;
let paused = false;
const textures = new Map();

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
layout(location = 1) in vec4 tint;
out vec2 uv;
out vec4 diffuse;
void main() {
  uv = vertex.zw;
  diffuse = tint;
  gl_Position = vec4(vertex.x / 320.0 - 1.0, 1.0 - vertex.y / 240.0, 0.0, 1.0);
}`));
gl.attachShader(program, shader(gl.FRAGMENT_SHADER, `#version 300 es
precision mediump float;
uniform sampler2D image;
in vec2 uv;
in vec4 diffuse;
out vec4 color;
void main() { color = texture(image, uv) * diffuse; }`));
gl.linkProgram(program);
gl.useProgram(program);
const buffer = gl.createBuffer();
gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
gl.enableVertexAttribArray(0);
gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 32, 0);
gl.enableVertexAttribArray(1);
gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 32, 16);
gl.enable(gl.BLEND);

function createTexture(width, height, pixels) {
  const texture = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  return texture;
}

const white = createTexture(1, 1, new Uint8Array([255, 255, 255, 255]));

const output = () =>
  new TextDecoder().decode(
    new Uint8Array(th08.memory.buffer, th08.th08_output_ptr() >>> 0, th08.th08_output_len()),
  );

function loadTextures() {
  textures.forEach((texture) => gl.deleteTexture(texture));
  textures.clear();
  for (let file = 0; file < 3; file++) {
    for (let index = 0; index < th08.th08_stage_file_texture_count(file); index++) {
      const size = th08.th08_stage_texture(file, index) >>> 0;
      const width = size >>> 16;
      const height = size & 0xffff;
      const pointer = th08.th08_output_ptr() >>> 0;
      const pixels = new Uint8Array(th08.memory.buffer, pointer, width * height * 4);
      textures.set(file * 256 + index, createTexture(width, height, pixels));
    }
  }
}

function start() {
  const seed = Math.floor(Math.random() * 0x10000);
  const result = th08.th08_stage_load(Number($("stage").value), Number($("difficulty").value), seed);
  running = result === 0;
  paused = false;
  if (!running) {
    $("stageStatus").textContent = output();
    return;
  }
  loadTextures();
  canvas.focus();
}

function draw() {
  th08.th08_stage_draw();
  const vertices = new Float32Array(th08.memory.buffer, th08.th08_vertices_ptr() >>> 0, th08.th08_vertices_len());
  const batches = new Float32Array(th08.memory.buffer, th08.th08_batches_ptr() >>> 0, th08.th08_batches_len());

  gl.disable(gl.SCISSOR_TEST);
  gl.clearColor(0.12, 0.1, 0.18, 1);
  gl.clear(gl.COLOR_BUFFER_BIT);
  // The 384x448 playfield at (32, 16); WebGL counts y from the bottom.
  gl.enable(gl.SCISSOR_TEST);
  gl.scissor(32, 16, 384, 448);
  gl.clearColor(0, 0, 0.03, 1);
  gl.clear(gl.COLOR_BUFFER_BIT);

  gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STREAM_DRAW);
  for (let i = 0; i < batches.length; i += 4) {
    const [id, blend, first, count] = batches.subarray(i, i + 4);
    gl.bindTexture(gl.TEXTURE_2D, id < 0 ? white : textures.get(id) ?? white);
    gl.blendFunc(gl.SRC_ALPHA, blend === 1 ? gl.ONE : gl.ONE_MINUS_SRC_ALPHA);
    gl.drawArrays(gl.TRIANGLES, first, count);
  }
}

let statusAge = 0;
function showStatus() {
  if (++statusAge < 15) return;
  statusAge = 0;
  const info = (i) => th08.th08_stage_info(i);
  let text = `Кадр ${info(0)}, врагов ${info(1)}, пуль ${info(2)}, попаданий ${info(3)}, graze ${info(4)}`;
  if (info(5) >= 0) text += `, жизнь босса ${info(5)}`;
  if (info(6) >= 0) text += `, spell ${info(6)}`;
  if (th08.th08_stage_unported() > 0) text += `. Не перенесено (opcode:номер): ${output()}`;
  $("stageStatus").textContent = text;
}

const keys = { ArrowUp: 1, ArrowDown: 2, ArrowLeft: 4, ArrowRight: 8, KeyZ: 16, ShiftLeft: 32, ShiftRight: 32, KeyX: 64 };
let held = 0;
for (const [type, down] of [["keydown", true], ["keyup", false]]) {
  addEventListener(type, (event) => {
    const bit = keys[event.code];
    if (!bit || !running || document.activeElement !== canvas) return;
    held = down ? held | bit : held & ~bit;
    event.preventDefault();
  });
}
canvas.addEventListener("blur", () => (held = 0));

// Relative dragging, so the finger does not cover the player.
let drag = null;
canvas.addEventListener("pointerdown", (event) => {
  canvas.focus();
  canvas.setPointerCapture(event.pointerId);
  drag = { x: event.clientX, y: event.clientY };
});
canvas.addEventListener("pointermove", (event) => {
  if (!drag || !running || paused) return;
  const scale = 640 / canvas.clientWidth;
  th08.th08_stage_move((event.clientX - drag.x) * scale, (event.clientY - drag.y) * scale);
  drag = { x: event.clientX, y: event.clientY };
});
for (const type of ["pointerup", "pointercancel"]) canvas.addEventListener(type, () => (drag = null));

export function setStage(exports, available) {
  th08 = exports;
  running = false;
  $("stageSection").hidden = !available;
}

$("start").addEventListener("click", start);
$("pause").addEventListener("click", () => (paused = !paused));

const step = 1000 / 60;
let previous = 0;
let pending = 0;
function frame(now) {
  pending = Math.min(pending + now - previous, 5 * step);
  previous = now;
  if (running) {
    for (; pending >= step; pending -= step) {
      if (!paused) th08.th08_stage_frame(held | ($("autofire").checked ? 16 : 0));
    }
    draw();
    showStatus();
  } else {
    pending = 0;
  }
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
