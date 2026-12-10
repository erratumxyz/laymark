// Line server around sevm 0.7.4 (published dist): one hex runtime code per line in, one JSON
// array of {slot, offset, width, kind} per line out. sevm keys storage variables by slot
// without byte offsets, so each variable is reported as a full word, and mappings as maps.
import { Contract } from './package/dist/src/index.js';
import readline from 'node:readline';
const pad = (n) => '0x' + BigInt(n).toString(16).padStart(64, '0');
function analyse(hex) {
  const res = [];
  try {
    const c = new Contract(hex.trim());
    for (const [loc] of c.variables) res.push({ slot: pad(loc), offset: 0, width: 32, kind: 'scalar' });
    for (const loc of Object.keys(c.mappings)) res.push({ slot: pad(loc), offset: 0, width: 32, kind: 'map' });
  } catch (_e) { /* empty answer */ }
  return res;
}
const rl = readline.createInterface({ input: process.stdin, terminal: false });
for await (const line of rl) process.stdout.write(JSON.stringify(analyse(line)) + '\n');
