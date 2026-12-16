// JSON-RPC reads for one chain, straight from the browser. Each call tries the chain's endpoints in
// order and moves on when one fails, is rate limited or answers nonsense. An execution revert is
// an answer, not a failure, so it stops the walk.

const TIMEOUT_MS = 8000;
const HEX = /^0x[0-9a-fA-F]*$/;
const ADDRESS = /^0x[0-9a-fA-F]{40}$/;

export const isAddress = (s) => ADDRESS.test(s);

function hostOf(url) {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

class Revert extends Error {}

async function ask(url, method, params, fetchFn) {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), TIMEOUT_MS);
  try {
    const res = await fetchFn(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
      signal: ctl.signal,
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const body = await res.json();
    if (body.error) {
      const msg = String(body.error.message ?? 'error');
      if (method === 'eth_call' && /revert/i.test(msg)) throw new Revert(msg);
      throw new Error(msg.slice(0, 80));
    }
    if (typeof body.result !== 'string') throw new Error('no result');
    return body.result;
  } catch (e) {
    if (e instanceof Revert) throw e;
    if (e.name === 'AbortError') throw new Error('timed out');
    throw new Error(e.message || 'network error');
  } finally {
    clearTimeout(timer);
  }
}

/** @returns {{code: (a: string) => Promise<Uint8Array>, storage: (a: string, slot: string) => Promise<Uint8Array>, call: (a: string, data: string) => Promise<Uint8Array>}} */
export function rpcFor(chain, fetchFn = (...a) => fetch(...a)) {
  async function request(method, params) {
    const failures = [];
    for (const url of chain.rpcs) {
      try {
        const result = await ask(url, method, params, fetchFn);
        if (!HEX.test(result)) throw new Error('not hex');
        return result;
      } catch (e) {
        if (e instanceof Revert) throw e;
        failures.push(`${hostOf(url)}: ${e.message.replace(/\.+$/, '')}`);
      }
    }
    throw new Error(`No ${chain.name} endpoint answered. Tried ${failures.join('; ')}.`);
  }

  const bytes = (hex) => {
    const h = hex.slice(2).padStart(Math.ceil((hex.length - 2) / 2) * 2, '0');
    const out = new Uint8Array(h.length / 2);
    for (let i = 0; i < out.length; i++) out[i] = parseInt(h.slice(2 * i, 2 * i + 2), 16);
    return out;
  };

  return {
    chain,
    async code(address) {
      return bytes(await request('eth_getCode', [address, 'latest']));
    },
    /** One 32-byte storage word. */
    async storage(address, slot) {
      const word = bytes(await request('eth_getStorageAt', [address, slot, 'latest']));
      if (word.length > 32) throw new Error('storage word longer than 32 bytes');
      const out = new Uint8Array(32);
      out.set(word, 32 - word.length);
      return out;
    },
    /** The return data of an `eth_call` with `data` to `address`; a revert throws. */
    async call(address, data) {
      return bytes(await request('eth_call', [{ to: address, data }, 'latest']));
    },
  };
}
