// Checks that the page's Content-Security-Policy allows every RPC endpoint chains.js can call,
// allows nothing else to be fetched, and that the page has no inline script or style.
// Usage: node web/test/csp.mjs
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { CHAINS } from '../site/chains.js';

const site = (name) => fileURLToPath(new URL(`../site/${name}`, import.meta.url));
const html = readFileSync(site('index.html'), 'utf8');

let failed = 0;
const check = (ok, message) => {
  if (!ok) {
    failed += 1;
    console.error(`FAIL ${message}`);
  }
};

const meta = /<meta http-equiv="Content-Security-Policy" content="([^"]+)">/.exec(html);
check(meta, 'index.html has a Content-Security-Policy meta tag');
const policy = Object.fromEntries(
  (meta?.[1] ?? '')
    .split(';')
    .map((d) => d.trim().split(/\s+/))
    .filter((d) => d[0])
    .map(([name, ...values]) => [name, values]),
);

const connect = new Set(policy['connect-src'] ?? []);
check(connect.has("'self'"), "connect-src allows 'self' (the wasm and name table)");
const origins = new Set();
for (const chain of CHAINS) {
  for (const rpc of chain.rpcs) {
    const url = new URL(rpc);
    check(url.protocol === 'https:', `${rpc} is https`);
    origins.add(url.origin);
    check(connect.has(url.origin), `connect-src allows ${url.origin} (${chain.id})`);
  }
}
for (const entry of connect) {
  if (entry !== "'self'") check(origins.has(entry), `connect-src lists ${entry}, which no chain uses`);
}

check(policy['default-src']?.join(' ') === "'none'", "default-src is 'none'");
for (const directive of ['script-src', 'style-src', 'font-src', 'img-src', 'worker-src']) {
  check(policy[directive]?.join(' ') === "'self'", `${directive} is 'self'`);
}

check(!/<script(?![^>]*\bsrc=)[^>]*>/i.test(html), 'index.html has no inline script');
check(!/<style[\s>]/i.test(html), 'index.html has no inline style element');
check(!/\sstyle="/i.test(html), 'index.html has no style attribute');
check(!/\son[a-z]+="/i.test(html), 'index.html has no inline event handler');

if (failed) process.exit(1);
console.log(`csp ok: ${origins.size} RPC origins match connect-src`);
