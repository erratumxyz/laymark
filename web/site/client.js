// The page's side of worker.js: the same recover()/proxy() calls the lookup code expects, with each
// answer coming back as a promise.

export function startEngine() {
  const worker = new Worker(new URL('worker.js', import.meta.url), { type: 'module' });
  const pending = new Map();
  let next = 0;
  let dead = null;

  const fail = (message) => {
    dead = new Error(message);
    for (const p of pending.values()) p.reject(dead);
    pending.clear();
  };
  worker.onmessage = ({ data: { id, result, failure } }) => {
    const p = pending.get(id);
    if (!p) return;
    pending.delete(id);
    if (failure !== undefined) p.reject(new Error(failure));
    else p.resolve(result);
  };
  worker.onerror = () => fail('This browser could not start laymark: the analysis worker failed to load.');
  worker.onmessageerror = () => fail('This browser could not read the answer from the analysis worker.');

  const send = (op, code) =>
    new Promise((resolve, reject) => {
      if (dead) return reject(dead);
      const id = next++;
      pending.set(id, { resolve, reject });
      worker.postMessage({ id, op, code });
    });

  return {
    recover: (code) => send('recover', code),
    proxy: (code) => send('proxy', code),
  };
}
