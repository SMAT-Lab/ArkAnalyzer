const fs = require('fs');
const src = fs.readFileSync('node_modules/ohos-typescript/lib/typescript.js', 'utf8');

function bodyFrom(braceStart) {
    let depth = 0;
    for (let i = braceStart; i < src.length; i++) {
        const c = src[i];
        if (c === '{') depth++;
        else if (c === '}') {
            depth--;
            if (depth === 0) return src.slice(braceStart + 1, i);
        }
    }
    return null;
}

function sharedBody(name) {
    const idx = src.indexOf('function ' + name + '(');
    if (idx < 0) return null;
    const brace = src.indexOf('{', idx);
    return bodyFrom(brace);
}

function fieldsOf(body) {
    const fields = [];
    const re = /visit(Node2|Nodes)\(cbNode,\s*(?:cbNodes|_cbNodes|void 0)?\s*,?\s*node\.([A-Za-z0-9_]+)\)/g;
    let m;
    while ((m = re.exec(body))) {
        if (m[1] === 'Node2') fields.push([m[2], false]);
        else fields.push([m[2], true]);
    }
    return fields;
}

const tableStart = src.indexOf('var forEachChildTable = {');
const brace = src.indexOf('{', tableStart);
const tableBody = bodyFrom(brace);
const entries = [];
const problems = [];
const entryRe = /\[(\d+) \/\* ([A-Za-z0-9_]+) \*\/\]:\s*/g;
let m;
const positions = [];
while ((m = entryRe.exec(tableBody))) {
    positions.push({ kind: +m[1], name: m[2], restStart: m.index + m[0].length });
}
for (let i = 0; i < positions.length; i++) {
    const { kind, name, restStart } = positions[i];
    const end = i + 1 < positions.length ? positions[i + 1].restStart : tableBody.length;
    let segment = tableBody.slice(restStart, end);
    let body;
    if (segment.trimStart().startsWith('function')) {
        const b = segment.indexOf('{');
        body = bodyFrom2(segment, b);
    } else {
        const fnName = segment.trim().replace(/,.*$/s, '').trim();
        body = sharedBody(fnName);
        if (body === null) problems.push(kind + ' ' + name + ' missing shared ' + fnName);
    }
    if (body == null) {
        problems.push(kind + ' ' + name + ' no body');
        continue;
    }
    const fields = fieldsOf(body);
    entries.push([kind, name, fields]);
}

function bodyFrom2(s, braceStart) {
    let depth = 0;
    for (let i = braceStart; i < s.length; i++) {
        if (s[i] === '{') depth++;
        else if (s[i] === '}') {
            depth--;
            if (depth === 0) return s.slice(braceStart + 1, i);
        }
    }
    return null;
}

let out = 'pub const FOR_EACH_CHILD: &[(u16, &[(&str, bool)])] = &[\n';
for (const [kind, name, fields] of entries) {
    out += `    (${kind}, &[${fields.map(([f, a]) => `("${f}", ${a})`).join(', ')}]),\n`;
}
out += '];\n';
fs.writeFileSync('rust/crates/arkanalyzer-parser/src/for_each_child.rs', out);
console.log('entries:', entries.length, 'problems:', problems.length);
problems.slice(0, 30).forEach((p) => console.log('  ', p));
const check = [276, 277, 278, 279, 281, 282, 284, 244, 261, 211, 212, 213];
for (const k of check) {
    const e = entries.find((x) => x[0] === k);
    console.log(k, e ? e[1] : 'MISSING', e ? JSON.stringify(e[2]) : '');
}
