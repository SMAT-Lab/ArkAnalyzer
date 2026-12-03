const fs = require('fs');
const path = require('path');
require('../../../lib');
const ts = require('ohos-typescript');
const T = require('../../../lib/core/base/Type');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const { buildParameters, buildReturnType } = require('../../../lib/core/model/builder/builderUtils');
const { buildNestedMethodName } = require('../../../lib/core/model/builder/ArkMethodBuilder');
const { ArkClass } = require('../../../lib/core/model/ArkClass');
const { ArkMethod } = require('../../../lib/core/model/ArkMethod');
const { ClassSignature } = require('../../../lib/core/model/ArkSignature');

const reg = SignatureCanonicalizerRegistry.getInstance();
const ops = [];
const golden = [];

function makeMethod(classGenericNames) {
    const classIds = (classGenericNames || []).map((n, i) => T.GenericType.getOrCreate(n, undefined, undefined, i));
    const classSig = new ClassSignature('C', 1, undefined);
    const cls = new ArkClass(1, undefined, classSig);
    if (classIds.length) cls.setGenericsTypeIDs(classIds);
    reg.classSigCanonicalizer.setModel(cls.getClassSigID(), cls);
    const mtd = new ArkMethod();
    mtd.setDeclaringArkClass(cls);
    return mtd;
}

function paramSnap(p) {
    return {
        name: p.getName(),
        type: T.resolveChild(p.getTypeID()).toString(),
        optional: p.isOptional(),
        rest: p.isRest(),
        obj: (p.getObjElements() || []).map(e => ({ propertyName: e.getPropertyName(), name: e.getName(), optional: e.isOptional() })),
        arr: (p.getArrayElements() || []).map(e => ({ propertyName: e.getPropertyName(), name: e.getName(), optional: e.isOptional() })),
    };
}

const paramSrc = 'class C { m(a: number, b?: string, c: T, {x, y: z}: any, [p, q]: number[], ...rest: number[], d = 5) {} }';
{
    const sf = ts.createSourceFile('t.ts', paramSrc, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    const m = sf.statements[0].members[0];
    const mtd = makeMethod(['T']);
    const pos = new Map();
    const params = buildParameters(m.parameters, mtd, sf, pos);
    ops.push({ op: 'params', src: paramSrc, member: 'm', classGenericNames: ['T'] });
    golden.push({ params: params.map(paramSnap), positions: [...pos].map(([k, v]) => [k, v.getFirstLine(), v.getFirstCol(), v.getLastLine(), v.getLastCol()]) });
}

const retSrc = 'class C { r1(): number { return 0; } r2(): this { return this; } r3(): T { return null; } r4(): Foo<T> { return null; } }';
{
    const sf = ts.createSourceFile('t.ts', retSrc, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    const mtd = makeMethod(['T']);
    const results = [];
    for (const m of sf.statements[0].members) {
        const id = buildReturnType(m.type, sf, mtd);
        results.push({ name: m.name.text, str: T.resolveChild(id).toString() });
    }
    ops.push({ op: 'returnType', src: retSrc, classGenericNames: ['T'] });
    golden.push(results);
}

const nestedCases = [['foo', 'outer'], ['%AM0', 'outer'], ['%foo', 'bar'], ['constructor', 'm']];
{
    const results = nestedCases.map(([a, b]) => buildNestedMethodName(a, b));
    ops.push({ op: 'nested', cases: nestedCases });
    golden.push(results);
}

const outDir = path.join(__dirname, '..', '..', 'research', 'method-builder-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(golden));
console.log('ops', ops.length, '->', outDir);
SignatureCanonicalizerRegistry.dispose();