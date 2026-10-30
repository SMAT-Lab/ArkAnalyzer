/*
 * Copyright (c) 2024-2025 Huawei Device Co., Ltd.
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

/**
 * Type.toString() circular reference test cases.
 *
 * Covers all known scenarios where toString recursion may cause stack overflow.
 *
 * ## 5 passing cases (no stack overflow)
 *
 * These types establish circular references but toString does NOT overflow:
 * - UnclearReferenceType, TupleType, AliasType, ClassType, AliasType+GenericType
 * - All use Array.join() which may have built-in cycle handling.
 *
 * ## 8 failing cases (stack overflow until fix)
 *
 * These trigger Maximum call stack size exceeded:
 * - UnionType/IntersectionType mutual inclusion (explicit t.toString())
 * - ArrayType baseType containing self
 * - GenericType constraint/defaultType self-reference
 * - FunctionType parameter type referencing the function
 * - Union→Array→Union chain
 */
import { assert, describe, it } from 'vitest';
import {
    AliasType,
    AliasTypeSignature,
    ArrayType,
    ClassSignature,
    ClassType,
    FileSignature,
    FunctionType,
    GenericType,
    IntersectionType,
    MethodSignature,
    MethodSubSignature,
    NumberType,
    StringType,
    TupleType,
    UnclearReferenceType,
    UnionType,
    UnknownType,
    VoidType,
    UNKNOWN_KEYWORD,
    resolveChild,
    internChild
} from '../../src';
import { MethodParameter } from '../../src/core/model/builder/ArkMethodBuilder';

const TIMEOUT_MS = 5000;

describe('Type.toString circular reference - no stack overflow', () => {
    describe('UnionType circular (A ↔ B)', () => {
        it('UnionType A contains B, B contains A', { timeout: TIMEOUT_MS }, () => {
            // 环注入：工厂注册 A、B 拿 ID（成员值必须不同，否则值语义去重返回同一实例），
            // 互相直改内部 typeIDs 指向对方——正常构造路径下环不可达（构造 A 需先有 B 的 ID）。
            // toString 展开：A → 成员 B 展开 → B 的成员 A 命中 visited → 回引显示名（匿名 → unknown）。
            const idA = UnionType.getOrCreate([NumberType.getInstanceID()]);
            const idB = UnionType.getOrCreate([StringType.getInstanceID()]);
            (resolveChild(idA) as any).typeIDs = [idB];
            (resolveChild(idB) as any).typeIDs = [idA];

            // Verification: toString should complete without stack overflow (after fix).
            const result = resolveChild(idA).toString();
            assert.isString(result);
            assert.equal(result, `((${UNKNOWN_KEYWORD}))`, 'UnionType A contains B, B contains A; anonymous uses unknown');
        });
    });

    describe('IntersectionType circular (A ↔ B)', () => {
        it('IntersectionType A contains B, B contains A', { timeout: TIMEOUT_MS }, () => {
            // 同 Union 互指：typeIDs 互写对方 ID。回引匿名 → unknown，交集成员加双层括号。
            const idA = IntersectionType.getOrCreate([NumberType.getInstanceID()]);
            const idB = IntersectionType.getOrCreate([StringType.getInstanceID()]);
            (resolveChild(idA) as any).typeIDs = [idB];
            (resolveChild(idB) as any).typeIDs = [idA];

            // Verification: toString should complete without stack overflow (after fix).
            const result = resolveChild(idA).toString();
            assert.isString(result);
            assert.equal(result, `((${UNKNOWN_KEYWORD}))`, 'IntersectionType A contains B, B contains A; anonymous uses unknown');
        });
    });

    describe('UnionType ↔ IntersectionType cross circular', () => {
        it('UnionType contains IntersectionType which contains UnionType', { timeout: TIMEOUT_MS }, () => {
            // 跨类型交叉环：Union 的成员是 Inter、Inter 的成员是 Union，两者共享同一个 visited 集合。
            const idUnion = UnionType.getOrCreate([NumberType.getInstanceID()]);
            const idInter = IntersectionType.getOrCreate([StringType.getInstanceID()]);
            (resolveChild(idUnion) as any).typeIDs = [idInter];
            (resolveChild(idInter) as any).typeIDs = [idUnion];

            // Verification: toString should complete without stack overflow (after fix).
            const result = resolveChild(idUnion).toString();
            assert.isString(result);
            assert.equal(result, `((${UNKNOWN_KEYWORD}))`, 'Union contains Inter contains Union; anonymous uses unknown');
        });
    });

    describe('UnclearReferenceType circular (genericTypes A ↔ B)', () => {
        it('realGenericTypeIDs point to each other - no overflow, outputs A<B<A>>', {
            timeout: TIMEOUT_MS
        }, () => {
            // 命名类型互指：构造器对传入数组做快照（map internChild），环须注入 ID 字段——
            // A 的实参指 B、B 的实参指 A。命中环时回引显示类型名（非匿名 → A）。
            const idA = UnclearReferenceType.getOrCreate('A');
            const idB = UnclearReferenceType.getOrCreate('B');
            (resolveChild(idA) as any).realGenericTypeIDs = [idB];
            (resolveChild(idB) as any).realGenericTypeIDs = [idA];

            // Verification: Does NOT overflow - cycle detected, back-reference uses type name "A".
            const result = resolveChild(idA).toString();
            assert.isString(result);
            assert.equal(result, 'A<B<A>>', 'Cycle detected and replaced with type name back-reference');
        });
    });

    describe('TupleType self-reference', () => {
        it('TupleType contains itself in types array', { timeout: TIMEOUT_MS }, () => {
            // 单节点自环：注册拿 ID 后把自身 ID 写进 typeIDs。Tuple 保序存储（位置语义）不排序。
            const id = TupleType.getOrCreate([NumberType.getInstanceID()]);
            (resolveChild(id) as any).typeIDs = [id];

            // Verification: Does NOT overflow - same back-reference path as UnclearReferenceType.
            const result = resolveChild(id).toString();
            assert.isString(result);
            assert.equal(result, `[${UNKNOWN_KEYWORD}]`, 'TupleType self-ref uses unknown');
        });
    });

    describe('ArrayType circular (baseType contains ArrayType)', () => {
        it('ArrayType baseType is UnionType that contains the ArrayType', { timeout: TIMEOUT_MS }, () => {
            // Array→Union→Array 环：Union 的成员含 Array、Array 的 base 指回 Union。
            // setBaseType 是 @deprecated 过渡接口，测试注入场景使用（构造器无法表达环——鸡生蛋）。
            const idArr = ArrayType.getOrCreate(NumberType.getInstanceID(), 1);
            const idUnion = UnionType.getOrCreate([idArr]);
            (resolveChild(idArr) as any).baseTypeID = idUnion;

            // Verification: toString should complete without stack overflow (after fix).
            const result = resolveChild(idArr).toString();
            assert.isString(result);
            assert.equal(result, `(${UNKNOWN_KEYWORD})[]`, 'ArrayType baseType cycle uses unknown');
        });
    });

    describe('AliasType circular (realGenericTypes A ↔ B)', () => {
        it('AliasType A.realGenericTypes contains B, B.realGenericTypes contains A', { timeout: TIMEOUT_MS }, () => {
            // Construction: Create two AliasTypes with shared MethodSignature, then
            // setRealGenericTypes([aliasB]) and setRealGenericTypes([aliasA]) respectively.
            // getTypeString uses realGenericTypes?.join(',') which calls toString on each.
            const methodSig = new MethodSignature(
                0,
                new MethodSubSignature('fn', [], VoidType.getInstance())
            );
            const sigA = new AliasTypeSignature('A', methodSig);
            const sigB = new AliasTypeSignature('B', methodSig);

            const aliasA = new AliasType('A', NumberType.getInstance(), sigA);
            const aliasB = new AliasType('B', NumberType.getInstance(), sigB);
            aliasA.setRealGenericTypes([aliasB]);
            aliasB.setRealGenericTypes([aliasA]);

            // Verification: Does NOT overflow - back-reference uses type name "A".
            const result = aliasA.toString();
            assert.isString(result);
            assert.include(result, '#A<', 'AliasType A with generic');
            assert.include(result, '#B<', 'AliasType B with generic');
            assert.match(result, /<A>/, 'Cycle back-ref to A');
        });
    });

    describe('GenericType self-reference (constraint)', () => {
        it('GenericType constraint references itself', { timeout: TIMEOUT_MS }, () => {
            // setConstraint 是 @deprecated 过渡接口（身份字段后置变异）——树内存 ID 后
            // 经其写入 constraintID，测试注入场景使用（正常构造无法表达自指——鸡生蛋）。
            const genericT = resolveChild(internChild(new GenericType('T'))) as GenericType;
            genericT.setConstraint(genericT);

            // Verification: toString should complete - back-reference uses "T".
            const result = genericT.toString();
            assert.isString(result);
            assert.equal(result, 'T extends T', 'GenericType self-constraint uses name "T"');
        });
    });

    describe('GenericType self-reference (defaultType)', () => {
        it('GenericType defaultType references itself', { timeout: TIMEOUT_MS }, () => {
            // 同 constraint：经 @deprecated setDefaultType 注入自指。
            const genericT = resolveChild(internChild(new GenericType('T'))) as GenericType;
            genericT.setDefaultType(genericT);

            // Verification: toString should complete - back-reference uses "T".
            const result = genericT.toString();
            assert.isString(result);
            assert.equal(result, 'T = T', 'GenericType self-default uses name "T"');
        });
    });

    describe('ClassType circular (realGenericTypes A ↔ B)', () => {
        it('ClassType A.realGenericTypes contains B, B.realGenericTypes contains A', { timeout: TIMEOUT_MS }, () => {
            // ClassType 互指：经工厂拿 ID（不同 ClassSignature 保证两行不同值），实参 ID 互写。
            // setRealGenericTypes 为 @deprecated 过渡接口，此处作为注入通道。
            const sigA = new ClassSignature('A', FileSignature.DEFAULT, null);
            const sigB = new ClassSignature('B', FileSignature.DEFAULT, null);
            const idA = ClassType.getOrCreate(sigA);
            const idB = ClassType.getOrCreate(sigB);
            (resolveChild(idA) as any).realGenericTypeIDs = [idB];
            (resolveChild(idB) as any).realGenericTypeIDs = [idA];

            // Verification: Does NOT overflow - back-reference uses class signature.
            const result = resolveChild(idA).toString();
            assert.isString(result);
            assert.include(result, 'A<', 'ClassType A with generic');
            assert.include(result, 'B<', 'ClassType B with generic');
            assert.match(result, /A<[^>]*A>/, 'Cycle back-ref to A');
        });
    });

    describe('FunctionType circular (parameter type references function)', () => {
        it('FunctionType param type is the FunctionType itself (recursive fn)', { timeout: TIMEOUT_MS }, () => {
            // FunctionType 自指：param 的 type 指回所属 FunctionType。经 MethodParameter.setType
            // 落 typeID（param 持有点已 ID 化）。签名链 toString 沿 param.getType() 反查递归。
            const param = new MethodParameter();
            param.setName('self');
            param.setType(UnknownType.getInstance()); // placeholder, will replace

            const subSig = new MethodSubSignature('recursive', [param], VoidType.getInstance());
            const methodSig = new MethodSignature(0, subSig);
            const idFunc = FunctionType.getOrCreate(methodSig);
            param.setType(resolveChild(idFunc));

            // Verification: toString should complete - FunctionType uses %unk for cycle.
            const result = resolveChild(idFunc).toString();
            assert.isString(result);
            assert.include(result, 'recursive', 'Method name present');
            assert.include(result, UNKNOWN_KEYWORD, 'Cycle uses unknown placeholder');
        });
    });

    describe('AliasType with GenericType circular (genericTypes)', () => {
        it('AliasType genericTypes contains GenericType whose constraint references AliasType', {
            timeout: TIMEOUT_MS
        }, () => {
            // Construction: AliasType has genericTypes = [GenericType], GenericType has
            // constraint = AliasType. getTypeString uses genericTypes?.join(',') which
            // calls GenericType.toString(), which calls constraint.toString() = AliasType.toString().
            const methodSig = new MethodSignature(
                0,
                new MethodSubSignature('fn', [], VoidType.getInstance())
            );
            const sig = new AliasTypeSignature('T', methodSig);
            const aliasT = new AliasType('T', NumberType.getInstance(), sig);
            const genericT = new GenericType('T');
            genericT.setConstraint(aliasT);
            aliasT.setGenericTypes([genericT]);

            // Verification: Does NOT overflow - AliasType T contains GenericType T with constraint T.
            const result = aliasT.toString();
            assert.isString(result);
            assert.include(result, 'T', 'AliasType/GenericType name present');
        });
    });

    describe('AliasType circular (getSignature contains param type referencing self)', () => {
        it('AliasType signature MethodSubSignature has param type = the AliasType itself (type RecursiveFn = (x: RecursiveFn) => void)', {
            timeout: TIMEOUT_MS
        }, () => {
            // Construction: type RecursiveFn = (x: RecursiveFn) => void
            // AliasType.getTypeString calls getSignature().toString(), which chains to
            // MethodSubSignature.toString() -> parameterType.toString(). When param type
            // is the AliasType itself, we get infinite recursion (no visited set passed).
            const param = new MethodParameter();
            param.setName('x');
            param.setType(UnknownType.getInstance()); // placeholder

            const subSig = new MethodSubSignature('RecursiveFn', [param], VoidType.getInstance());
            const methodSig = new MethodSignature(0, subSig);
            const sig = new AliasTypeSignature('RecursiveFn', methodSig);
            const funcType = new FunctionType(methodSig);
            const aliasType = new AliasType('RecursiveFn', funcType, sig);

            param.setType(aliasType); // param type = AliasType itself

            // Verification: toString should complete without stack overflow.
            // Fix: getSignature().toString(visited) passes visited to MethodSubSignature
            // so parameterType uses toStringWithVisited(visited) for cycle detection.
            const result = aliasType.toString();
            assert.isString(result);
            assert.include(result, 'RecursiveFn', 'AliasType name present');
        });
    });

    describe('Complex chain: Union → Array → Union', () => {
        it('Union contains Array whose baseType is the Union', { timeout: TIMEOUT_MS }, () => {
            // Union→Array→Union 链式环：Array 的 base 指回含它的 Union。
            // 工厂直传 ID 表达"Array base 是 Union"半边，另半边注入 union 的成员指向 array。
            const idUnion = UnionType.getOrCreate([NumberType.getInstanceID()]);
            const idArr = ArrayType.getOrCreate(idUnion, 1);
            (resolveChild(idUnion) as any).typeIDs = [idArr];

            // Verification: toString should complete - Union contains Array of Union.
            const result = resolveChild(idUnion).toString();
            assert.isString(result);
            assert.equal(result, `(${UNKNOWN_KEYWORD})[]`, 'Union->Array->Union cycle');
        });
    });
});
