const fs = require('fs');
const path = require('path');
require('../../../lib');
const ts = require('ohos-typescript');
const T = require('../../../lib/core/base/Type');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const { tsNode2Type } = require('../../../lib/core/model/builder/builderUtils');
const { ArkClass } = require('../../../lib/core/model/ArkClass');
const { ArkMethod } = require('../../../lib/core/model/ArkMethod');
const { ArkField } = require('../../../lib/core/model/ArkField');
const { ClassSignature } = require('../../../lib/core/model/ArkSignature');

const reg = SignatureCanonicalizerRegistry.getInstance();
const ops = [];
const golden = [];

function makeCtx(spec) {
    const classIds = (spec.classGenericNames || []).map((n, i) => T.GenericType.getOrCreate(n, undefined, undefined, i));
    const classSig = new ClassSignature('CtxClass', 1, undefined);
    const cls = new ArkClass(1, undefined, classSig);
    if (classIds.length) cls.setGenericsTypeIDs(classIds);
    reg.classSigCanonicalizer.setModel(cls.getClassSigID(), cls);
    if (spec.kind === 'class') return cls;
    if (spec.kind === 'method') {
        const methodIds = (spec.methodGenericNames || []).map((n, i) => T.GenericType.getOrCreate(n, undefined, undefined, i));
        const mtd = new ArkMethod();
        mtd.setDeclaringArkClass(cls);
        if (methodIds.length) mtd.setGenericTypeIDs(methodIds);
        return mtd;
    }
    const fld = new ArkField();
    fld.setDeclaringArkClass(cls);
    return fld;
}

function snap(id) {
    const t = T.resolveChild(id);
    return { str: t.toString(), unclear: t.isUnclear() };
}

function addAnnot(text, spec) {
    const src = `type __X = ${text};`;
    const sf = ts.createSourceFile('t.ts', src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    const node = sf.statements[0].type;
    const ctx = makeCtx(spec);
    const id = tsNode2Type(node, sf, ctx);
    ops.push({ op: 'annot', text, spec });
    golden.push(snap(id));
}

function addTypeParam(text, index, spec) {
    const src = `class __C<${text}> {}`;
    const sf = ts.createSourceFile('t.ts', src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    const node = sf.statements[0].typeParameters[0];
    const ctx = makeCtx(spec);
    const id = tsNode2Type(node, sf, ctx, index);
    ops.push({ op: 'typeparam', text, index, spec });
    golden.push(snap(id));
}

const base = { kind: 'class' };
for (const a of ['number', 'string', 'any', 'void', 'never', 'bigint', 'undefined', 'boolean', 'null', 'object', 'unknown', 'symbol', 'this',
    'Object', 'Foo', 'ns.Bar', 'ns.sub.Type', 'Foo<string, number>', 'Array<string>', 'number[]', 'number[][]', 'string|number', 'string&number',
    '[number,string]', '(number)', '(string|number)[]', "'foo'", '42', '-1', 'true', 'false', '3.14', "'a\\nb'"]) {
    addAnnot(a, base);
}
const clsT = { kind: 'class', classGenericNames: ['T'] };
for (const a of ['T', 'T[]', 'Foo<T>', 'T|number']) addAnnot(a, clsT);
const mtdUT = { kind: 'method', classGenericNames: ['T'], methodGenericNames: ['U'] };
for (const a of ['U', 'T', 'U[]', 'Foo<U,T>']) addAnnot(a, mtdUT);
const fldT = { kind: 'field', classGenericNames: ['T'] };
for (const a of ['T', 'Foo<T>']) addAnnot(a, fldT);
for (const tp of ['T', 'T extends string', 'T = number', 'T extends string = number', 'T extends Foo<number>']) addTypeParam(tp, 0, base);
addTypeParam('T', 2, base);

const outDir = path.join(__dirname, '..', '..', 'research', 'ts-node2type-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(golden));
console.log('ops', ops.length, '->', outDir);
SignatureCanonicalizerRegistry.dispose();