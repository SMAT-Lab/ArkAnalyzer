const fs = require('fs');
const { execFileSync } = require('child_process');

const goldenPath = process.argv[2];
const bin = process.argv[3];
const file = process.argv[4];
const scriptKind = process.argv[5] || '3';
const etsOpts = process.argv[6] || (file.endsWith('.ets') ? 'rust/crates/arkanalyzer-parser/tests/fixtures/ets_options.json' : '');

const golden = JSON.parse(fs.readFileSync(goldenPath, 'utf8'));
const binArgs = etsOpts ? [file, scriptKind, etsOpts] : [file, scriptKind];
const out = execFileSync(bin, binArgs, { maxBuffer: 1024 * 1024 * 256 }).toString();
const rust = JSON.parse(out);

let diffs = [];
function cmp(g, r, path) {
    if (diffs.length >= 12) return;
    if (g.kind !== r.kind) {
        diffs.push(`${path}: kind ${g.kind} vs ${r.kind}`);
        return;
    }
    if (g.pos !== r.pos || g.end !== r.end) {
        diffs.push(`${path}(k${g.kind}): pos/end ${g.pos}..${g.end} vs ${r.pos}..${r.end}`);
    }
    if (g.flags !== r.flags) {
        diffs.push(`${path}(k${g.kind}): flags ${g.flags} vs ${r.flags}`);
    }
    const gc = g.children || [];
    const rc = r.children || [];
    if (gc.length !== rc.length) {
        diffs.push(`${path}(k${g.kind}): children ${gc.length} vs ${rc.length} [${gc.map((c) => c.kind)}] vs [${rc.map((c) => c.kind)}]`);
    }
    if (!gc.length && !rc.length) {
        if ((g.text ?? '') !== (r.text ?? '')) {
            diffs.push(`${path}(k${g.kind}): text ${JSON.stringify(g.text)} vs ${JSON.stringify(r.text)}`);
        }
    }
    const n = Math.min(gc.length, rc.length);
    for (let i = 0; i < n; i++) cmp(gc[i], rc[i], `${path}/${i}`);
}
cmp(golden.ast, rust, '');
function count(o) {
    let n = 1;
    if (o.children) for (const c of o.children) n += count(c);
    return n;
}
console.log(JSON.stringify({ goldenNodes: count(golden.ast), rustNodes: count(rust), diffs: diffs.length }));
for (const d of diffs) console.log('DIFF', d);
