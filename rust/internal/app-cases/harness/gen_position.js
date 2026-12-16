const fs = require('fs');
const path = require('path');
const P = require('../../../lib/core/base/Position');

const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

const vals = [0, 1, 2, 100, 65535, 65536, 70000, 1000000];
for (const l of vals) for (const c of vals) {
    rec({ op: 'setLineCol', line: l, col: c }, P.setLineCol(l, c));
}
for (const l of vals) for (const c of vals) {
    const lc = P.setLineCol(l, c);
    rec({ op: 'getLineNo', packed: lc }, P.getLineNo(lc));
    rec({ op: 'getColNo', packed: lc }, P.getColNo(lc));
    const p = new P.LineColPosition(l, c);
    rec({ op: 'lineColPos', line: l, col: c }, { line: p.getLineNo(), col: p.getColNo() });
}
for (const fl of [0, 1, 5, 65535, 70000]) for (const ll of [0, 1, 9, 65535]) {
    const fp = new P.FullPosition(fl, 1, ll, 80);
    rec({ op: 'fullPos', fl, fc: 1, ll, lc: 80 }, { fl: fp.getFirstLine(), fc: fp.getFirstCol(), ll: fp.getLastLine(), lc: fp.getLastCol() });
}
const lineStarts = [0, 10, 25, 40, 100];
for (const off of [0, 5, 10, 24, 25, 39, 40, 99, 100, 150]) {
    const p = P.LineColPosition.buildFromNode({ getStart: () => off }, { getLineStarts: () => lineStarts });
    rec({ op: 'buildLineCol', lineStarts, offset: off }, { line: p.getLineNo(), col: p.getColNo() });
    const fp = P.FullPosition.buildFromNode({ getStart: () => off, getEnd: () => off + 3 }, { getLineStarts: () => lineStarts });
    rec({ op: 'buildFull', lineStarts, start: off, end: off + 3 }, { fl: fp.getFirstLine(), fc: fp.getFirstCol(), ll: fp.getLastLine(), lc: fp.getLastCol() });
}
const left = new P.FullPosition(1, 2, 3, 4);
const right = new P.FullPosition(5, 6, 7, 8);
const m = P.FullPosition.merge(left, right);
rec({ op: 'merge' }, { fl: m.getFirstLine(), fc: m.getFirstCol(), ll: m.getLastLine(), lc: m.getLastCol() });

const outDir = path.join(__dirname, '..', '..', 'research', 'position-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);