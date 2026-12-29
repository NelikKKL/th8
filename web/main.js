const status = document.querySelector("#status");
const list = document.querySelector("#list");
import { setEntries } from "./viewer.js";
import { setStage } from "./stage.js";

const { instance } = await WebAssembly.instantiateStreaming(fetch("th08.wasm"), {});
const th08 = instance.exports;
th08.th08_init();

// Views are recreated on every use: wasm memory can grow and detach old ones.
const output = (length) => new Uint8Array(th08.memory.buffer, th08.th08_output_ptr() >>> 0, length).slice();

function entryName(index) {
  const length = th08.th08_entry_name(index);
  return new TextDecoder().decode(output(length));
}

function save(index, name) {
  const length = th08.th08_extract(index);
  if (length < 0) {
    status.textContent = `Не удалось распаковать ${name}`;
    return;
  }
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([output(length)]));
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

document.querySelector("#file").addEventListener("change", async (event) => {
  const file = event.target.files[0];
  if (!file) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  const pointer = th08.th08_input_alloc(bytes.length) >>> 0;
  new Uint8Array(th08.memory.buffer, pointer, bytes.length).set(bytes);

  const count = th08.th08_load();
  list.replaceChildren();
  status.textContent = count < 0 ? "Это не архив PBGZ" : `Файлов в архиве: ${count}`;
  const names = [];
  for (let index = 0; index < count; index++) {
    const name = entryName(index);
    names.push(name);
    const item = document.createElement("li");
    item.textContent = `${name} (${th08.th08_entry_size(index)} байт)`;
    item.addEventListener("click", () => save(index, name));
    list.append(item);
  }
  setEntries(th08, names);
  setStage(th08, count > 0);
});
