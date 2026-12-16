const fs = require('fs');
const path = require('path');
require('../../../lib');
const { modifiers2stringArray, modifierKind2Enum, ModifierType } = require('../../../lib/core/model/ArkBaseModel');
const ts = require('ohos-typescript');

const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

const masks = [0, 1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536, 0xffff, 0x1ffff, 5, 24, 16384 | 8, 16 | 4 | 1];
for (const m of masks) rec({ op: 'mod2str', modifiers: m }, modifiers2stringArray(m));

const kinds = [ts.SyntaxKind.AbstractKeyword, ts.SyntaxKind.AccessorKeyword, ts.SyntaxKind.AsyncKeyword, ts.SyntaxKind.ConstKeyword, ts.SyntaxKind.DeclareKeyword, ts.SyntaxKind.DefaultKeyword, ts.SyntaxKind.ExportKeyword, ts.SyntaxKind.InKeyword, ts.SyntaxKind.PrivateKeyword, ts.SyntaxKind.ProtectedKeyword, ts.SyntaxKind.PublicKeyword, ts.SyntaxKind.ReadonlyKeyword, ts.SyntaxKind.OutKeyword, ts.SyntaxKind.OverrideKeyword, ts.SyntaxKind.StaticKeyword, ts.SyntaxKind.TypeKeyword, ts.SyntaxKind.LazyKeyword];
for (const k of kinds) rec({ op: 'kind2enum', kind: k }, modifierKind2Enum(k));

const outDir = path.join(__dirname, '..', '..', 'research', 'modifiers-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);