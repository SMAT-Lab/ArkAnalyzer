const fs = require('fs');
const path = require('path');
require('../../../lib');
const ts = require('ohos-typescript');
const T = require('../../../lib/core/base/Type');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const { tsNode2Type, buildTypeParameters, buildGenericType } = require('../../../lib/core/model/builder/builderUtils');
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

function addGeneric(annot, spec) {
    const src = `type __X = ${annot};`;
    const sf = ts.createSourceFile('t.ts', src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    const node = sf.statements[0].type;
    const ctx = makeCtx(spec);
    const typeID = tsNode2Type(node, sf, ctx);
    const resultID = buildGenericType(typeID, ctx);
    const t = T.resolveChild(resultID);
    ops.push({ op: 'generic', annot, spec });
    golden.push({ str: t.toString(), unclear: t.isUnclear() });
}

function addTypeParams(classSrc, methodMember, spec) {
    const src = classSrc;
    const sf = ts.createSourceFile('t.ts', src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    const cls = sf.statements[0];
    let tpNode;
    if (methodMember === null) {
        tpNode = cls.typeParameters;
    } else {
        const member = cls.members.find(m => m.name && m.name.text === methodMember);
        tpNode = member.typeParameters;
    }
    const ctx = makeCtx(spec);
    const generics = buildTypeParameters(tpNode, sf, ctx);
    ops.push({ op: 'typeparams', src, methodMember, spec });
    golden.push(generics.map(g => g.toString()));
}

const fldT = { kind: 'field', classGenericNames: ['T'] };
for (const a of ['T', 'Foo', 'Foo<T>', 'T[]', 'T|number', '[T,string]', 'Foo<Bar<T>>', 'T[][]', 'number']) addGeneric(a, fldT);
const mtdUT = { kind: 'method', classGenericNames: ['T'], methodGenericNames: ['U'] };
for (const a of ['U', 'T', 'Foo<U,T>', 'U[]']) addGeneric(a, mtdUT);
const fldEmpty = { kind: 'field' };
for (const a of ['Foo', 'Foo<T>']) addGeneric(a, fldEmpty);

addTypeParams('class C<T, U extends string, V = number> {}', null, { kind: 'class' });
addTypeParams('class C<T, U extends Foo<T>> {}', null, { kind: 'class' });
addTypeParams('class C<T> { m<U, V extends T>() {} }', 'm', { kind: 'method', classGenericNames: ['T'] });

const outDir = path.join(__dirname, '..', '..', 'research', 'generic-builder-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(golden));
console.log('ops', ops.length, '->', outDir);
SignatureCanonicalizerRegistry.dispose();