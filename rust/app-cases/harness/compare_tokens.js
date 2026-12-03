const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

const goldenDir = process.argv[2];
const bin = process.argv[3];
const manifest = JSON.parse(fs.readFileSync(path.join(goldenDir, 'manifest.json'), 'utf8'));

let pass = 0;
let fail = 0;
const failures = [];
for (const m of manifest) {
    const golden = JSON.parse(fs.readFileSync(path.join(goldenDir, m.name), 'utf8'));
    let rust;
    try {
        const out = execFileSync(bin, [m.file], { maxBuffer: 1024 * 1024 * 256 }).toString();
        rust = JSON.parse(out);
    } catch (e) {
        fail++;
        failures.push({ file: m.file, error: String(e.message).slice(0, 200) });
        continue;
    }
    const g = golden.tokens;
    const r = rust.tokens;
    let diff = null;
    if (g.length !== r.length) {
        diff = `count ${g.length} vs ${r.length}`;
    } else {
        for (let i = 0; i < g.length; i++) {
            const a = g[i];
            const b = r[i];
            if (a.k !== b.k || a.tp !== b.tp || a.ep !== b.ep || (a.v ?? "") !== (b.v ?? "") || a.f !== b.f) {
                diff = `token[${i}] golden=${JSON.stringify(a)} rust=${JSON.stringify(b)}`;
                break;
            }
        }
    }
    if (diff) {
        fail++;
        failures.push({ file: m.file, tokens: g.length, diff });
    } else {
        pass++;
    }
}
console.log(JSON.stringify({ pass, fail, total: manifest.length }, null, 2));
for (const f of failures.slice(0, 20)) {
    console.log('FAIL', f.file, f.tokens || '', f.diff || f.error);
}
