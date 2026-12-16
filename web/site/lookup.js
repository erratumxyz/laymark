// Reads a contract from a chain and recovers its layout, following proxies the way the laymark
// command line does (src/analyze.rs): up to three proxies in a row, each implementation read from
// the proxy's own storage slot, or from its beacon.
//
// `rpc` is the object from rpc.js; `engine` has `proxy(code)` and `recover(code)` (the worker
// client). Both are passed in so the logic can be tested without a browser.

import { toHex } from './engine.js';

export const MAX_HOPS = 3;
const BEACON_SELECTOR = '0x5c60da1b'; // implementation()

const KINDS = {
  minimal: 'an EIP-1167 minimal proxy',
  eip1967: 'an EIP-1967 proxy',
  eip1822: 'an EIP-1822 proxy',
  open_zeppelin: 'an OpenZeppelin (pre-EIP-1967) proxy',
  beacon: 'an EIP-1967 beacon proxy',
  eip7702: 'an EIP-7702 delegation',
  diamond: 'a diamond-style proxy',
  delegatecall: 'a delegatecall forwarder',
};
export const kindText = (kind) => KINDS[kind] ?? `a proxy (${kind})`;

const addressHex = (bytes) => `0x${toHex(bytes)}`;
const isZero = (bytes) => bytes.every((b) => b === 0);

/** A storage slot without its leading zeros, long ones shortened: 0x0, 0x7050…f8c3. */
export function shortSlot(slot) {
  const h = slot.replace(/^0x/, '').replace(/^0+/, '');
  if (h === '') return '0x0';
  return h.length > 12 ? `0x${h.slice(0, 4)}…${h.slice(-4)}` : `0x${h}`;
}

function parseAddress(a) {
  const h = a.replace(/^0x/, '');
  if (!/^[0-9a-fA-F]{40}$/.test(h)) throw new Error(`bad address ${a}`);
  return Uint8Array.from(h.match(/../g).map((b) => parseInt(b, 16)));
}

/** The implementation address, from the chain; null when it is empty or cannot be traced. */
async function resolve(rpc, here, p) {
  let target;
  const src = p.source;
  if (!src) return null;
  if (src.fixed) {
    target = parseAddress(src.fixed);
  } else if (src.slot) {
    const word = await rpc.storage(here, src.slot.slot);
    const off = src.slot.offset;
    target = word.slice(Math.max(0, 32 - (off + 20)), Math.max(0, 32 - off));
    if (target.length !== 20) return null;
    if (isZero(target)) return null;
  } else {
    return null;
  }
  if (p.kind === 'beacon') {
    const w = await rpc.call(addressHex(target), BEACON_SELECTOR);
    if (w.length < 32) return null;
    const a = w.slice(12, 32);
    return isZero(a) ? null : a;
  }
  return target;
}

function fixedTarget(p) {
  const src = p.source;
  if (src?.fixed && p.kind !== 'beacon') return parseAddress(src.fixed);
  return null;
}

/** The note for a proxy that was not followed. `onChain` is false for pasted code. */
function looksLike(p, target, onChain) {
  const kind = kindText(p.kind);
  if (target) {
    const tail = onChain
      ? 'turn on "Follow proxies" or look up that address'
      : 'look that address up instead';
    return `looks like ${kind}; implementation ${addressHex(target)}; ${tail}`;
  }
  if (p.kind === 'diamond') {
    return `looks like ${kind}: it picks a target per function selector, so there is no single implementation to follow`;
  }
  const src = p.source;
  const lookUp = 'look the contract up by address to read it';
  if (src?.slot) {
    const slot = shortSlot(src.slot.slot);
    if (onChain) {
      return p.kind === 'beacon'
        ? `looks like ${kind}, but its beacon (slot ${slot}) is empty or names no implementation`
        : `looks like ${kind}, but its implementation slot ${slot} is empty or not an address`;
    }
    return p.kind === 'beacon'
      ? `looks like ${kind}; its beacon address is in storage slot ${slot}, which names the implementation, so ${lookUp}`
      : `looks like ${kind}; its implementation address is in storage slot ${slot}, so ${lookUp}`;
  }
  if (src?.fixed && p.kind === 'beacon') {
    return onChain
      ? `looks like ${kind}, but its beacon ${src.fixed} names no implementation`
      : `looks like ${kind}; its beacon ${src.fixed} names the implementation, so ${lookUp}`;
  }
  return `looks like ${kind}; laymark could not trace where it forwards to`;
}

async function readCode(rpc, address) {
  const code = await rpc.code(address);
  if (code.length === 0) {
    throw new Error(
      `no code at ${address}: it is a wallet (an externally owned account), or a contract that was never deployed or has self-destructed`,
    );
  }
  return code;
}

/**
 * Runs one analysis.
 *
 * @param {object} args
 * @param {Uint8Array} args.code the code to analyse, or null to read it from `rpc` at `address`
 * @param {string} [args.address] lowercase 0x address, with `rpc`
 * @param {object} [args.rpc]
 * @param {boolean} args.follow follow proxies (needs `rpc`)
 * @param {object} args.engine
 * @returns {Promise<{ok: true, code: Uint8Array, at: string|null, notes: string[], hops: object[], layout: object, stoppedAtProxy: boolean} | {ok: false, error: string}>}
 */
export async function analyse({ code, address, rpc, follow, engine }) {
  const notes = [];
  const hops = [];
  let stoppedAtProxy = false;
  let here = rpc && address ? address : null;
  try {
    if (!code) code = await readCode(rpc, here);
    for (let hop = 0; hop <= MAX_HOPS; hop++) {
      const p = await engine.proxy(code);
      if (p?.error) return { ok: false, error: p.error };
      if (!p) break;
      let target;
      if (here) {
        try {
          target = await resolve(rpc, here, p);
        } catch (e) {
          if (!follow) {
            notes.push(`looks like ${kindText(p.kind)}; reading its implementation failed: ${e.message}`);
            stoppedAtProxy = true;
            break;
          }
          throw e;
        }
      } else {
        target = fixedTarget(p);
      }
      if (p.kind === 'eip7702' && !(follow && here)) {
        const to = target ? addressHex(target) : '';
        return {
          ok: false,
          error: here
            ? `The account is an EIP-7702 wallet that delegates to ${to}. Look up that address, or turn on "Follow proxies".`
            : `The code is an EIP-7702 delegation to ${to}, not a contract. Analyse that address's code instead.`,
        };
      }
      if (!follow) {
        notes.push(looksLike(p, target, Boolean(here)));
        stoppedAtProxy = true;
        break;
      }
      if (!here || !target) {
        notes.push(`not followed: ${looksLike(p, target, true)}`);
        stoppedAtProxy = true;
        break;
      }
      if (hop === MAX_HOPS) {
        notes.push(
          `stopped after following ${MAX_HOPS} proxies in a row; the last implementation is ${addressHex(target)}`,
        );
        stoppedAtProxy = true;
        break;
      }
      const to = addressHex(target);
      try {
        code = await readCode(rpc, to);
      } catch (e) {
        throw new Error(`the proxy's implementation: ${e.message}`);
      }
      hops.push({ kind: p.kind, from: here, to });
      here = to;
    }
    const layout = await engine.recover(code);
    if (layout.error) return { ok: false, error: layout.error };
    if (layout.variables.length === 0 && !stoppedAtProxy && !layout.truncated) {
      notes.push('no storage variables found');
    }
    return { ok: true, code, at: here, notes, hops, layout, stoppedAtProxy };
  } catch (e) {
    return { ok: false, error: e.message };
  }
}
