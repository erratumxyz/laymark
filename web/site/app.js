import { CHAINS, EXAMPLES, chainById } from './chains.js';
import { isAddress, rpcFor } from './rpc.js';
import { analyse, kindText, shortSlot } from './lookup.js';
import { parseHex, toHex } from './engine.js';
import { startEngine } from './client.js';
import EXAMPLE_CODE from './example.js';

const $ = (id) => document.getElementById(id);
const form = $('form');
const chainSel = $('chain');
const addressIn = $('address');
const followBox = $('follow');
const codeIn = $('code');
const goBtn = $('go');
const statusEl = $('status');
const resultEl = $('result');
const errorEl = $('error');
const doneEl = $('done');
const savedEl = $('saved');

const engine = startEngine();
let lastMs = 0;
const timed = {
  proxy: (code) => engine.proxy(code),
  async recover(code) {
    const t0 = performance.now();
    const out = await engine.recover(code);
    lastMs = performance.now() - t0;
    return out;
  },
};

// ---- small helpers -------------------------------------------------------------------------

function el(tag, props = {}, ...kids) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'class') node.className = v;
    else if (k === 'text') node.textContent = v;
    else node.setAttribute(k, v);
  }
  node.append(...kids);
  return node;
}

const plural = (n, one, many) => `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;
// A note becomes a sentence. The name "laymark" stays lowercase, as everywhere else.
const sentence = (s) => {
  const t = s.startsWith('laymark') ? s : s.charAt(0).toUpperCase() + s.slice(1);
  return /[.!?]$/.test(t) ? t : `${t}.`;
};

async function sha256Hex(bytes) {
  if (!globalThis.crypto?.subtle) return null;
  const digest = await crypto.subtle.digest('SHA-256', bytes);
  return toHex(new Uint8Array(digest));
}

// ---- pasted code kept in this browser, keyed by its hash ----------------------------------

const STORE = 'laymark.code.v1';
const KEEP = 8;

function savedList() {
  try {
    const list = JSON.parse(localStorage.getItem(STORE) ?? '[]');
    return Array.isArray(list) ? list.filter((e) => e && typeof e.hash === 'string' && typeof e.hex === 'string') : [];
  } catch {
    return [];
  }
}

function saveCode(hash, hex) {
  const list = [{ hash, hex }, ...savedList().filter((e) => e.hash !== hash)].slice(0, KEEP);
  for (let n = list.length; n > 0; n--) {
    try {
      localStorage.setItem(STORE, JSON.stringify(list.slice(0, n)));
      break;
    } catch {
      // Storage is full or off: keep fewer, then give up. The link still carries the hash.
    }
  }
  refreshSaved();
}

function refreshSaved() {
  savedEl.hidden = savedList().length === 0;
}

$('forget').addEventListener('click', () => {
  try {
    localStorage.removeItem(STORE);
  } catch {
    // Nothing to forget if storage is off.
  }
  refreshSaved();
});

// ---- the URL fragment ----------------------------------------------------------------------
//   #ethereum/0x...            an address on a chain (add ?follow=0 to leave proxies alone)
//   #code=sha256:<64 hex>      pasted bytecode, by hash; the code itself never goes in the link

function parseFragment(hash) {
  const text = hash.replace(/^#/, '');
  if (!text) return null;
  const [path, query = ''] = text.split('?');
  const code = /^code=sha256:([0-9a-fA-F]{64})$/.exec(path);
  if (code) return { kind: 'code', hash: code[1].toLowerCase() };
  const [chain, address, ...rest] = path.split('/');
  if (rest.length || !address) return { kind: 'bad' };
  return {
    kind: 'address',
    chain,
    address,
    follow: new URLSearchParams(query).get('follow') !== '0',
  };
}

function fragmentFor(job) {
  if (job.kind === 'code') return `code=sha256:${job.hash}`;
  return `${job.chain.id}/${job.address}${job.follow ? '' : '?follow=0'}`;
}

const pageUrl = () => location.href.split('#')[0];
const setFragment = (frag) => history.replaceState(null, '', `${pageUrl()}#${frag}`);

// ---- form state ----------------------------------------------------------------------------

for (const c of CHAINS) chainSel.append(el('option', { value: c.id, text: c.name }));

function mode() {
  return form.elements.mode.value;
}
function setMode(m) {
  form.elements.mode.value = m;
  $('pane-address').hidden = m !== 'address';
  $('pane-code').hidden = m !== 'code';
}
form.elements.mode.forEach((r) => r.addEventListener('change', () => setMode(mode())));

// "Try USDC (a proxy), WETH (a plain contract) or WBNB (on BNB Smart Chain)." Each name is a
// link to the same fragment a shared link uses, so it works open in a new tab too.
const exampleBox = $('examples');
EXAMPLES.forEach((ex, i) => {
  const link = el('a', { href: `#${ex.chain}/${ex.address.toLowerCase()}`, text: ex.label });
  link.addEventListener('click', (e) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button) return;
    e.preventDefault();
    setMode('address');
    chainSel.value = ex.chain;
    addressIn.value = ex.address.toLowerCase();
    followBox.checked = true;
    start();
  });
  const last = i === EXAMPLES.length - 1;
  const sep = last ? '.' : i === EXAMPLES.length - 2 ? ' or ' : ', ';
  exampleBox.append(link, ` (${ex.note})${sep}`);
});

$('use-example-code').addEventListener('click', () => {
  codeIn.value = `0x${EXAMPLE_CODE}`;
  start();
});

// ---- running -------------------------------------------------------------------------------

let current = 0; // the run whose answer is still wanted
let lastJson = '';
let lastLink = '';
let expectedHash = null; // the hash a shared link asked for

function busy(text) {
  goBtn.disabled = true;
  statusEl.textContent = text;
}
function idle() {
  goBtn.disabled = false;
  statusEl.textContent = '';
}

const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

/** On a phone or a short window the form fills the screen, so an answer below it looks like nothing happened. */
function reveal() {
  const top = resultEl.getBoundingClientRect().top;
  if (top > window.innerHeight * 0.6 || top < 0) {
    resultEl.scrollIntoView({ behavior: reduceMotion.matches ? 'auto' : 'smooth', block: 'start' });
  }
}

const ADDRESS = /0x[0-9a-fA-F]{40}(?![0-9a-fA-F])/g;

/** The text as nodes, with each contract address in the mono font. Everything goes in as text, never as HTML. */
function withAddresses(text) {
  const parts = [];
  let last = 0;
  for (const m of text.matchAll(ADDRESS)) {
    parts.push(text.slice(last, m.index), el('code', { text: m[0] }));
    last = m.index + m[0].length;
  }
  parts.push(text.slice(last));
  return parts;
}

function showError(message) {
  resultEl.hidden = false;
  doneEl.hidden = true;
  errorEl.hidden = false;
  $('error-text').replaceChildren(...withAddresses(sentence(message)));
  reveal();
}

function clearResult() {
  resultEl.hidden = true;
  errorEl.hidden = true;
  doneEl.hidden = true;
}

function start() {
  form.requestSubmit();
}

/** Drops whatever run is in flight, so a late answer cannot overwrite what the page shows now. */
function cancel() {
  current++;
  idle();
}

form.addEventListener('submit', (e) => {
  e.preventDefault();
  cancel();
  if (mode() === 'address') runAddress();
  else runCode();
});

async function runAddress() {
  const chain = chainById(chainSel.value);
  const address = addressIn.value.trim().toLowerCase();
  if (!isAddress(address)) {
    // Past 64 characters it cannot be a mistyped address (one digit too many is still short).
    const looksLikeCode = address.length > 64 && /^(0x)?[0-9a-f\s]+$/.test(address);
    showError(
      looksLikeCode
        ? 'That looks like bytecode, not an address. Use the Bytecode tab to analyse it.'
        : 'Enter a contract address: 0x followed by 40 hex digits.',
    );
    return;
  }
  const follow = followBox.checked;
  const token = ++current;
  setFragment(fragmentFor({ kind: 'address', chain, address, follow }));
  busy(`Reading ${chain.name}…`);
  const out = await analyse({ code: null, address, rpc: rpcFor(chain), follow, engine: timed });
  if (token !== current) return;
  idle();
  if (!out.ok) return showError(out.error);
  show(out, { kind: 'address', chain, address, follow });
}

async function runCode() {
  const text = codeIn.value;
  if (isAddress(text.trim())) {
    showError('That is an address, not bytecode. Use the Address tab to look it up.');
    return;
  }
  const parsed = parseHex(text);
  if (parsed.error) {
    showError(parsed.error);
    return;
  }
  const token = ++current;
  const hash = await sha256Hex(parsed.bytes);
  if (token !== current) return;
  if (hash) {
    saveCode(hash, toHex(parsed.bytes));
    setFragment(fragmentFor({ kind: 'code', hash }));
  }
  busy('Analysing…');
  const out = await analyse({ code: parsed.bytes, follow: false, engine: timed });
  if (token !== current) return;
  idle();
  if (!out.ok) return showError(out.error);
  const note = expectedHash && hash && hash !== expectedHash ? 'This is not the bytecode the link was made for.' : null;
  show(out, { kind: 'code', hash }, note);
}

// ---- rendering -----------------------------------------------------------------------------

function selectorCell(list, label) {
  const td = el('td', { 'data-label': label });
  if (list.length === 0) {
    td.append(el('span', { class: 'none', text: 'none found' }));
    return td;
  }
  const wrap = el('div', { class: 'sels' });
  const SHOWN = 3;
  const extra = [];
  list.forEach((sel, i) => {
    const c = el('code', { text: sel });
    if (i >= SHOWN) {
      c.hidden = true;
      extra.push(c);
    }
    wrap.append(c);
  });
  if (extra.length) {
    const more = el('button', { type: 'button', class: 'more', 'aria-expanded': 'false', text: `+${extra.length} more` });
    more.addEventListener('click', () => {
      const open = more.getAttribute('aria-expanded') !== 'true';
      for (const c of extra) c.hidden = !open;
      more.setAttribute('aria-expanded', String(open));
      more.textContent = open ? 'show fewer' : `+${extra.length} more`;
    });
    wrap.append(more);
  }
  td.append(wrap);
  return td;
}

function slotCell(slot) {
  const td = el('td', { 'data-label': 'slot' });
  const short = shortSlot(slot);
  if (short === slot) {
    td.append(el('code', { text: slot }));
    return td;
  }
  const b = el('button', { type: 'button', class: 'slot', title: 'Show the full 32-byte slot', text: short });
  let full = false;
  b.addEventListener('click', () => {
    full = !full;
    b.textContent = full ? slot : short;
  });
  td.append(b);
  return td;
}

function row(v) {
  const tr = el('tr');
  tr.append(
    slotCell(v.slot),
    el('td', { class: 'num', 'data-label': 'offset', text: String(v.offset) }),
    el('td', { class: 'num', 'data-label': 'width', text: String(v.width) }),
    el('td', { 'data-label': 'kind', text: v.kind }),
    selectorCell(v.readers, 'readers'),
    selectorCell(v.writers, 'writers'),
  );
  return tr;
}

function show(out, job, extraNote) {
  const vars = out.layout.variables;
  const summary = $('summary');
  const ms = Math.max(1, Math.round(lastMs));
  summary.replaceChildren(
    `${plural(vars.length, 'storage variable', 'storage variables')} in ${plural(out.code.length, 'byte', 'bytes')} of code`,
  );
  if (job.kind === 'address') summary.append(' at ', el('code', { text: out.at }), ` on ${job.chain.name}`);
  summary.append(`, recovered in ${ms}\u00a0ms.`);

  const notes = $('notes');
  notes.replaceChildren();
  const add = (text, warn = false) => notes.append(el('li', { class: warn ? 'warn' : '', text }));
  for (const h of out.hops) {
    const link = (a) => el('a', { href: `#${job.chain.id}/${a}` }, el('code', { text: a }));
    notes.append(el('li', {}, `Followed ${kindText(h.kind)} at `, link(h.from), ' to its implementation ', link(h.to), '.'));
  }
  for (const n of out.notes) add(sentence(n));
  if (out.layout.truncated) {
    add('The analysis ran out of budget on this code, so the list may be incomplete.', true);
  }
  if (extraNote) add(extraNote, true);

  const rows = $('rows');
  rows.replaceChildren(...vars.map(row));
  $('layout').parentElement.hidden = vars.length === 0;
  $('empty').hidden = vars.length !== 0;
  $('empty').textContent = 'No storage variables found.';

  lastJson = JSON.stringify(vars, null, 2);
  lastLink = job.kind === 'code' && !job.hash ? '' : `${pageUrl()}#${fragmentFor(job)}`;
  $('copy-link').hidden = lastLink === '';
  $('copy-status').textContent = '';

  resultEl.hidden = false;
  errorEl.hidden = true;
  doneEl.hidden = false;
  reveal();
}

async function copy(text, what) {
  const status = $('copy-status');
  try {
    await navigator.clipboard.writeText(text);
    status.textContent = `${what} copied.`;
  } catch {
    status.textContent = 'The browser did not allow copying here.';
  }
  setTimeout(() => {
    status.textContent = '';
  }, 2500);
}
$('copy-link').addEventListener('click', () => copy(lastLink, 'Link'));
$('copy-json').addEventListener('click', () => copy(lastJson, 'JSON'));

// ---- opening a shared link -----------------------------------------------------------------

function route() {
  cancel();
  const frag = parseFragment(location.hash);
  expectedHash = null;
  if (!frag) return;
  if (frag.kind === 'bad') {
    showError('This link is not one this page made.');
    return;
  }
  if (frag.kind === 'address') {
    const chain = chainById(frag.chain);
    if (!chain || !isAddress(frag.address)) {
      showError('This link names a chain or an address this page does not recognise.');
      return;
    }
    setMode('address');
    chainSel.value = chain.id;
    addressIn.value = frag.address.toLowerCase();
    followBox.checked = frag.follow;
    start();
    return;
  }
  setMode('code');
  expectedHash = frag.hash;
  const hit = savedList().find((e) => e.hash === frag.hash);
  if (hit) {
    codeIn.value = `0x${hit.hex}`;
    start();
  } else {
    clearResult();
    codeIn.value = '';
    statusEl.textContent = `This link is for bytecode with SHA-256 ${frag.hash}. Paste that bytecode and press Recover layout.`;
  }
}

window.addEventListener('hashchange', route);
refreshSaved();
route();
