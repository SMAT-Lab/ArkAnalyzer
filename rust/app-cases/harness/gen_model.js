const fs = require('fs');
const path = require('path');
require('../../../lib');
const { ArkField, FieldCategory } = require('../../../lib/core/model/ArkField');
const { ArkClass, ClassCategory } = require('../../../lib/core/model/ArkClass');
const { ModifierType, modifiers2stringArray } = require('../../../lib/core/model/ArkBaseModel');

const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

for (const c of [ClassCategory.CLASS, ClassCategory.STRUCT, ClassCategory.INTERFACE, ClassCategory.ENUM, ClassCategory.TYPE_LITERAL, ClassCategory.OBJECT]) {
    const cls = new ArkClass();
    cls.setCategory(c);
    rec({ op: 'classCategory', category: c }, cls.getCategory());
}
for (const c of [FieldCategory.PROPERTY_DECLARATION, FieldCategory.PROPERTY_ASSIGNMENT, FieldCategory.SHORT_HAND_PROPERTY_ASSIGNMENT, FieldCategory.SPREAD_ASSIGNMENT, FieldCategory.PROPERTY_SIGNATURE, FieldCategory.ENUM_MEMBER, FieldCategory.INDEX_SIGNATURE, FieldCategory.GET_ACCESSOR, FieldCategory.PARAMETER_PROPERTY]) {
    const f = new ArkField();
    f.setCategory(c);
    rec({ op: 'fieldCategory', category: c }, f.getCategory());
}
for (const q of [true, false]) for (const e of [true, false]) {
    const f = new ArkField();
    f.setQuestionToken(q);
    f.setExclamationToken(e);
    rec({ op: 'fieldTokens', question: q, exclamation: e }, { q: f.getQuestionToken(), e: f.getExclamationToken() });
}
for (const m of [0, ModifierType.PUBLIC, ModifierType.PRIVATE, ModifierType.PROTECTED, ModifierType.STATIC, ModifierType.READONLY, ModifierType.EXPORT | ModifierType.DECLARE, ModifierType.STATIC | ModifierType.READONLY]) {
    const f = new ArkField();
    f.setModifiers(m);
    rec({ op: 'fieldModifiers', modifiers: m }, { mod: f.getModifiers(), isStatic: f.isStatic(), isReadonly: f.isReadonly(), isExport: f.isExport(), isDeclare: f.isDeclare(), strs: modifiers2stringArray(f.getModifiers()) });
}
const f2 = new ArkField();
f2.addModifier(ModifierType.PUBLIC);
f2.addModifier(ModifierType.STATIC);
f2.removeModifier(ModifierType.PUBLIC);
rec({ op: 'fieldAddRemove' }, { mod: f2.getModifiers(), isStatic: f2.isStatic() });

const outDir = path.join(__dirname, '..', '..', 'research', 'model-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);