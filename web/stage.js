// Stage preview: keyboard input and batched WebGL 2 drawing. The game logic
// runs in Rust, which returns a triangle list each frame.
const $ = (id) => document.getElementById(id);
const canvas = $("game");
const gl = canvas.getContext("webgl2", { alpha: false });

let th08 = null;
let running = false;
let paused = false;
let generation = 0;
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
  for (let file = 0; file < 8; file++) {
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
  let result;
  try {
    result = th08.th08_stage_load(
    Number($("stage").value),
    Number($("difficulty").value),
    seed,
    Number($("team").value),
    );
  } catch (error) {
    running = false;
    reportCrash(error);
    return;
  }
  running = result === 0;
  paused = false;
  if (!running) {
    $("stageStatus").textContent = output();
    return;
  }
  loadTextures();
  generation = th08.th08_stage_info(16);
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

const hud = $("hud").getContext("2d");
const decoder = new TextDecoder("shift_jis");

// Text comes from Rust because dialogue and names live in the user's files.
function drawText() {
  const length = th08.th08_stage_text();
  const bytes = new Uint8Array(th08.memory.buffer, th08.th08_output_ptr() >>> 0, length).slice();
  const view = new DataView(bytes.buffer);
  hud.clearRect(0, 0, 640, 480);
  hud.textBaseline = "middle";
  hud.shadowColor = "#000";
  hud.shadowOffsetX = 1;
  hud.shadowOffsetY = 1;
  let offset = 4;
  for (let n = view.getUint32(0, true); n > 0; n--) {
    const x = view.getFloat32(offset, true);
    const y = view.getFloat32(offset + 4, true);
    const size = view.getFloat32(offset + 8, true);
    const color = view.getUint32(offset + 12, true);
    const align = view.getUint32(offset + 16, true);
    const textLength = view.getUint32(offset + 20, true);
    offset += 24;
    hud.font = `${size}px "MS Gothic", "Noto Sans JP", sans-serif`;
    hud.fillStyle = `#${color.toString(16).padStart(6, "0")}`;
    hud.textAlign = ["left", "right", "center"][align] ?? "left";
    hud.fillText(decoder.decode(bytes.subarray(offset, offset + textLength)), x, y);
    offset += textLength;
  }
}

let statusAge = 0;
function showStatus() {
  if (++statusAge < 30) return;
  statusAge = 0;
  const info = (i) => th08.th08_stage_info(i);
  let text = `${$("stage").options[info(18)].text}, кадр ${info(0)}, врагов ${info(1)}, пуль ${info(2)}, смертей ${info(3)}`;
  if (info(5) >= 0) text += `, жизнь босса ${info(5)}`;
  if (th08.th08_stage_unported() > 0) text += `. Не перенесено (opcode:номер): ${output()}`;
  $("stageStatus").textContent = text;
}

// TH_BUTTON_* bits.
const keys = {
  KeyZ: 0x1, KeyX: 0x2, ShiftLeft: 0x4, ShiftRight: 0x4, ControlLeft: 0x100, ControlRight: 0x100,
  ArrowUp: 0x10, ArrowDown: 0x20, ArrowLeft: 0x40, ArrowRight: 0x80,
};
let bombFrames = 0;
$("bomb").addEventListener("click", () => (bombFrames = 3));

// Button states queued by taps, one per frame.
const pulses = [];

function input() {
  let bits = held;
  const dialogue = th08.th08_stage_info(15) !== 0;
  // Autofire would hide the button presses that advance the dialogue.
  if ($("autofire").checked && !dialogue) bits |= 0x1;
  if (pulses.length) bits |= pulses.shift();
  if ($("focus").checked) bits |= 0x4;
  if (bombFrames > 0) {
    bombFrames--;
    bits |= 0x2;
  }
  return bits;
}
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
let press = null;
canvas.addEventListener("pointerdown", (event) => {
  canvas.focus();
  canvas.setPointerCapture(event.pointerId);
  drag = { x: event.clientX, y: event.clientY };
  press = { x: event.clientX, y: event.clientY, time: performance.now() };
});
canvas.addEventListener("pointermove", (event) => {
  if (!drag || !running || paused) return;
  const scale = 640 / canvas.clientWidth;
  th08.th08_stage_move((event.clientX - drag.x) * scale, (event.clientY - drag.y) * scale);
  drag = { x: event.clientX, y: event.clientY };
});
canvas.addEventListener("pointerup", (event) => {
  drag = null;
  if (!press || !running || paused) return;
  const moved = Math.hypot(event.clientX - press.x, event.clientY - press.y);
  if (moved < 10 && performance.now() - press.time < 400) {
    if (th08.th08_stage_info(19)) {
      // Upper half picks the first choice, lower half the second.
      const top = canvas.getBoundingClientRect().top;
      const y = ((event.clientY - top) * 480) / canvas.clientHeight;
      pulses.push(y < 408 ? 0x10 : 0x20, 0, 0x1);
    } else {
      pulses.push(0x1, 0);
    }
  }
  press = null;
});
canvas.addEventListener("pointercancel", () => (drag = press = null));

export function setStage(exports, available) {
  th08 = exports;
  running = false;
  $("stageSection").hidden = !available;
}

$("start").addEventListener("click", start);
$("pause").addEventListener("click", () => (paused = !paused));

function reportCrash(error) {
  const length = th08.th08_panic_len();
  const bytes = new Uint8Array(th08.memory.buffer, th08.th08_panic_ptr() >>> 0, length);
  const message = length ? new TextDecoder().decode(bytes) : String(error);
  $("stageStatus").textContent = `Ошибка, пришлите этот текст и обновите страницу: ${message}`;
}

const step = 1000 / 60;
let previous = 0;
let pending = 0;
function frame(now) {
  pending = Math.min(pending + now - previous, 5 * step);
  previous = now;
  if (running) {
    try {
      for (; pending >= step; pending -= step) {
        if (!paused) th08.th08_stage_frame(input());
      }
      // A new stage brings new ANM files.
      if (th08.th08_stage_info(16) !== generation) {
        generation = th08.th08_stage_info(16);
        loadTextures();
      }
      draw();
      drawText();
      showStatus();
    } catch (error) {
      running = false;
      reportCrash(error);
    }
  } else {
    pending = 0;
  }
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
