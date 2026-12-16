const fs = require('fs');
const path = require('path');
const H = require('../../../lib/utils/HashUtils');

function units(s) {
    const u = [];
    for (let i = 0; i < s.length; i++) u.push(s.charCodeAt(i));
    return u;
}

const strs = [
    '', 'a', 'abc', 'hello world', 'MyClass_method', '/a/b/c.ets',
    '你好世界', '中文标识符', '😀', '😀🎉', 'a😀b', '🎉x',
    String.fromCharCode(0xd800), String.fromCharCode(0xdc00),
    String.fromCharCode(0xd800, 0xd800), String.fromCharCode(0xd800) + 'a',
    'a' + String.fromCharCode(0xdc00), String.fromCharCode(0xdbff, 0xdfff),
    'The quick brown fox jumps over the lazy dog',
    'x'.repeat(200), 'Ωμέγα', 'café', 'ñ', '🎉'.repeat(50),
];

const cases = [];
for (const s of strs) cases.push({ op: 'str', units: units(s) });

const nums = [0, 1, 2, 7, 42, 255, 65535, 0xdeadbeef, 0xffffffff, 0x80000000, 123456789, 0x9e3779b9];
for (const seed of nums) for (const value of nums) cases.push({ op: 'combine', seed, value });
for (const seed of nums) {
    cases.push({ op: 'optU32', seed, value: null });
    for (const value of nums) cases.push({ op: 'optU32', seed, value });
}
for (const seed of nums) {
    cases.push({ op: 'optStr', seed, units: null });
    cases.push({ op: 'optStr', seed, units: [] });
    for (const s of strs) cases.push({ op: 'optStr', seed, units: units(s) });
}

const results = cases.map((c) => {
    if (c.op === 'str') return H.hashString32(String.fromCharCode(...c.units));
    if (c.op === 'combine') return H.hashCombineU32(c.seed, c.value);
    if (c.op === 'optU32') return H.hashCombineOptionalU32(c.seed, c.value === null ? undefined : c.value);
    if (c.op === 'optStr') return H.hashCombineOptionalString(c.seed, c.units === null ? undefined : String.fromCharCode(...c.units));
    throw new Error('bad op ' + c.op);
});

const outDir = path.join(__dirname, '..', '..', 'research', 'hash-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'cases.json'), JSON.stringify(cases));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('cases', cases.length, '->', outDir);