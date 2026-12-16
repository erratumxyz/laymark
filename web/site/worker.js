// Runs laymark off the page's main thread. Messages in: {id, op: 'recover' | 'proxy', code}.
// Messages out: {id, result} or {id, failure}. The module and, for Vyper only, the name tables
// are fetched from beside this file.

import { Engine } from './engine.js';

async function compile() {
  const url = new URL('laymark_web.wasm', import.meta.url);
  try {
    return await WebAssembly.compileStreaming(fetch(url));
  } catch {
    // A server that does not send application/wasm: compile from the bytes instead.
    const res = await fetch(url);
    if (!res.ok) throw new Error(`laymark_web.wasm: HTTP ${res.status}`);
    return WebAssembly.compile(await res.arrayBuffer());
  }
}

async function loadNames() {
  const res = await fetch(new URL('names.bin', import.meta.url));
  if (!res.ok) throw new Error(`names.bin: HTTP ${res.status}`);
  return res.arrayBuffer();
}

let engine = null;
const ready = compile().then((module) => (engine = new Engine(module, loadNames)));
// Engine calls cannot overlap: a Vyper input awaits the name tables mid-call.
let queue = ready.catch(() => {});

self.onmessage = ({ data: { id, op, code } }) => {
  queue = queue.then(async () => {
    try {
      await ready;
      const result = op === 'proxy' ? await engine.proxy(code) : await engine.recover(code);
      self.postMessage({ id, result });
    } catch (e) {
      self.postMessage({ id, failure: String(e?.message ?? e) });
    }
  });
};
