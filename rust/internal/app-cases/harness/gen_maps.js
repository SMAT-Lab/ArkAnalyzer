const fs = require('fs');
const path = require('path');
const { IntMap } = require('../../../lib/utils/IntMap');
const { PackedSparseMap } = require('../../../lib/utils/PackedSparseMap');

function mulberry32(a) {
    return function () {
        a |= 0; a = (a + 0x6d2b79f5) | 0;
        let t = Math.imul(a ^ (a >>> 15), 1 | a);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}
const rnd = mulberry32(12345);
const ri = (n) => Math.floor(rnd() * n);

const ops = [];
const intOps = ['add', 'contains', 'addUnique', 'getAsArray', 'has'];
for (let i = 0; i < 1500; i++) {
    const op = intOps[ri(intOps.length)];
    const key = ri(40);
    const value = ri(50) - 10;
    ops.push({ m: 'int', op, key, value });
}
for (let i = 0; i < 1500; i++) {
    ops.push({ m: 'psm', op: 'getOrInsert', owner: ri(30), key: ri(60) - 5 });
}

const im = new IntMap(8, 4);
let psmCounter = 0;
const psm = new PackedSparseMap(2, 1024);
const results = ops.map((o) => {
    if (o.m === 'int') {
        if (o.op === 'add') { im.add(o.key, o.value); return null; }
        if (o.op === 'contains') return im.contains(o.key, o.value);
        if (o.op === 'addUnique') return im.addUnique(o.key, o.value);
        if (o.op === 'getAsArray') return im.getAsArray(o.key);
        if (o.op === 'has') return im.has(o.key);
    } else {
        return psm.getOrInsert(o.owner, o.key, () => ++psmCounter);
    }
    throw new Error('bad op');
});

const outDir = path.join(__dirname, '..', '..', 'research', 'maps-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, 'psmCounter', psmCounter, '->', outDir);