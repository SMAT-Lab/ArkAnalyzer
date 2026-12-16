const fs = require('fs');
const path = require('path');
require('../../../lib');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const T = require('../../../lib/core/base/Type');
const { ClassSignature } = require('../../../lib/core/model/ArkSignature');

const reg = SignatureCanonicalizerRegistry.getInstance();
const numID = T.NumberType.getInstanceID();
const strID = T.StringType.getInstanceID();
const boolID = T.BooleanType.getInstanceID();

const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

for (const [name, t] of [['any', T.AnyType.getInstance()], ['unknown', T.UnknownType.getInstance()], ['number', T.NumberType.getInstance()], ['string', T.StringType.getInstance()], ['boolean', T.BooleanType.getInstance()], ['bigint', T.BigIntType.getInstance()], ['null', T.NullType.getInstance()], ['undefined', T.UndefinedType.getInstance()], ['void', T.VoidType.getInstance()], ['never', T.NeverType.getInstance()]]) {
    rec({ op: 'singleton', name }, t.toString());
}
rec({ op: 'literal', value: '1' }, T.LiteralType.getOrCreate('1') && reg.typeCanonicalizer.get(T.LiteralType.getOrCreate('1')).toString());
rec({ op: 'literal', value: 1 }, reg.typeCanonicalizer.get(T.LiteralType.getOrCreate(1)).toString());
rec({ op: 'literal', value: true }, reg.typeCanonicalizer.get(T.LiteralType.getOrCreate(true)).toString());

const arr1 = T.ArrayType.getOrCreate(numID, 1);
rec({ op: 'array', base: numID, dim: 1, readonly: null }, reg.typeCanonicalizer.get(arr1).toString());
const arr2 = T.ArrayType.getOrCreate(numID, 2);
rec({ op: 'array', base: numID, dim: 2, readonly: null }, reg.typeCanonicalizer.get(arr2).toString());
const arrRO = T.ArrayType.getOrCreate(numID, 1, true);
rec({ op: 'array', base: numID, dim: 1, readonly: true }, reg.typeCanonicalizer.get(arrRO).toString());
const u0 = T.UnionType.getOrCreate([numID, strID]);
rec({ op: 'union', ids: [numID, strID] }, reg.typeCanonicalizer.get(u0).toString());
const arrU = T.ArrayType.getOrCreate(u0, 1);
rec({ op: 'array', base: u0, dim: 1, readonly: null }, reg.typeCanonicalizer.get(arrU).toString());

const u1 = T.UnionType.getOrCreate([numID, strID]);
rec({ op: 'union', ids: [numID, strID] }, reg.typeCanonicalizer.get(u1).toString());
const u2 = T.UnionType.getOrCreate([numID, strID, boolID]);
rec({ op: 'union', ids: [numID, strID, boolID] }, reg.typeCanonicalizer.get(u2).toString());
const i1 = T.IntersectionType.getOrCreate([numID, strID]);
rec({ op: 'intersection', ids: [numID, strID] }, reg.typeCanonicalizer.get(i1).toString());
const tup1 = T.TupleType.getOrCreate([numID, strID]);
rec({ op: 'tuple', ids: [numID, strID], readonly: null }, reg.typeCanonicalizer.get(tup1).toString());
const tupRO = T.TupleType.getOrCreate([numID, strID], true);
rec({ op: 'tuple', ids: [numID, strID], readonly: true }, reg.typeCanonicalizer.get(tupRO).toString());

const refFoo = T.UnclearReferenceType.getOrCreate('Foo');
rec({ op: 'unclearRef', name: 'Foo', ids: null }, reg.typeCanonicalizer.get(refFoo).toString());
const refGen = T.UnclearReferenceType.getOrCreate('Foo', [numID]);
rec({ op: 'unclearRef', name: 'Foo', ids: [numID] }, reg.typeCanonicalizer.get(refGen).toString());

const sigList = new ClassSignature('List', 1, undefined);
reg.classSigCanonicalizer.getOrCreateId(sigList);
const listId = T.ClassType.getOrCreate(sigList, [numID]);
rec({ op: 'classType', name: 'List', fileId: 1, nsId: null, ids: [numID] }, reg.typeCanonicalizer.get(listId).toString());
const sigKeep = new ClassSignature('Keep', 1, undefined);
reg.classSigCanonicalizer.getOrCreateId(sigKeep);
const keepId = T.ClassType.getOrCreate(sigKeep);
rec({ op: 'classType', name: 'Keep', fileId: 1, nsId: null, ids: null }, reg.typeCanonicalizer.get(keepId).toString());

rec({ op: 'fileSig', project: 'P', file: 'f.ets' }, new (require('../../../lib/core/model/ArkSignature').FileSignature)('P', 'f.ets').toString());
rec({ op: 'classSig', name: 'List', fileId: 1, nsId: null }, sigList.toString());

const outDir = path.join(__dirname, '..', '..', 'research', 'tostring-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, 'numID', numID, 'strID', strID, '->', outDir);
SignatureCanonicalizerRegistry.dispose();