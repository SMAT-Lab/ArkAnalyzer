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

import * as path from 'path';
import { describe, expect, it } from 'vitest';
import '../../../src';
import { ArrayType, ClassType, FunctionType, GenericType, LexicalEnvType, NumberType, StringType, UnclearReferenceType, UnionType, UnknownType } from '../../../src/core/base/Type';
import {
    JsonDeserializeError,
    deserializeClassSignature,
    deserializeFileSignature,
    deserializeMethodBody,
    deserializeMethodSignature,
    deserializeType,
    hydrateMethodBody,
} from '../../../src/save/json/JsonDeserialization';
import { buildScene } from '../common';
import { serializeClassSignature, serializeFileSignature, serializeMethodBody, serializeMethodSignature, serializeType } from '../../../src/save/json/JsonSerialization';
import { ClassSignature, FileSignature, MethodSignature, MethodSubSignature } from '../../../src/core/model/ArkSignature';
import { MethodParameter } from '../../../src/core/model/builder/ArkMethodBuilder';
import { SignatureCanonicalizerRegistry } from '../../../src/core/common/SignatureCanonicalizerRegistry';
import { ArkBody } from '../../../src/core/model/ArkBody';
import { ArkAssignStmt, ArkIfStmt, ArkInvokeStmt, ArkReturnStmt, ArkReturnVoidStmt, ArkThrowStmt } from '../../../src/core/base/Stmt';
import {
    ArkAwaitExpr,
    ArkCastExpr,
    ArkConditionExpr,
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
} from '../../../src/core/base/Expr';
import { ArkArrayRef, ArkInstanceFieldRef, ArkParameterRef, ArkStaticFieldRef, ArkThisRef, ClosureFieldRef, GlobalRef } from '../../../src/core/base/Ref';
import { FieldSignature } from '../../../src/core/model/ArkSignature';
import { Constant } from '../../../src/core/base/Constant';
import { Local } from '../../../src/core/base/Local';
import { BasicBlock } from '../../../src/core/graph/BasicBlock';
import { Cfg } from '../../../src/core/graph/Cfg';

function roundTrip(type: import('../../../src/core/base/Type').Type): unknown {
    return serializeType(deserializeType(serializeType(type)));
}

describe('JSON type deserialization', () => {
    it('round-trips primitives, arrays, unions and unclear references', () => {
        expect(roundTrip(NumberType.getInstance())).toEqual(serializeType(NumberType.getInstance()));
        expect(roundTrip(UnknownType.getInstance())).toEqual(serializeType(UnknownType.getInstance()));

        const arrayType = new ArrayType(NumberType.getInstance(), 1);
        expect(roundTrip(arrayType)).toEqual(serializeType(arrayType));

        const unionType = new UnionType([NumberType.getInstance(), StringType.getInstance()]);
        expect(roundTrip(unionType)).toEqual(serializeType(unionType));

        const unclearType = new UnclearReferenceType('Foo', [NumberType.getInstance()]);
        expect(roundTrip(unclearType)).toEqual(serializeType(unclearType));

        const registry = SignatureCanonicalizerRegistry.getInstance();
        const fileId = registry.fileSigCanonicalizer.getOrCreateId(new FileSignature('jsonRoundTrip', 'f.ts'));
        const classId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature('Fn', fileId));
        const methodSignature = new MethodSignature(classId, new MethodSubSignature('call', [], NumberType.getInstanceID()));
        const functionType = new FunctionType(methodSignature);
        expect(roundTrip(functionType)).toEqual(serializeType(functionType));

        const genericType = new GenericType('T', NumberType.getInstance(), StringType.getInstance());
        expect(roundTrip(genericType)).toEqual(serializeType(genericType));

        const lexicalEnvType = new LexicalEnvType(methodSignature, [new Local('x', NumberType.getInstance())]);
        expect(roundTrip(lexicalEnvType)).toEqual(serializeType(lexicalEnvType));
    });

    it('round-trips a body with locals, assignments and a void return', () => {
        const x = new Local('x', NumberType.getInstance());
        const y = new Local('y', NumberType.getInstance());
        const block = new BasicBlock(0);
        block.addStmt(new ArkAssignStmt(x, new Constant('1', NumberType.getInstance())));
        block.addStmt(new ArkAssignStmt(y, new ArkNormalBinopExpr(x, new Constant('2', NumberType.getInstance()), NormalBinaryOperator.Addition)));
        block.addStmt(new ArkIfStmt(new ArkConditionExpr(x, new Constant('0', NumberType.getInstance()), RelationalBinaryOperator.GreaterThan)));
        block.addStmt(new ArkReturnVoidStmt());
        const cfg = new Cfg();
        cfg.addBlock(block);
        cfg.setStartingStmt(block.getStmts()[0]);
        const body = new ArkBody(new Set([x, y]), cfg);

        const first = serializeMethodBody(body);
        const restored = deserializeMethodBody(first);
        const second = serializeMethodBody(restored);
        expect(second).toEqual(first);
        expect(restored.getLocals().size).toBe(2);
        expect(restored.getCfg().getBlocks().size).toBe(1);
        expect(restored.getCfg().getStmts()).toHaveLength(4);
    });

    it('round-trips return, throw and unary statements', () => {
        const x = new Local('x', NumberType.getInstance());
        const negated = new ArkUnopExpr(x, UnaryOperator.Neg);
        const first = new BasicBlock(0);
        first.addStmt(new ArkReturnStmt(negated));
        const second = new BasicBlock(1);
        second.addStmt(new ArkThrowStmt(x));
        const cfg = new Cfg();
        cfg.addBlock(first);
        cfg.addBlock(second);
        cfg.setStartingStmt(first.getStmts()[0]);
        first.addSuccessorBlock(second);
        second.addPredecessorBlock(first);
        const body = new ArkBody(new Set([x]), cfg);

        const dto = serializeMethodBody(body);
        const restored = deserializeMethodBody(dto);
        expect(serializeMethodBody(restored)).toEqual(dto);
        expect(restored.getCfg().getBlocks().size).toBe(2);
        const blocks = Array.from(restored.getCfg().getBlocks());
        expect(blocks[0].getSuccessors().map(block => block.getId())).toEqual([1]);
        expect(blocks[1].getPredecessors().map(block => block.getId())).toEqual([0]);
    });

    it('round-trips file, class and method signatures through the canonical registry', () => {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const file = new FileSignature('jsonRoundTrip', 'a.ts');
        const fileId = registry.fileSigCanonicalizer.getOrCreateId(file);
        const classSignature = new ClassSignature('Foo', fileId);
        const classId = registry.classSigCanonicalizer.getOrCreateId(classSignature);
        const parameter = new MethodParameter();
        parameter.setName('x');
        parameter.setTypeID(NumberType.getInstanceID());
        const method = new MethodSignature(classId, new MethodSubSignature('bar', [parameter], NumberType.getInstanceID()));
        const methodId = registry.methodSigCanonicalizer.getOrCreateId(method);

        const fileDto = serializeFileSignature(registry.fileSigCanonicalizer.get(fileId)!);
        expect(serializeFileSignature(deserializeFileSignature(fileDto))).toEqual(fileDto);

        const classDto = serializeClassSignature(registry.classSigCanonicalizer.get(classId)!);
        expect(serializeClassSignature(deserializeClassSignature(classDto))).toEqual(classDto);

        const methodDto = serializeMethodSignature(registry.methodSigCanonicalizer.get(methodId)!);
        expect(serializeMethodSignature(deserializeMethodSignature(methodDto))).toEqual(methodDto);
    });

    it('round-trips static and instance call statements', () => {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const file = new FileSignature('jsonRoundTrip', 'b.ts');
        const fileId = registry.fileSigCanonicalizer.getOrCreateId(file);
        const classId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature('Bar', fileId));
        const parameter = new MethodParameter();
        parameter.setName('value');
        parameter.setTypeID(NumberType.getInstanceID());
        const signature = new MethodSignature(classId, new MethodSubSignature('run', [parameter], NumberType.getInstanceID(), true));
        const methodId = registry.methodSigCanonicalizer.getOrCreateId(signature);

        const x = new Local('x', NumberType.getInstance());
        const one = new Constant('1', NumberType.getInstance());
        const block = new BasicBlock(0);
        block.addStmt(new ArkInvokeStmt(new ArkStaticInvokeExpr(registry.methodSigCanonicalizer.get(methodId)!, [one])));
        block.addStmt(new ArkInvokeStmt(new ArkInstanceInvokeExpr(x, registry.methodSigCanonicalizer.get(methodId)!, [x])));
        block.addStmt(new ArkReturnVoidStmt());
        const cfg = new Cfg();
        cfg.addBlock(block);
        cfg.setStartingStmt(block.getStmts()[0]);
        const body = new ArkBody(new Set([x]), cfg);

        const dto = serializeMethodBody(body);
        const restored = deserializeMethodBody(dto);
        expect(serializeMethodBody(restored)).toEqual(dto);
        expect(restored.getCfg().getStmts()).toHaveLength(3);
    });

    it('round-trips this/parameter/new/field references', () => {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const fileId = registry.fileSigCanonicalizer.getOrCreateId(new FileSignature('jsonRoundTrip', 'c.ts'));
        const classId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature('Baz', fileId));
        const classSignature = registry.classSigCanonicalizer.get(classId)!;
        const fieldId = registry.fieldSigCanonicalizer.getOrCreateId(new FieldSignature('value', classId, NumberType.getInstanceID()));
        const fieldSignature = registry.fieldSigCanonicalizer.get(fieldId)!;
        const classType = new ClassType(classSignature);

        const x = new Local('x', NumberType.getInstance());
        const block = new BasicBlock(0);
        block.addStmt(new ArkAssignStmt(x, new ArkThisRef(classType)));
        block.addStmt(new ArkAssignStmt(x, new ArkParameterRef(0, NumberType.getInstance())));
        block.addStmt(new ArkAssignStmt(x, new ArkNewExpr(classType)));
        block.addStmt(new ArkAssignStmt(x, new ArkInstanceFieldRef(x, fieldSignature)));
        block.addStmt(new ArkAssignStmt(x, new ArkStaticFieldRef(fieldSignature)));
        block.addStmt(new ArkReturnVoidStmt());
        const cfg = new Cfg();
        cfg.addBlock(block);
        cfg.setStartingStmt(block.getStmts()[0]);
        const body = new ArkBody(new Set([x]), cfg);

        const dto = serializeMethodBody(body);
        const restored = deserializeMethodBody(dto);
        expect(serializeMethodBody(restored)).toEqual(dto);
        expect(restored.getCfg().getStmts()).toHaveLength(6);
    });

    it('round-trips the remaining reference and expression values', () => {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const fileId = registry.fileSigCanonicalizer.getOrCreateId(new FileSignature('jsonRoundTrip', 'd.ts'));
        const classId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature('Qux', fileId));
        const classSignature = registry.classSigCanonicalizer.get(classId)!;
        const classType = new ClassType(classSignature);

        const x = new Local('x', NumberType.getInstance());
        const closures = new Local('%closures0', NumberType.getInstance());
        const block = new BasicBlock(0);
        block.addStmt(new ArkAssignStmt(x, new ArkArrayRef(x, new Constant('0', NumberType.getInstance()))));
        block.addStmt(new ArkAssignStmt(x, new GlobalRef('globalValue')));
        block.addStmt(new ArkAssignStmt(x, new ClosureFieldRef(closures, 'x', NumberType.getInstance())));
        block.addStmt(new ArkAssignStmt(x, new ArkNewArrayExpr(NumberType.getInstance(), new Constant('1', NumberType.getInstance()))));
        block.addStmt(new ArkAssignStmt(x, new ArkAwaitExpr(x)));
        block.addStmt(new ArkAssignStmt(x, new ArkYieldExpr(x)));
        block.addStmt(new ArkAssignStmt(x, new ArkTypeOfExpr(x)));
        block.addStmt(new ArkAssignStmt(x, new ArkInstanceOfExpr(x, classType)));
        block.addStmt(new ArkAssignStmt(x, new ArkCastExpr(x, NumberType.getInstance())));
        block.addStmt(new ArkReturnVoidStmt());
        const cfg = new Cfg();
        cfg.addBlock(block);
        cfg.setStartingStmt(block.getStmts()[0]);
        const body = new ArkBody(new Set([x, closures]), cfg);

        const dto = serializeMethodBody(body);
        const restored = deserializeMethodBody(dto);
        expect(serializeMethodBody(restored)).toEqual(dto);
        expect(restored.getCfg().getStmts()).toHaveLength(10);
    });

    it('hydrates an existing method body from its DTO', () => {
        const scene = buildScene(path.resolve(__dirname, '..', '..', 'resources', 'defUseChain'), false);
        const method = scene
            .getClasses()
            .flatMap(arkClass => arkClass.getMethods())
            .find(candidate => (candidate.getBody()?.getCfg().getStmts().length ?? 0) > 0);
        expect(method).toBeDefined();
        const dto = serializeMethodBody(method!.getBody()!);
        const expectedStmts = method!.getBody()!.getCfg().getStmts().length;
        const hydrated = hydrateMethodBody(method!, dto);
        expect(hydrated.getCfg().getStmts()).toHaveLength(expectedStmts);
        expect(serializeMethodBody(hydrated)).toEqual(dto);
    });

    it('rejects unsupported type kinds', () => {
        expect(() => deserializeType({ _: 'TupleType', kind: 'TupleType', text: '[number, string]' } as never)).toThrow(JsonDeserializeError);
    });
});
