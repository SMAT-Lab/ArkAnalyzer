const fs = require('fs');
const path = require('path');
require('../../../lib');
const ts = require('ohos-typescript');
const T = require('../../../lib/core/base/Type');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const { buildModifiers, buildDecorators, buildTypeParameters, buildParameters, buildReturnType, buildGenericType } = require('../../../lib/core/model/builder/builderUtils');
const { ArkClass } = require('../../../lib/core/model/ArkClass');
const { ArkMethod } = require('../../../lib/core/model/ArkMethod');
const { ClassSignature, MethodSignature, MethodSubSignature } = require('../../../lib/core/model/ArkSignature');

const reg = SignatureCanonicalizerRegistry.getInstance();
const ops = [];
const golden = [];

const cases = [
    { src: 'class C { m(a: number, b?: string): number { return 0; } }', member: 'm', classGenericNames: [] },
    { src: 'class C { static s(x: string): void {} }', member: 's', classGenericNames: [] },
    { src: 'class C { g<T>(x: T): T { return x; } }', member: 'g', classGenericNames: [] },
    { src: 'class C<T> { m(x: T): T { return x; } }', member: 'm', classGenericNames: ['T'] },
    { src: 'class C { abs(): this { return this; } }', member: 'abs', classGenericNames: [] },
];

for (const c of cases) {
    const classIds = c.classGenericNames.map((n, i) => T.GenericType.getOrCreate(n, undefined, undefined, i));
    const classSig = new ClassSignature('C', 1, undefined);
    const cls = new ArkClass(1, undefined, classSig);
    if (classIds.length) cls.setGenericsTypeIDs(classIds);
    reg.classSigCanonicalizer.setModel(cls.getClassSigID(), cls);
    const mtd = new ArkMethod();
    mtd.setDeclaringArkClass(cls);
    const sf = ts.createSourceFile('t.ts', c.src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    const m = sf.statements[0].members.find(x => x.name && x.name.text === c.member);
    mtd.setModifiers(buildModifiers(m));
    mtd.setDecorators(buildDecorators(m, sf));
    if (m.typeParameters) mtd.setGenericTypes(buildTypeParameters(m.typeParameters, sf, mtd));
    const name = m.name.text;
    const pos = new Map();
    const params = buildParameters(m.parameters, mtd, sf, pos);
    let ret = T.UnknownType.getInstanceID();
    if (m.type) ret = buildGenericType(buildReturnType(m.type, sf, mtd), mtd);
    const sub = new MethodSubSignature(name, params, ret, mtd.isStatic());
    const sig = new MethodSignature(cls.getClassSigID(), sub);
    ops.push({ op: 'methodSig', src: c.src, member: c.member, classGenericNames: c.classGenericNames });
    golden.push({
        sig: sig.toString(),
        static: mtd.isStatic(),
        generics: (mtd.getGenericTypeIDs() || []).map(id => T.resolveChild(id).toString()),
        impl: m.body !== undefined,
    });
}

const outDir = path.join(__dirname, '..', '..', 'research', 'method-signature-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(golden));
console.log('ops', ops.length, '->', outDir);
SignatureCanonicalizerRegistry.dispose();