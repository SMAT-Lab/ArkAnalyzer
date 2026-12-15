/*
 * Copyright (c) 2026 Huawei Device Co., Ltd.
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

import {
    AnyType,
    ArrayType,
    BigIntType,
    ClassType,
    BooleanType,
    FunctionType,
    GenericType,
    getExistingID,
    internChild,
    LexicalEnvType,
    NeverType,
    NullType,
    NumberType,
    resolveChild,
    StringType,
    Type,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    VoidType,
} from '../../core/base/Type';
import { ArkAssignStmt, ArkIfStmt, ArkInvokeStmt, ArkReturnStmt, ArkReturnVoidStmt, ArkThrowStmt, Stmt } from '../../core/base/Stmt';
import {
    ArkConditionExpr,
    ArkAwaitExpr,
    ArkCastExpr,
    ArkDeleteExpr,
    ArkInstanceInvokeExpr,
    ArkInstanceOfExpr,
    ArkNewArrayExpr,
    ArkNewExpr,
    ArkNormalBinopExpr,
    ArkStaticInvokeExpr,
    ArkTypeOfExpr,
    ArkUnopExpr,
    ArkYieldExpr,
    NormalBinaryOperator,
    RelationalBinaryOperator,
    UnaryOperator,
} from '../../core/base/Expr';
import {
    AbstractFieldRef,
    ArkArrayRef,
    ArkInstanceFieldRef,
    ArkParameterRef,
    ArkStaticFieldRef,
    ArkThisRef,
    ClosureFieldRef,
    GlobalRef,
} from '../../core/base/Ref';
import { Constant } from '../../core/base/Constant';
import { Local } from '../../core/base/Local';
import { Value } from '../../core/base/Value';
import { BasicBlock } from '../../core/graph/BasicBlock';
import { Cfg } from '../../core/graph/Cfg';
import { ClassSignature, FieldSignature, FileSignature, MethodSignature, MethodSubSignature, NamespaceSignature } from '../../core/model/ArkSignature';
import { MethodParameter } from '../../core/model/builder/ArkMethodBuilder';
import { SignatureCanonicalizerRegistry } from '../../core/common/SignatureCanonicalizerRegistry';
import {
    ClassSignatureDto,
    FieldSignatureDto,
    FileSignatureDto,
    MethodBodyDto,
    MethodSignatureDto,
    NamespaceSignatureDto,
    StmtDto,
    TypeDto,
    ValueDto,
} from './JsonDto';
import { ArkBody } from '../../core/model/ArkBody';

export class JsonDeserializeError extends Error {
    constructor(message: string) {
        super(message);
        this.name = 'JsonDeserializeError';
    }
}

function internType(type: Type): number {
    return getExistingID(type) ?? internChild(type);
}

export function deserializeType(dto: TypeDto): Type {
    switch (dto._) {
        case 'AnyType':
            return AnyType.getInstance();
        case 'UnknownType':
            return UnknownType.getInstance();
        case 'VoidType':
            return VoidType.getInstance();
        case 'NeverType':
            return NeverType.getInstance();
        case 'BooleanType':
            return BooleanType.getInstance();
        case 'NumberType':
            return NumberType.getInstance();
        case 'BigIntType':
            return BigIntType.getInstance();
        case 'StringType':
            return StringType.getInstance();
        case 'NullType':
            return NullType.getInstance();
        case 'UndefinedType':
            return UndefinedType.getInstance();
        case 'ArrayType': {
            const baseTypeId = internType(deserializeType(dto.elementType));
            return resolveChild(ArrayType.getOrCreate(baseTypeId, dto.dimensions));
        }
        case 'UnionType': {
            const typeIds = dto.types.map(member => internType(deserializeType(member)));
            return resolveChild(UnionType.getOrCreate(typeIds));
        }
        case 'ClassType': {
            const classSignature = deserializeClassSignature(dto.signature);
            const genericIds = dto.typeParameters?.map(member => internType(deserializeType(member)));
            return resolveChild(ClassType.getOrCreate(classSignature, genericIds));
        }
        case 'FunctionType': {
            const methodSignature = deserializeMethodSignature(dto.signature);
            const genericIds = dto.typeParameters?.map(member => internType(deserializeType(member)));
            return resolveChild(FunctionType.getOrCreate(methodSignature, genericIds));
        }
        case 'GenericType': {
            const defaultId = dto.defaultType === undefined ? undefined : internType(deserializeType(dto.defaultType));
            const constraintId = dto.constraint === undefined ? undefined : internType(deserializeType(dto.constraint));
            return resolveChild(GenericType.getOrCreate(dto.name, defaultId, constraintId));
        }
        case 'LexicalEnvType': {
            const nested = deserializeMethodSignature(dto.method);
            const closures = dto.closures.map(localDto => new Local(localDto.name, internType(deserializeType(localDto.type))));
            return resolveChild(LexicalEnvType.getOrCreate(nested, closures));
        }
        case 'UnclearReferenceType': {
            const genericIds = dto.typeParameters?.map(member => internType(deserializeType(member)));
            return resolveChild(UnclearReferenceType.getOrCreate(dto.name, genericIds));
        }
        default:
            throw new JsonDeserializeError(`unsupported type dto ${dto._ ?? dto.kind}`);
    }
}

export function deserializeFieldSignature(dto: FieldSignatureDto): FieldSignature {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().fieldSigCanonicalizer;
    const typeId = internType(deserializeType(dto.type));
    const declaring = dto.declaringClass;
    const declaringKind = (declaring as { _?: string })._;
    const fieldSignature =
        declaringKind === 'NamespaceSignature'
            ? new FieldSignature(dto.name, internNamespaceSignature(declaring), typeId, false, true)
            : new FieldSignature(dto.name, internClassSignature(declaring), typeId);
    const existingId = canonicalizer.getExistingId(fieldSignature);
    const resolved = typeof existingId === 'number' && existingId >= 0 ? canonicalizer.get(existingId) : undefined;
    if (resolved === undefined) {
        throw new JsonDeserializeError('field signature is not interned');
    }
    return resolved;
}

function deserializeValue(dto: ValueDto, locals: Map<string, Local>): Value {
    switch (dto._) {
        case 'Local': {
            const existing = locals.get(dto.name);
            if (existing !== undefined) {
                return existing;
            }
            const local = new Local(dto.name, internType(deserializeType(dto.type)));
            locals.set(dto.name, local);
            return local;
        }
        case 'Constant':
            return new Constant(dto.value, internType(deserializeType(dto.type)));
        case 'BinopExpr':
            return new ArkNormalBinopExpr(deserializeValue(dto.left, locals), deserializeValue(dto.right, locals), dto.op as NormalBinaryOperator);
        case 'ConditionExpr':
            return new ArkConditionExpr(deserializeValue(dto.left, locals), deserializeValue(dto.right, locals), dto.op as RelationalBinaryOperator);
        case 'UnopExpr':
            return new ArkUnopExpr(deserializeValue(dto.arg, locals), dto.op as UnaryOperator);
        case 'ThisRef':
            return new ArkThisRef(internType(deserializeType(dto.type)));
        case 'ParameterRef':
            return new ArkParameterRef(dto.index, internType(deserializeType(dto.type)));
        case 'NewExpr':
            return new ArkNewExpr(internType(deserializeType(dto.classType)));
        case 'InstanceFieldRef': {
            const base = deserializeValue(dto.instance, locals);
            if (!(base instanceof Local)) {
                throw new JsonDeserializeError('instance field ref base must be a Local');
            }
            return new ArkInstanceFieldRef(base, deserializeFieldSignature(dto.field));
        }
        case 'StaticFieldRef':
            return new ArkStaticFieldRef(deserializeFieldSignature(dto.field));
        case 'ArrayRef': {
            const array = deserializeValue(dto.array, locals);
            if (!(array instanceof Local)) {
                throw new JsonDeserializeError('array ref base must be a Local');
            }
            return new ArkArrayRef(array, deserializeValue(dto.index, locals));
        }
        case 'ClosureFieldRef': {
            const base = locals.get(dto.base.name);
            if (base === undefined) {
                throw new JsonDeserializeError('closure field ref base is not a known local');
            }
            return new ClosureFieldRef(base, dto.fieldName, internType(deserializeType(dto.type)));
        }
        case 'GlobalRef':
            return new GlobalRef(dto.name, dto.ref === null ? undefined : deserializeValue(dto.ref, locals));
        case 'NewArrayExpr':
            return new ArkNewArrayExpr(internType(deserializeType(dto.elementType)), deserializeValue(dto.size, locals));
        case 'DeleteExpr': {
            const field = deserializeValue(dto.arg, locals);
            if (!(field instanceof AbstractFieldRef)) {
                throw new JsonDeserializeError('delete expr requires a field reference');
            }
            return new ArkDeleteExpr(field);
        }
        case 'AwaitExpr':
            return new ArkAwaitExpr(deserializeValue(dto.arg, locals));
        case 'YieldExpr':
            return new ArkYieldExpr(deserializeValue(dto.arg, locals));
        case 'TypeOfExpr':
            return new ArkTypeOfExpr(deserializeValue(dto.arg, locals));
        case 'InstanceOfExpr':
            return new ArkInstanceOfExpr(deserializeValue(dto.arg, locals), internType(deserializeType(dto.checkType)));
        case 'CastExpr':
            return new ArkCastExpr(deserializeValue(dto.arg, locals), internType(deserializeType(dto.type)));
        case 'StaticCallExpr':
            return new ArkStaticInvokeExpr(deserializeMethodSignature(dto.method), dto.args.map(arg => deserializeValue(arg, locals)));
        case 'InstanceCallExpr': {
            const base = deserializeValue(dto.instance, locals);
            if (!(base instanceof Local)) {
                throw new JsonDeserializeError('instance invoke base must be a Local');
            }
            return new ArkInstanceInvokeExpr(base, deserializeMethodSignature(dto.method), dto.args.map(arg => deserializeValue(arg, locals)));
        }
        default:
            throw new JsonDeserializeError(`unsupported value dto ${dto._ ?? dto.kind}`);
    }
}

function deserializeStmt(dto: StmtDto, locals: Map<string, Local>): Stmt {
    switch (dto._) {
        case 'AssignStmt': {
            const left = deserializeValue(dto.left, locals);
            const stmt = new ArkAssignStmt(left, deserializeValue(dto.right, locals));
            if (left instanceof Local) {
                left.setDeclaringStmt(stmt);
            }
            return stmt;
        }
        case 'ReturnVoidStmt':
            return new ArkReturnVoidStmt();
        case 'IfStmt': {
            const condition = deserializeValue(dto.condition, locals);
            if (!(condition instanceof ArkConditionExpr)) {
                throw new JsonDeserializeError('if condition must be a ConditionExpr');
            }
            return new ArkIfStmt(condition);
        }
        case 'ReturnStmt':
            return new ArkReturnStmt(deserializeValue(dto.arg, locals));
        case 'ThrowStmt':
            return new ArkThrowStmt(deserializeValue(dto.arg, locals));
        case 'CallStmt': {
            const expr = deserializeValue(dto.expr, locals);
            if (!(expr instanceof ArkStaticInvokeExpr || expr instanceof ArkInstanceInvokeExpr)) {
                throw new JsonDeserializeError('call statement must wrap a static or instance invoke');
            }
            return new ArkInvokeStmt(expr);
        }
        default:
            throw new JsonDeserializeError(`unsupported stmt dto ${dto._ ?? dto.kind}`);
    }
}

export function deserializeMethodBody(dto: MethodBodyDto): ArkBody {
    const locals = new Map<string, Local>();
    for (const localDto of dto.locals) {
        locals.set(localDto.name, new Local(localDto.name, internType(deserializeType(localDto.type))));
    }
    const cfg = new Cfg();
    const blocks = new Map<number, BasicBlock>();
    for (const blockDto of dto.cfg.blocks) {
        const block = new BasicBlock(blockDto.id);
        for (const stmtDto of blockDto.stmts) {
            if ((stmtDto as { _?: string; kind?: string })._ === 'UnhandledStmt' || (stmtDto as { kind?: string }).kind === 'UnhandledStmt') {
                continue;
            }
            block.addStmt(deserializeStmt(stmtDto, locals));
        }
        blocks.set(blockDto.id, block);
    }
    const orderedBlocks = dto.cfg.blockOrder === undefined
        ? dto.cfg.blocks
        : dto.cfg.blockOrder.map(id => dto.cfg.blocks.find(candidate => candidate.id === id)).filter((candidate): candidate is NonNullable<typeof candidate> => candidate !== undefined);
    for (const blockDto of orderedBlocks) {
        cfg.addBlock(blocks.get(blockDto.id)!);
    }
    for (const blockDto of dto.cfg.blocks) {
        const block = blocks.get(blockDto.id);
        if (block === undefined) {
            continue;
        }
        for (const successor of blockDto.successors) {
            const target = blocks.get(successor);
            if (target !== undefined) {
                block.addSuccessorBlock(target);
            }
        }
        for (const predecessor of blockDto.predecessors) {
            const target = blocks.get(predecessor);
            if (target !== undefined) {
                block.addPredecessorBlock(target);
            }
        }
    }
    for (const block of cfg.getBlocks()) {
        for (const stmt of block.getStmts()) {
            stmt.setCfg(cfg);
        }
    }
    const firstBlock = dto.cfg.blocks.find(block => block.stmts.length > 0);
    if (firstBlock !== undefined) {
        const starting = blocks.get(firstBlock.id)?.getStmts()[0];
        if (starting !== undefined) {
            cfg.setStartingStmt(starting);
        }
    }
    return new ArkBody(new Set(locals.values()), cfg);
}

function internFileSignature(dto: FileSignatureDto): number {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().fileSigCanonicalizer;
    return canonicalizer.getOrCreateId(new FileSignature(dto.projectName, dto.fileName));
}

function internNamespaceSignature(dto: NamespaceSignatureDto): number {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().namespaceSigCanonicalizer;
    const fileId = internFileSignature(dto.declaringFile);
    const parentId = dto.declaringNamespace === undefined ? undefined : internNamespaceSignature(dto.declaringNamespace);
    return canonicalizer.getOrCreateId(new NamespaceSignature(dto.name, fileId, parentId));
}

function internClassSignature(dto: ClassSignatureDto): number {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer;
    const fileId = internFileSignature(dto.declaringFile);
    const namespaceId = dto.declaringNamespace === undefined ? undefined : internNamespaceSignature(dto.declaringNamespace);
    return canonicalizer.getOrCreateId(new ClassSignature(dto.name, fileId, namespaceId));
}

export function deserializeFileSignature(dto: FileSignatureDto): FileSignature {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().fileSigCanonicalizer;
    return canonicalizer.get(internFileSignature(dto))!;
}

export function deserializeNamespaceSignature(dto: NamespaceSignatureDto): NamespaceSignature {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().namespaceSigCanonicalizer;
    return canonicalizer.get(internNamespaceSignature(dto))!;
}

export function deserializeClassSignature(dto: ClassSignatureDto): ClassSignature {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer;
    return canonicalizer.get(internClassSignature(dto))!;
}

export function deserializeMethodSignature(dto: MethodSignatureDto): MethodSignature {
    const canonicalizer = SignatureCanonicalizerRegistry.getInstance().methodSigCanonicalizer;
    const classId = internClassSignature(dto.declaringClass);
    const parameters = dto.parameters.map(parameterDto => {
        const parameter = new MethodParameter();
        parameter.setName(parameterDto.name);
        parameter.setTypeID(internType(deserializeType(parameterDto.type)));
        parameter.setOptional(parameterDto.isOptional);
        parameter.setRestFlag(parameterDto.isRest);
        return parameter;
    });
    const returnTypeId = internType(deserializeType(dto.returnType));
    const id = canonicalizer.getOrCreateId(new MethodSignature(classId, new MethodSubSignature(dto.name, parameters, returnTypeId)));
    return canonicalizer.get(id)!;
}

export function hydrateMethodBodyIfParsable(method: import('../../core/model/ArkMethod').ArkMethod, dto: MethodBodyDto): boolean {
    try {
        hydrateMethodBody(method, dto);
        return true;
    } catch {
        return false;
    }
}

export function hydrateMethodBody(method: import('../../core/model/ArkMethod').ArkMethod, dto: MethodBodyDto): ArkBody {
    const body = deserializeMethodBody(dto);
    method.setBody(body);
    body.getCfg().setDeclaringMethod(method);
    normalizeConstructorInvokes(method);
    return body;
}

function normalizeConstructorInvokes(method: import('../../core/model/ArkMethod').ArkMethod): void {
    const arkFile = method.getDeclaringArkFile();
    if (arkFile === undefined) {
        return;
    }
    for (const stmt of method.getBody()?.getCfg().getStmts() ?? []) {
        const invoke = stmt.getInvokeExpr?.();
        if (invoke === undefined) {
            continue;
        }
        const signature = invoke.getMethodSignature();
        const sub = signature.getMethodSubSignature();
        if (sub.getReturnType().toString() !== 'unknown') {
            continue;
        }
        const declaringClass = arkFile.getClassWithName(signature.getDeclaringClassSignature().getClassName());
        if (declaringClass === null) {
            continue;
        }
        const parameterCount = sub.getParameters().length;
        const candidates = [...declaringClass.getMethods()];
        const constructorMethod = declaringClass.getMethodWithName('constructor');
        if (constructorMethod !== null && constructorMethod !== undefined) {
            candidates.push(constructorMethod);
        }
        const candidate = candidates.find(method => method.getName() === sub.getMethodName() && method.getParameters().length === parameterCount);
        if (candidate !== undefined && candidate !== null) {
            invoke.setMethodSignature(candidate.getSignature());
        }
    }
}

export function deserializeStmtList(json: string): { cfg: import('../../core/graph/Cfg').Cfg; stmts: import('../../core/base/Stmt').Stmt[] } {
    const body = deserializeMethodBody(JSON.parse(json) as MethodBodyDto);
    const cfg = body.getCfg();
    for (const stmt of cfg.getStmts()) {
        stmt.setCfg(cfg);
    }
    return { cfg, stmts: cfg.getStmts() };
}
