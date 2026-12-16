const fs = require('fs');
const path = require('path');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const T = require('../../../lib/core/base/Type');
const { ClassSignature } = require('../../../lib/core/model/ArkSignature');

const reg = SignatureCanonicalizerRegistry.getInstance();
const tc = reg.typeCanonicalizer;
const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

function kindOf(t) {
    if (t === undefined) return null;
    return t.constructor.name;
}

rec({ op: 'numberID' }, T.NumberType.getInstanceID());
rec({ op: 'stringID' }, T.StringType.getInstanceID());
rec({ op: 'booleanID' }, T.BooleanType.getInstanceID());
rec({ op: 'anyID' }, T.AnyType.getInstanceID());
rec({ op: 'unknownID' }, T.UnknownType.getInstanceID());
const numID = T.NumberType.getInstanceID();
const strID = T.StringType.getInstanceID();
const boolID = T.BooleanType.getInstanceID();

rec({ op: 'get', id: 0 }, kindOf(tc.get(0)));
rec({ op: 'get', id: 1 }, kindOf(tc.get(1)));
rec({ op: 'literalTrueID' }, T.LiteralType.TRUEID);
rec({ op: 'literalFalseID' }, T.LiteralType.FALSEID);

const arr1 = T.ArrayType.getOrCreate(numID, 1);
rec({ op: 'array', base: numID, dim: 1, readonly: null }, arr1);
const arr1b = T.ArrayType.getOrCreate(numID, 1);
rec({ op: 'array', base: numID, dim: 1, readonly: null }, arr1b);
rec({ op: 'size' }, tc.size());
const arr2 = T.ArrayType.getOrCreate(numID, 2);
rec({ op: 'array', base: numID, dim: 2, readonly: null }, arr2);
const arrRO = T.ArrayType.getOrCreate(numID, 1, true);
rec({ op: 'array', base: numID, dim: 1, readonly: true }, arrRO);

const u1 = T.UnionType.getOrCreate([numID, strID]);
rec({ op: 'union', ids: [numID, strID], curr: 0 }, u1);
const u2 = T.UnionType.getOrCreate([strID, numID]);
rec({ op: 'union', ids: [strID, numID], curr: 0 }, u2);
const u3 = T.UnionType.getOrCreate([numID], strID);
rec({ op: 'union', ids: [numID], curr: strID }, u3);
const u4 = T.UnionType.getOrCreate([numID], numID);
rec({ op: 'union', ids: [numID], curr: numID }, u4);

const i1 = T.IntersectionType.getOrCreate([numID, strID]);
rec({ op: 'intersection', ids: [numID, strID] }, i1);
const i2 = T.IntersectionType.getOrCreate([strID, numID]);
rec({ op: 'intersection', ids: [strID, numID] }, i2);

const litStr1 = T.LiteralType.getOrCreate('1');
rec({ op: 'literal', value: '1' }, litStr1);
const litNum1 = T.LiteralType.getOrCreate(1);
rec({ op: 'literal', value: 1 }, litNum1);
const litStr1b = T.LiteralType.getOrCreate('1');
rec({ op: 'literal', value: '1' }, litStr1b);

const tup1 = T.TupleType.getOrCreate([numID, strID]);
rec({ op: 'tuple', ids: [numID, strID], readonly: null }, tup1);
const tupFresh = new T.TupleType([T.NumberType.getInstance(), T.StringType.getInstance()]);
rec({ op: 'getExistingTuple', ids: [numID, strID], readonly: null }, tc.getExistingId(tupFresh));

const refFoo = T.UnclearReferenceType.getOrCreate('Foo');
rec({ op: 'unclearRef', name: 'Foo', ids: null }, refFoo);
const refT = T.UnclearReferenceType.getOrCreate('T');
rec({ op: 'unclearRef', name: 'T', ids: null }, refT);

const sigList = new ClassSignature('List', 1, undefined);
reg.classSigCanonicalizer.getOrCreateId(sigList);
rec({ op: 'internClassSig', name: 'List', fileId: 1, nsId: null }, reg.classSigCanonicalizer.getExistingId(sigList));
const listId = T.ClassType.getOrCreate(sigList, [refT]);
rec({ op: 'classType', name: 'List', fileId: 1, nsId: null, ids: [refT] }, listId);
const sigKeep = new ClassSignature('Keep', 1, undefined);
reg.classSigCanonicalizer.getOrCreateId(sigKeep);
const keepId = T.ClassType.getOrCreate(sigKeep);
rec({ op: 'classType', name: 'Keep', fileId: 1, nsId: null, ids: null }, keepId);

const unclearSig = new ClassSignature('U', 0, undefined);
const unclearClassId = T.ClassType.getOrCreate(unclearSig);
rec({ op: 'classType', name: 'U', fileId: 0, nsId: null, ids: null }, unclearClassId);

rec({ op: 'get', id: arr1 }, kindOf(tc.get(arr1)));
rec({ op: 'get', id: refFoo }, kindOf(tc.get(refFoo)));
rec({ op: 'get', id: listId }, kindOf(tc.get(listId)));
rec({ op: 'size' }, tc.size());
rec({ op: 'formalSize' }, tc.formalSize());
rec({ op: 'tempSize' }, tc.tempSize());

const usedID = T.UnclearReferenceType.getOrCreate('used');
const unusedID = T.UnclearReferenceType.getOrCreate('unused');
rec({ op: 'unclearRef', name: 'used', ids: null }, usedID);
rec({ op: 'unclearRef', name: 'unused', ids: null }, unusedID);
tc.resetUseCounts();
rec({ op: 'resetUseCounts' }, null);
tc.addUse(usedID);
rec({ op: 'addUse', id: usedID }, null);
rec({ op: 'getUseCount', id: 0 }, tc.getUseCount(0));
const removed = tc.sweepTemp();
rec({ op: 'sweepTemp' }, removed);
rec({ op: 'get', id: unusedID }, kindOf(tc.get(unusedID)));
rec({ op: 'get', id: usedID }, kindOf(tc.get(usedID)));
rec({ op: 'get', id: 0 }, kindOf(tc.get(0)));

const outDir = path.join(__dirname, '..', '..', 'research', 'types-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);
SignatureCanonicalizerRegistry.dispose();