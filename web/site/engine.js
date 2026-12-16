// A thin wrapper over the laymark wasm module. It has no DOM and no network calls of its own, so
// the page's worker and the Node parity test use the same code.
//
// The module speaks a small C interface (web/src/lib.rs): bytes go in through lm_alloc, every
// answer is JSON in a buffer that lm_out points at.

const decoder = new TextDecoder();

export class Engine {
  /**
   * @param {WebAssembly.Module} module compiled laymark_web.wasm
   * @param {() => Promise<ArrayBuffer | Uint8Array>} loadNames fetches names.bin; called at most
   *   once, and only for Vyper code
   */
  constructor(module, loadNames) {
    this.module = module;
    this.loadNames = loadNames;
    this.names = null;
    this.#fresh();
  }

  #fresh() {
    this.ex = new WebAssembly.Instance(this.module, {}).exports;
  }

  #json(name, code) {
    const ex = this.ex;
    const ptr = ex.lm_alloc(code.length);
    new Uint8Array(ex.memory.buffer, ptr, code.length).set(code);
    try {
      const len = ex[name](ptr, code.length);
      const out = ex.lm_out();
      // Read memory.buffer after the call: the module may have grown its memory, detaching the old one.
      return JSON.parse(decoder.decode(new Uint8Array(ex.memory.buffer, out, len)));
    } finally {
      ex.lm_free(ptr, code.length);
    }
  }

  #flag(name, bytes) {
    const ex = this.ex;
    const ptr = ex.lm_alloc(bytes.length);
    new Uint8Array(ex.memory.buffer, ptr, bytes.length).set(bytes);
    try {
      return ex[name](ptr, bytes.length) === 1;
    } finally {
      ex.lm_free(ptr, bytes.length);
    }
  }

  async #ready(code) {
    if (!this.#flag('lm_needs_names', code)) return;
    this.names ??= new Uint8Array(await this.loadNames());
    if (!this.#flag('lm_set_names', this.names)) throw new Error('the name tables did not load');
  }

  /** Runs `fn`; a trap in the module (a panic aborts) gets a fresh instance and an error answer. */
  async #guard(fn) {
    try {
      return await fn();
    } catch (e) {
      if (!(e instanceof WebAssembly.RuntimeError)) throw e;
      this.#fresh();
      return { error: 'The analysis stopped on this code because of an internal error. Please report it at github.com/erratumxyz/laymark/issues.' };
    }
  }

  /** @returns {Promise<{variables: object[], truncated: boolean} | {error: string}>} */
  recover(code) {
    return this.#guard(async () => {
      await this.#ready(code);
      return this.#json('lm_recover', code);
    });
  }

  /** @returns {Promise<object | null | {error: string}>} the proxy laymark sees in `code`, null, or an error answer after a trap */
  proxy(code) {
    return this.#guard(() => this.#json('lm_proxy', code));
  }
}

/** Hex text (0x optional, whitespace allowed) to `{bytes}`, or `{error}` with a message. */
export function parseHex(text) {
  let s = text.replace(/\s+/g, '');
  if (s.startsWith('0x') || s.startsWith('0X')) s = s.slice(2);
  if (s === '') return { error: 'Paste some bytecode first.' };
  if (s.length % 2) return { error: 'The hex has an odd number of digits.' };
  if (!/^[0-9a-fA-F]+$/.test(s)) return { error: 'That is not hex: only 0-9 and a-f are allowed.' };
  const bytes = new Uint8Array(s.length / 2);
  for (let i = 0; i < bytes.length; i++) bytes[i] = parseInt(s.slice(2 * i, 2 * i + 2), 16);
  return { bytes };
}

export function toHex(bytes) {
  let s = '';
  for (const b of bytes) s += b.toString(16).padStart(2, '0');
  return s;
}
