const fs = require('fs');
const path = require('path');
require('../../../lib');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const T = require('../../../lib/core/base/Type');
const { ClassSignature, MethodSignature, MethodSubSignature } = require('../../../lib/core/model/ArkSignature');
const { MethodParameter } = require('../../../lib/core/model/builder/ArkMethodBuilder');

const reg = SignatureCanonicalizerRegistry.getInstance();
const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }
function snap(id) {
    const t = T.resolveChild(id);
    return { id, str: t.toString(), unclear: t.isUnclear(), hash: t.getHashCode() };
}
function mkParam(name, typeID) {
    const p = new MethodParameter();
    p.setName(name);
    p.setTypeID(typeID);
    return p;
}

const numID = T.NumberType.getInstanceID();
const strID = T.StringType.getInstanceID();

rec({ op: 'generic', name: 'T', default: null, constraint: null, index: 0 }, snap(T.GenericType.getOrCreate('T')));
rec({ op: 'generic', name: 'T', default: null, constraint: null, index: 0 }, snap(T.GenericType.getOrCreate('T')));
rec({ op: 'generic', name: 'U', default: 'number', constraint: null, index: 1 }, snap(T.GenericType.getOrCreate('U', numID, undefined, 1)));
rec({ op: 'generic', name: 'V', default: null, constraint: 'string', index: 0 }, snap(T.GenericType.getOrCreate('V', undefined, strID, 0)));
rec({ op: 'generic', name: 'W', default: 'number', constraint: 'string', index: 2 }, snap(T.GenericType.getOrCreate('W', numID, strID, 2)));
const gT = T.GenericType.getOrCreate('T');
rec({ op: 'generic', name: 'C', default: null, constraint: 'T', index: 0 }, snap(T.GenericType.getOrCreate('C', undefined, gT, 0)));
rec({ op: 'generic', name: 'D', default: 'T', constraint: null, index: 3 }, snap(T.GenericType.getOrCreate('D', gT, undefined, 3)));

const sigList = new ClassSignature('List', 1, undefined);
reg.classSigCanonicalizer.getOrCreateId(sigList);
const listSigId = reg.classSigCanonicalizer.getExistingId(sigList);
const subAdd = new MethodSubSignature('add', [mkParam('x', numID)], strID, false);
const msigAdd = new MethodSignature(listSigId, subAdd);
reg.methodSigCanonicalizer.getOrCreateId(msigAdd);
rec({ op: 'function', kind: 'clear', name: 'add', params: ['number'], ret: 'string', static: false, generics: null }, snap(T.FunctionType.getOrCreate(msigAdd)));
rec({ op: 'function', kind: 'clear', name: 'add', params: ['number'], ret: 'string', static: false, generics: null }, snap(T.FunctionType.getOrCreate(msigAdd)));
rec({ op: 'function', kind: 'clear', name: 'add', params: ['number'], ret: 'string', static: false, generics: ['T'] }, snap(T.FunctionType.getOrCreate(msigAdd, [gT])));

const subStatic = new MethodSubSignature('create', [], numID, true);
const msigStatic = new MethodSignature(listSigId, subStatic);
reg.methodSigCanonicalizer.getOrCreateId(msigStatic);
rec({ op: 'function', kind: 'static', name: 'create', params: [], ret: 'number', static: true, generics: null }, snap(T.FunctionType.getOrCreate(msigStatic)));

const subUnclear = new MethodSubSignature('m', [mkParam('a', strID)], numID, false);
function mkUnclearMsig() {
    const stub = new ClassSignature('Stub', 0, undefined);
    const tcid = reg.tempClassSigCanonicalizer.register(stub);
    const sub = new MethodSubSignature('m', [mkParam('a', strID)], numID, false);
    return new MethodSignature(-1, sub, tcid);
}
rec({ op: 'function', kind: 'unclear', name: 'm', params: ['string'], ret: 'number', static: false, generics: null }, snap(T.FunctionType.getOrCreate(mkUnclearMsig())));
rec({ op: 'function', kind: 'unclear', name: 'm', params: ['string'], ret: 'number', static: false, generics: null }, snap(T.FunctionType.getOrCreate(mkUnclearMsig())));

const outDir = path.join(__dirname, '..', '..', 'research', 'generic-function-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);
SignatureCanonicalizerRegistry.dispose();