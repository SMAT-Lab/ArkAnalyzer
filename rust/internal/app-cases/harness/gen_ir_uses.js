const fs = require('fs');
const path = require('path');
require('../../../lib');
const { SignatureCanonicalizerRegistry } = require('../../../lib/core/common/SignatureCanonicalizerRegistry');
const { Local } = require('../../../lib/core/base/Local');
const { NumberConstant } = require('../../../lib/core/base/Constant');
const { ArkArrayRef, ArkInstanceFieldRef, ArkParameterRef, ArkThisRef } = require('../../../lib/core/base/Ref');
const { ArkAssignStmt, ArkReturnStmt, ArkReturnVoidStmt, ArkThrowStmt, ArkInvokeStmt, ArkIfStmt } = require('../../../lib/core/base/Stmt');
const { ArkStaticInvokeExpr, ArkInstanceInvokeExpr, ArkNormalBinopExpr, ArkConditionExpr, ArkNewExpr, ArkNewArrayExpr, ArkDeleteExpr, ArkAwaitExpr, ArkYieldExpr, ArkTypeOfExpr, ArkInstanceOfExpr, ArkCastExpr, ArkPhiExpr, ArkUnopExpr } = require('../../../lib/core/base/Expr');
const { ClassSignature, FieldSignature, MethodSignature, MethodSubSignature } = require('../../../lib/core/model/ArkSignature');
const T = require('../../../lib/core/base/Type');

const reg = SignatureCanonicalizerRegistry.getInstance();
const numID = T.NumberType.getInstanceID();
const classSig = new ClassSignature('C', 1, undefined);
const classSigID = reg.classSigCanonicalizer.getOrCreateId(classSig);
const fieldSig = new FieldSignature('f', classSigID, numID, false);
reg.fieldSigCanonicalizer.getOrCreateId(fieldSig);

const labels = new Map();
function label(v, name) { labels.set(v, name); return v; }
const a = label(new Local('a'), 'a');
const b = label(new Local('b'), 'b');
const i = label(new Local('i'), 'i');
const c = label(new Local('c'), 'c');
const th = label(new Local('this'), 'this');
const k5 = label(new NumberConstant('5'), 'k5');
const arr = label(new ArkArrayRef(a, i), 'arr');
const fld = label(new ArkInstanceFieldRef(th, fieldSig), 'fld');
const p0 = label(new ArkParameterRef(0, numID), 'p0');

const assign1 = new ArkAssignStmt(a, b);
const assign2 = new ArkAssignStmt(arr, c);
const assign3 = new ArkAssignStmt(fld, k5);
const ret = new ArkReturnStmt(a);
const retVoid = new ArkReturnVoidStmt();
const throwStmt = new ArkThrowStmt(b);

const methodSig = new MethodSignature(classSigID, new MethodSubSignature('m', [], numID, false));
reg.methodSigCanonicalizer.getOrCreateId(methodSig);
const staticInvoke = label(new ArkStaticInvokeExpr(methodSig, [a, b]), 'sinv');
const instanceInvoke = label(new ArkInstanceInvokeExpr(th, methodSig, [a, k5]), 'iinv');
const binop = label(new ArkNormalBinopExpr(a, b, '+'), 'binop');
const cond = label(new ArkConditionExpr(a, b, '<'), 'cond');
const classType = T.ClassType.getOrCreate(classSig);
const newExpr = label(new ArkNewExpr(classType), 'new');
const newArray = label(new ArkNewArrayExpr(numID, a), 'newarr');
const delExpr = label(new ArkDeleteExpr(fld), 'del');
const awaitExpr = label(new ArkAwaitExpr(a), 'await');
const yieldExpr = label(new ArkYieldExpr(a), 'yield');
const typeOfExpr = label(new ArkTypeOfExpr(a), 'typeof');
const instanceOfExpr = label(new ArkInstanceOfExpr(a, classType), 'instanceof');
const castExpr = label(new ArkCastExpr(a, numID), 'cast');
const phiExpr = label(new ArkPhiExpr(), 'phi');
phiExpr.setArgs([a, b]);
const unopExpr = label(new ArkUnopExpr(a, '!'), 'unop');
const invokeStmt = new ArkInvokeStmt(staticInvoke);
const ifStmt = new ArkIfStmt(cond);
const assign4 = new ArkAssignStmt(a, binop);

function usesLabels(arr) { return arr.map(v => labels.get(v)); }
const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

for (const [name, v] of [['a', a], ['b', b], ['arr', arr], ['fld', fld], ['p0', p0], ['k5', k5], ['sinv', staticInvoke], ['iinv', instanceInvoke], ['binop', binop], ['cond', cond], ['new', newExpr], ['newarr', newArray], ['del', delExpr], ['await', awaitExpr], ['yield', yieldExpr], ['typeof', typeOfExpr], ['instanceof', instanceOfExpr], ['cast', castExpr], ['phi', phiExpr], ['unop', unopExpr]]) {
    rec({ op: 'valueUses', name }, usesLabels(v.getUses()));
}
for (const [name, s] of [['assign1', assign1], ['assign2', assign2], ['assign3', assign3], ['ret', ret], ['retVoid', retVoid], ['throw', throwStmt], ['invokeStmt', invokeStmt], ['ifStmt', ifStmt], ['assign4', assign4]]) {
    rec({ op: 'stmtUses', name }, usesLabels(s.getUses()));
    rec({ op: 'stmtDef', name }, s.getDef() ? labels.get(s.getDef()) : null);
    rec({ op: 'isBranch', name }, s.isBranch());
    rec({ op: 'succCount', name }, s.getExpectedSuccessorCount());
    rec({ op: 'stmtStr', name }, s.toString());
}
for (const [name, v] of [['a', a], ['arr', arr], ['fld', fld], ['p0', p0], ['k5', k5], ['sinv', staticInvoke], ['iinv', instanceInvoke], ['binop', binop], ['cond', cond], ['new', newExpr], ['newarr', newArray], ['del', delExpr], ['await', awaitExpr], ['yield', yieldExpr], ['typeof', typeOfExpr], ['instanceof', instanceOfExpr], ['cast', castExpr], ['phi', phiExpr], ['unop', unopExpr]]) {
    rec({ op: 'valueStr', name }, v.toString());
}

const outDir = path.join(__dirname, '..', '..', 'research', 'ir-uses-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);
SignatureCanonicalizerRegistry.dispose();