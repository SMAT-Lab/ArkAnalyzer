const fs = require('fs');
const path = require('path');
const { Canonicalizer } = require('../../../lib/utils/Canonicalizer');

const ops = [];
for (let i = 0; i < 3000; i++) ops.push({ op: 'getId', hash: i % 50, value: i });
for (let i = 0; i < 3000; i += 7) ops.push({ op: 'getExistingId', hash: i % 50, value: i });
for (let i = 0; i < 3000; i += 11) ops.push({ op: 'getExistingId', hash: i % 50, value: i + 100000 });
for (let i = 0; i < 3000; i += 13) ops.push({ op: 'get', id: i });
for (let i = 0; i < 3000; i += 17) ops.push({ op: 'removeAt', id: i });
for (let i = 0; i < 3000; i += 17) ops.push({ op: 'getId', hash: i % 50, value: i });
for (let i = 0; i < 2000; i++) ops.push({ op: 'getId', hash: 10000 + i, value: i });
ops.push({ op: 'getStats' });
ops.push({ op: 'size' });
for (let i = 0; i < 3000; i += 23) ops.push({ op: 'get', id: i });
for (let i = 0; i < 2000; i += 31) ops.push({ op: 'getExistingId', hash: 10000 + i, value: i });

const c = new Canonicalizer((item) => item.hash, (a, b) => a.value === b.value);
const results = ops.map((o) => {
    if (o.op === 'getId') return c.getId({ hash: o.hash, value: o.value });
    if (o.op === 'getExistingId') return c.getExistingId({ hash: o.hash, value: o.value });
    if (o.op === 'get') { const v = c.get(o.id); return v === undefined ? null : { hash: v.hash, value: v.value }; }
    if (o.op === 'removeAt') { c.removeAt(o.id); return null; }
    if (o.op === 'size') return c.size();
    if (o.op === 'getStats') { const s = c.getStats(); return { size: s.size, bucketCount: s.bucketCount, collisionCount: s.collisionCount, maxChainLength: s.maxChainLength }; }
    throw new Error('bad op');
});

const outDir = path.join(__dirname, '..', '..', 'research', 'canon-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);