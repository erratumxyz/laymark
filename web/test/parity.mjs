// Runs the wasm module on the repo's fixtures and checks every answer against the native command
// line at the same step budget. Usage: node web/test/parity.mjs <path to the native laymark>
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Engine, parseHex } from '../site/engine.js';

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '..', '..');
const dist = join(here, '..', 'dist');
const native = process.argv[2] ?? join(root, 'target', 'release', 'laymark');
const STEPS = '20000000'; // the budget web/src/lib.rs uses

const module = await WebAssembly.compile(readFileSync(join(dist, 'laymark_web.wasm')));
let nameLoads = 0;
const engine = new Engine(module, async () => {
  nameLoads++;
  return readFileSync(join(dist, 'names.bin'));
});

const files = [
  ...readdirSync(join(root, 'tests', 'fixtures'))
    .filter((f) => f.endsWith('.hex'))
    .map((f) => join(root, 'tests', 'fixtures', f)),
  join(root, 'examples', 'Packed.hex'),
];

let failed = 0;
for (const file of files) {
  const { bytes, error } = parseHex(readFileSync(file, 'utf8'));
  if (error) throw new Error(`${file}: ${error}`);
  const want = JSON.parse(execFileSync(native, ['--steps', STEPS, `@${file}`], { stdio: ['ignore', 'pipe', 'ignore'] }));
  const got = await engine.recover(bytes);
  const same = !got.error && JSON.stringify(got.variables) === JSON.stringify(want);
  if (!same) failed++;
  console.log(`${same ? 'ok  ' : 'FAIL'} ${file.slice(root.length + 1)} (${want.length} variables)`);
}

// Errors reach the page as text, never as a trap.
for (const [name, code] of [['empty', new Uint8Array(0)], ['not evm', new Uint8Array([0xef, 0x01, 0x00])], ['too large', new Uint8Array(128 * 1024 + 1)]]) {
  const got = await engine.recover(code);
  console.log(`${got.error ? 'ok  ' : 'FAIL'} ${name}: ${got.error ?? JSON.stringify(got).slice(0, 80)}`);
  if (!got.error) failed++;
}

// The proxy check behind the page's proxy following.
const usdc = parseHex(readFileSync(join(root, 'tests', 'fixtures', 'proxy_usdc.hex'), 'utf8')).bytes;
const proxy = await engine.proxy(usdc);
console.log(`${proxy?.kind ? 'ok  ' : 'FAIL'} proxy_usdc.hex is ${JSON.stringify(proxy)}`);
if (!proxy?.kind) failed++;
if ((await engine.proxy(new Uint8Array([0x00]))) !== null) {
  console.log('FAIL a lone STOP is not a proxy');
  failed++;
}

// Vyper code pulls the name tables in, once.
console.log(`${nameLoads === 1 ? 'ok  ' : 'FAIL'} name tables fetched ${nameLoads} time(s)`);
if (nameLoads !== 1) failed++;

if (failed) {
  console.error(`${failed} check(s) failed`);
  process.exit(1);
}
console.log('all checks passed');
