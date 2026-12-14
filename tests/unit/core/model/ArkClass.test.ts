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

import { assert, beforeAll, describe, expect, it } from 'vitest';
import {
    ArkAssignStmt,
    ArkClass,
    ArkInstanceInvokeExpr,
    ArkMethod,
    ClassSignature,
    ClassType,
    CONSTRUCTOR_NAME,
    FullPosition,
    GlobalRef,
    Local,
    MethodSignature,
    Stmt,
    SUPER_NAME,
    THIS_NAME,
} from '../../../../src';
import path from 'path';
import { assertStmtsEqual, buildScene, fullPositionArray2String } from '../../common';
import { SignatureCanonicalizerRegistry } from '../../../../src/core/common/SignatureCanonicalizerRegistry';
import {
    Class_With_Static_Init_Block_Expect,
    ClassWithFieldAndConstructor,
    ClassWithFieldAndParamConstructor,
    ClassWithGeneratedConstructor,
    ClassWithParamProperty,
    ClassWithSuperConstructor,
    EnumClass,
    InterfaceClass,
    ObjClass,
    SubObjClass,
    SubTypeLiteralClass,
    TypeLiteralClass,
    New_Class_In_Default_Method,
    New_Class_In_Function,
    ClassAConstructorIR,
    ClassBConstructorIR,
    ClassCConstructorIR,
    ClassDConstructorIR,
    ClassEConstructorIR,
    ClassFConstructorIR,
    ClassGConstructorIR,
    ClassHConstructorIR,
    EnumClass2,
    EnumClass3,
    EnumClass4,
} from '../../../resources/model/class/ClassExpect';
import { ArkIRClassPrinter } from '../../../../src/save/arkir/ArkIRClassPrinter';
import { ArkIRMethodPrinter } from '../../../../src/save/arkir/ArkIRMethodPrinter';

function checkAllMethodsStmtsCfg(arkClass: ArkClass): void {
    for (const method of arkClass.getMethods(true)) {
        const stmts = method.getCfg()?.getStmts();
        if (stmts === undefined) {
            continue;
        }
        for (const stmt of stmts) {
            assert.isDefined(stmt.getCfg());
        }
    }
}

function checkAllMethodsLocalDef(arkClass: ArkClass): void {
    for (const method of arkClass.getMethods(true)) {
        const locals = method.getBody()?.getLocals().values();
        if (locals === undefined) {
            continue;
        }
        for (const local of locals) {
            assert.isDefined(local.getDeclaringStmt());
            assert.isNotNull(local.getDeclaringStmt());
        }
    }
}

describe('ArkClass Test', () => {
    let scene: ReturnType<typeof buildScene>;

    beforeAll(() => {
        scene = buildScene(path.join(__dirname, '../../../resources/model/class'));
    });

    it('forEachMethod yields getMethods order and contents and supports early exit', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'class.ts');
        const arkClass = arkFile?.getClassWithName('TestClass');
        assert.isDefined(arkClass);

        const expectedAll = arkClass!.getMethods(true).map(m => m.getName());
        const visitedAll: string[] = [];
        arkClass!.forEachMethod(m => {
            visitedAll.push(m.getName());
            return true;
        }, true);
        expect(visitedAll).toEqual(expectedAll);

        const expectedDefault = arkClass!.getMethods().map(m => m.getName());
        const visitedDefault: string[] = [];
        arkClass!.forEachMethod(m => {
            visitedDefault.push(m.getName());
            return true;
        });
        expect(visitedDefault).toEqual(expectedDefault);

        const expectedTwo = expectedDefault.slice(0, 2);
        const visitedTwo: string[] = [];
        arkClass!.forEachMethod(m => {
            visitedTwo.push(m.getName());
            return visitedTwo.length < 2;
        });
        expect(visitedTwo).toEqual(expectedTwo);
    });

    it('get method with matched signature', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'class.ts');
        const arkClass = arkFile?.getClassWithName('TestClass');
        const arkMethod = arkClass?.getMethodWithName('testMethod');

        assert.isNotNull(arkClass);
        assert.isDefined(arkMethod);
        assert.isNotNull(arkMethod);
        const matchedSignature = new MethodSignature((arkClass as ArkClass).getClassSigID(), (arkMethod as ArkMethod).getSubSignature());
        const method = arkClass?.getMethod(matchedSignature);
        assert.isDefined(method);
        assert.isNotNull(method);
        expect(method?.getLine()).toEqual(19);
    });

    it('get method with unmatched signature', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'class.ts');
        const arkClass = arkFile?.getClassWithName('TestClass');
        const arkMethod = arkClass?.getMethodWithName('testMethod');

        assert.isNotNull(arkClass);
        assert.isDefined(arkMethod);
        assert.isNotNull(arkMethod);
        const clsSignature = new ClassSignature('newClass', (arkClass as ArkClass).getDeclaringArkFile().getFileSignature());
        const unmatchedSignature = new MethodSignature(
            SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.getOrCreateId(clsSignature),
            (arkMethod as ArkMethod).getSubSignature()
        );
        const method = arkClass?.getMethod(unmatchedSignature);
        assert.isNull(method);
    });

    it('static block', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'ClassWithStaticInitBlock.ts');
        assert.isDefined(arkFile);

        const staticInitNamePrefix = '%stat';
        const assertStaticBlockEqual = (arkClass: ArkClass, classExpect: any) => {
            for (const arkMethod of arkClass.getMethods(true)) {
                const methodName = arkMethod.getName();
                if (methodName.startsWith(staticInitNamePrefix)) {
                    const methodExpect = classExpect[methodName];
                    const methodSignature = arkMethod.getSignature();
                    const methodSignatureExpect = methodExpect.methodSignature;
                    expect(methodSignature.toString()).toEqual(methodSignatureExpect);

                    assertStmtsEqual(arkMethod.getCfg()?.getStmts() as Stmt[], methodExpect.stmts, false);
                }
            }
        };

        const classCase1 = arkFile?.getClassWithName('Case1');
        assert.isTrue(classCase1 instanceof ArkClass);
        const classCase1Expect = Class_With_Static_Init_Block_Expect.Case1;
        assertStaticBlockEqual(classCase1 as ArkClass, classCase1Expect);

        const classCase2 = arkFile?.getClassWithName('Case2');
        assert.isTrue(classCase2 instanceof ArkClass);
        const classCase2Expect = Class_With_Static_Init_Block_Expect.Case2;
        assertStaticBlockEqual(classCase2 as ArkClass, classCase2Expect);

        const classCase3 = arkFile?.getClassWithName('Case3');
        assert.isTrue(classCase3 instanceof ArkClass);
        const classCase3Expect = Class_With_Static_Init_Block_Expect.Case3;
        assertStaticBlockEqual(classCase3 as ArkClass, classCase3Expect);
    });

    it('init methods should record used globals from field initializers', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'ClassWithStaticInitBlock.ts');
        assert.isDefined(arkFile);

        const expectGlobalRecorded = (className: string, globalName: string): void => {
            const arkClass = arkFile!.getClassWithName(className);
            assert.isTrue(arkClass instanceof ArkClass);

            const instUsed = arkClass!.getInstanceInitMethod().getBody()?.getUsedGlobals()?.get(globalName);
            expect(instUsed).toBeDefined();
            expect(instUsed).toBeInstanceOf(GlobalRef);

            const statUsed = arkClass!.getStaticInitMethod().getBody()?.getUsedGlobals()?.get(globalName);
            expect(statUsed).toBeDefined();
            expect(statUsed).toBeInstanceOf(GlobalRef);

            const method = arkClass!.getMethodWithName('foo')?.getBody()?.getUsedGlobals()?.get(globalName);
            expect(method).toBeDefined();
            expect(method).toBeInstanceOf(GlobalRef);
        };

        expectGlobalRecorded('Case4', 'globalClassField');
        expectGlobalRecorded('Case5', 'forwardGlobalClassField');
        expectGlobalRecorded('Case6', 'importedGlobalClassField');
        expectGlobalRecorded('Case7', 'ImportedGlobalNS');
        expectGlobalRecorded('Case8', 'SameFileNS');
        expectGlobalRecorded('Case9', 'OuterNS');
    });

    it('unused globals should not be recorded in init method usedGlobals', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'ClassWithStaticInitBlock.ts');
        assert.isDefined(arkFile);
        const classCase4 = arkFile!.getClassWithName('Case4');
        assert.isTrue(classCase4 instanceof ArkClass);

        const instGlobals = classCase4!.getInstanceInitMethod().getBody()?.getUsedGlobals();
        expect(instGlobals?.get('globalClassField')).toBeDefined();
        expect(instGlobals?.has('globalClassField2')).toBe(false);
        expect(instGlobals?.size).toBe(1);

        const statGlobals = classCase4!.getStaticInitMethod().getBody()?.getUsedGlobals();
        expect(statGlobals?.get('globalClassField')).toBeDefined();
        expect(statGlobals?.has('globalClassField2')).toBe(false);
        expect(statGlobals?.size).toBe(1);
    });

    it('stmt cfg', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'class.ts');
        const arkClass = arkFile?.getClassWithName('TestClass');

        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });
});

describe('ArkClass Constructor and Init Method Test', () => {
    let scene: ReturnType<typeof buildScene>;
    let arkFile: ReturnType<typeof scene.getFiles>[number] | undefined;

    beforeAll(() => {
        scene = buildScene(path.join(__dirname, '../../../resources/model/class'));
        arkFile = scene.getFiles().find(file => file.getName() === 'ClassWithConstructor.ts');
    });

    it('class with generated constructor', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithNoConstructor');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, ClassWithGeneratedConstructor);
        assert.isTrue(arkClass?.getMethodWithName('test')?.isPublic());

        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('class with field and constructor', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithNoParamConstructor');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, ClassWithFieldAndConstructor);
        assert.isTrue(arkClass?.getFieldWithName('a')?.isPublic());
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('class with static field and constructor has params', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithParamsConstructor');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, ClassWithFieldAndParamConstructor);
        assert.isTrue(arkClass?.getStaticFieldWithName('a')?.isPublic());
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('class with super constructor', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithSuperConstructor');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, ClassWithSuperConstructor);
        assert.isTrue(arkClass?.getFieldWithName('c')?.isPublic());
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('class with param property', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithParamProperty');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, ClassWithParamProperty);
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });
});

describe('ArkClass with Other Category Test', () => {
    let scene: ReturnType<typeof buildScene>;
    let arkFile: ReturnType<typeof scene.getFiles>[number] | undefined;

    beforeAll(() => {
        scene = buildScene(path.join(__dirname, '../../../resources/model/class'));
        arkFile = scene.getFiles().find(file => file.getName() === 'ClassWithOtherCategory.ts');
    });

    it('interface class', async () => {
        const arkClass = arkFile?.getClassWithName('TestInterface');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, InterfaceClass);
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('enum class', async () => {
        const arkClass = arkFile?.getClassWithName('TestEnum');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, EnumClass);
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('enum class 2', async () => {
        const arkClass = arkFile?.getClassWithName('TestEnum2');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, EnumClass2);
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('enum class 3', async () => {
        const arkClass = arkFile?.getClassWithName('TestEnum3');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, EnumClass3);
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('enum class 4', async () => {
        const arkClass = arkFile?.getClassWithName('TestEnum4');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        let printer = new ArkIRClassPrinter(arkClass!);
        let ir = printer.dump();
        assert.equal(ir, EnumClass4);
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('type literal class', async () => {
        const typeLiteral = arkFile?.getDefaultClass().getDefaultArkMethod()?.getBody()?.getAliasTypeByName('TestLiteral');
        assert.isDefined(typeLiteral);
        assert.isNotNull(typeLiteral);

        assert.isTrue(typeLiteral!.getOriginalType() instanceof ClassType);
        const className = (typeLiteral!.getOriginalType() as ClassType).getClassSignature().getClassName();
        const literalClass = arkFile?.getClassWithName(className);
        assert.isDefined(literalClass);
        assert.isNotNull(literalClass);
        let printer = new ArkIRClassPrinter(literalClass!);
        let ir = printer.dump();
        assert.equal(ir, TypeLiteralClass);
        checkAllMethodsStmtsCfg(literalClass!);
        checkAllMethodsLocalDef(literalClass!!);

        const subLiteralClassType = literalClass?.getFieldWithName('b')?.getType();
        assert.isDefined(subLiteralClassType);
        assert.isTrue(subLiteralClassType instanceof ClassType);
        const subClassName = (subLiteralClassType as ClassType).getClassSignature().getClassName();
        const subLiteralClass = arkFile?.getClassWithName(subClassName);
        assert.isDefined(subLiteralClass);
        assert.isNotNull(subLiteralClass);
        let subClassPrinter = new ArkIRClassPrinter(subLiteralClass!);
        let subIr = subClassPrinter.dump();
        assert.equal(subIr, SubTypeLiteralClass);
        checkAllMethodsStmtsCfg(subLiteralClass!);
        checkAllMethodsLocalDef(subLiteralClass!);
    });

    it('object class', async () => {
        const objectClassLocal = arkFile?.getDefaultClass().getDefaultArkMethod()?.getBody()?.getLocals().get('testObj');
        assert.isDefined(objectClassLocal);

        assert.isTrue(objectClassLocal!.getType() instanceof ClassType);
        const objClassName = (objectClassLocal!.getType() as ClassType).getClassSignature().getClassName();
        const objClass = arkFile?.getClassWithName(objClassName);
        assert.isDefined(objClass);
        assert.isNotNull(objClass);
        let printer = new ArkIRClassPrinter(objClass!);
        let ir = printer.dump();
        assert.equal(ir, ObjClass);
        checkAllMethodsStmtsCfg(objClass!);
        checkAllMethodsLocalDef(objClass!);

        const subObjClassType = objClass?.getFieldWithName('b')?.getType();
        assert.isDefined(subObjClassType);
        assert.isTrue(subObjClassType instanceof ClassType);
        const subObjClassName = (subObjClassType as ClassType).getClassSignature().getClassName();
        const subObjClass = arkFile?.getClassWithName(subObjClassName);
        assert.isDefined(subObjClass);
        assert.isNotNull(subObjClass);
        let subClassPrinter = new ArkIRClassPrinter(subObjClass!);
        let subIr = subClassPrinter.dump();
        assert.equal(subIr, SubObjClass);
        checkAllMethodsStmtsCfg(subObjClass!);
        checkAllMethodsLocalDef(subObjClass!);
    });
});

describe('ArkClass with Heritage Class Test', () => {
    let scene: ReturnType<typeof buildScene>;
    let arkFile: ReturnType<typeof scene.getFiles>[number] | undefined;

    beforeAll(() => {
        scene = buildScene(path.join(__dirname, '../../../resources/model/class'));
        arkFile = scene.getFiles().find(file => file.getName() === 'ClassWithHeritage.ts');
    });

    it('extended class without constructor', async () => {
        const arkClass = arkFile?.getClassWithName('A');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        const extendedClass = arkClass!.getExtendedClasses().get('B');
        assert.isDefined(extendedClass);
        assert.equal(extendedClass!.getSignature().toString(), '@class/ClassWithHeritage.ts: B');
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('extended class with constructor', async () => {
        const arkClass = arkFile?.getClassWithName('B');
        assert.isDefined(arkClass);
        assert.isNotNull(arkClass);
        const extendedClass = arkClass!.getExtendedClasses().get('Q');
        assert.isDefined(extendedClass);
        assert.equal(extendedClass!.getSignature().toString(), '@class/ClassWithHeritage.ts: Q');
        checkAllMethodsStmtsCfg(arkClass!);
        checkAllMethodsLocalDef(arkClass!);
    });

    it('parent class and child class both generated constructor', async () => {
        const parentConsMth = arkFile?.getClassWithName('A')?.getMethodWithName(CONSTRUCTOR_NAME);
        const ChildConsMth = arkFile?.getClassWithName('B')?.getMethodWithName(CONSTRUCTOR_NAME);
        assert.isDefined(parentConsMth);
        assert.isNotNull(parentConsMth);
        assert.isDefined(ChildConsMth);
        assert.isNotNull(ChildConsMth);

        const parentConsMthIR = new ArkIRMethodPrinter(parentConsMth!);
        const childConsMthIR = new ArkIRMethodPrinter(ChildConsMth!);
        assert.equal(parentConsMthIR.dump(), ClassAConstructorIR);
        assert.equal(childConsMthIR.dump(), ClassBConstructorIR);
    });

    it('parent class with constructor and child class without constructor', async () => {
        const parentConsMth = arkFile?.getClassWithName('C')?.getMethodWithName(CONSTRUCTOR_NAME);
        const ChildConsMth = arkFile?.getClassWithName('D')?.getMethodWithName(CONSTRUCTOR_NAME);
        assert.isDefined(parentConsMth);
        assert.isNotNull(parentConsMth);
        assert.isDefined(ChildConsMth);
        assert.isNotNull(ChildConsMth);

        const parentConsMthIR = new ArkIRMethodPrinter(parentConsMth!);
        const childConsMthIR = new ArkIRMethodPrinter(ChildConsMth!);
        assert.equal(parentConsMthIR.dump(), ClassCConstructorIR);
        assert.equal(childConsMthIR.dump(), ClassDConstructorIR);
    });

    it('parent class and child class both with constructor', async () => {
        const ChildConsMth = arkFile?.getClassWithName('E')?.getMethodWithName(CONSTRUCTOR_NAME);
        assert.isDefined(ChildConsMth);
        assert.isNotNull(ChildConsMth);

        const childConsMthIR = new ArkIRMethodPrinter(ChildConsMth!);
        assert.equal(childConsMthIR.dump(), ClassEConstructorIR);
    });

    it('parent class is imported from other file', async () => {
        const ChildConsMth = arkFile?.getClassWithName('F')?.getMethodWithName(CONSTRUCTOR_NAME);
        assert.isDefined(ChildConsMth);
        assert.isNotNull(ChildConsMth);

        const childConsMthIR = new ArkIRMethodPrinter(ChildConsMth!);
        assert.equal(childConsMthIR.dump(), ClassFConstructorIR);
    });

    it('parent class also has super class', async () => {
        const ChildConsMth = arkFile?.getClassWithName('G')?.getMethodWithName(CONSTRUCTOR_NAME);
        assert.isDefined(ChildConsMth);
        assert.isNotNull(ChildConsMth);

        const childConsMthIR = new ArkIRMethodPrinter(ChildConsMth!);
        assert.equal(childConsMthIR.dump(), ClassGConstructorIR);
    });

    it('can not find parent class', async () => {
        const ChildConsMth = arkFile?.getClassWithName('H')?.getMethodWithName(CONSTRUCTOR_NAME);
        assert.isDefined(ChildConsMth);
        assert.isNotNull(ChildConsMth);

        const childConsMthIR = new ArkIRMethodPrinter(ChildConsMth!);
        assert.equal(childConsMthIR.dump(), ClassHConstructorIR);
    });

    it('method only in parent class', async () => {
        const method = arkFile?.getClassWithName('D')?.getMethodWithName('goo');
        const stmts = method?.getCfg()?.getStmts();
        assert.isDefined(stmts);

        assert.isAtLeast(stmts!.length, 3);
        assert.equal(stmts![1].toString(), 'instanceinvoke this.<@class/ClassWithHeritage.ts: C.foo()>()');
        // B1 (round10): super.foo() keeps the 'super' base (the historical super→this
        // normalization removed) — the IR now preserves the super-vs-this distinction.
        assert.equal(stmts![2].toString(), 'instanceinvoke super.<@class/ClassWithHeritage.ts: C.foo()>()');

        const thisLocalStmts = method?.getBody()?.getLocals().get(THIS_NAME)?.getUsedStmts();
        assert.isDefined(thisLocalStmts);
        // Only the this.foo() statement stays on this's use chain (super.foo() no longer
        // normalized onto it).
        assert.isAtLeast(thisLocalStmts!.length, 1);
        assert.equal(thisLocalStmts![0].toString(), 'instanceinvoke this.<@class/ClassWithHeritage.ts: C.foo()>()');

        const superLocal = method?.getBody()?.getLocals().get(SUPER_NAME);
        assert.isUndefined(superLocal);
    });

    it('method in both parent and child class', async () => {
        const method = arkFile?.getClassWithName('E')?.getMethodWithName('goo');
        const stmts = method?.getCfg()?.getStmts();
        assert.isDefined(stmts);

        assert.isAtLeast(stmts!.length, 3);
        assert.equal(stmts![1].toString(), 'instanceinvoke this.<@class/ClassWithHeritage.ts: E.foo()>()');
        // B1 (round10): super.foo() keeps the 'super' base and resolves the member from
        // the base class (declaring C — the correct super lookup semantics).
        assert.equal(stmts![2].toString(), 'instanceinvoke super.<@class/ClassWithHeritage.ts: C.foo()>()');

        const thisLocalStmts = method?.getBody()?.getLocals().get(THIS_NAME)?.getUsedStmts();
        assert.isDefined(thisLocalStmts);
        // Only the this.foo() statement stays on this's use chain.
        assert.isAtLeast(thisLocalStmts!.length, 1);
        assert.equal(thisLocalStmts![0].toString(), 'instanceinvoke this.<@class/ClassWithHeritage.ts: E.foo()>()');

        const superLocal = method?.getBody()?.getLocals().get(SUPER_NAME);
        assert.isUndefined(superLocal);
    });

    it('invoke expr with super class of super class', async () => {
        const method = arkFile?.getClassWithName('G')?.getMethodWithName('goo');
        const stmts = method?.getCfg()?.getStmts();
        assert.isDefined(stmts);

        assert.isAtLeast(stmts!.length, 2);
        assert.equal(stmts![1].toString(), 'instanceinvoke this.<@class/ClassWithHeritage.ts: C.foo()>()');

        const thisLocal = method?.getBody()?.getLocals().get(THIS_NAME);
        assert.isDefined(thisLocal);
        assert.equal(thisLocal!.getType().toString(), '@class/ClassWithHeritage.ts: G');
        const thisLocalStmts = thisLocal!.getUsedStmts();
        assert.isAtLeast(thisLocalStmts!.length, 1);
        assert.equal(thisLocalStmts![0].toString(), 'instanceinvoke this.<@class/ClassWithHeritage.ts: C.foo()>()');

        const superLocal = method?.getBody()?.getLocals().get(SUPER_NAME);
        assert.isUndefined(superLocal);
    });
});

describe('Object Literal Generated ArkClass Test', () => {
    let scene: ReturnType<typeof buildScene>;

    beforeAll(() => {
        scene = buildScene(path.join(__dirname, '../../../resources/arkIRTransformer/expression'));
    });

    it('object literal generates accurate ArkClass structure', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'ObjectLiteralExpressionTest.ts');
        assert.isDefined(arkFile);

        const testMethod = arkFile?.getDefaultClass().getMethodWithName('createLiteralInMethod');
        assert.isDefined(testMethod);

        const objLocal = testMethod?.getBody()?.getLocals().get('literalObject');
        assert.isDefined(objLocal);
        assert.isTrue(objLocal!.getType() instanceof ClassType);

        const objClassName = (objLocal!.getType() as ClassType).getClassSignature().getClassName();
        const objClass = arkFile?.getClassWithName(objClassName);
        assert.isDefined(objClass);
        assert.isNotNull(objClass);

        const fields = objClass!.getFields();
        expect(fields.map(field => field.getName())).toEqual(['leftValue', 'rightValue']);
        expect(fields.map(field => field.getType().toString())).toEqual(['number', 'number']);

        const instInitStmts = objClass!.getInstanceInitMethod().getCfg()?.getStmts();
        assert.isDefined(instInitStmts);
        expect(instInitStmts?.length).toEqual(2);
        expect(instInitStmts?.[0].toString()).toEqual(`this = this: @expression/ObjectLiteralExpressionTest.ts: ${objClassName}`);
        expect(instInitStmts?.[1].toString()).toEqual('return');

        const constructorStmts = objClass!.getMethodWithName(CONSTRUCTOR_NAME)?.getCfg()?.getStmts();
        assert.isDefined(constructorStmts);
        expect(constructorStmts?.length).toEqual(3);
        expect(constructorStmts?.[1].toString()).toEqual(`instanceinvoke this.<@expression/ObjectLiteralExpressionTest.ts: ${objClassName}.%instInit()>()`);
        expect(constructorStmts?.[2].toString()).toEqual('return this');
    });

    it('object literal with parameter field access generates accurate ArkClass structure', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'ObjectLiteralExpressionTest.ts');
        assert.isDefined(arkFile);

        const fooMethod = arkFile?.getDefaultClass().getMethodWithName('createLiteralFromOtherClassField');
        assert.isDefined(fooMethod);

        const resLocal = fooMethod?.getBody()?.getLocals().get('targetObject');
        assert.isDefined(resLocal);
        assert.isTrue(resLocal!.getType() instanceof ClassType);

        const objClassName = (resLocal!.getType() as ClassType).getClassSignature().getClassName();
        const objClass = arkFile?.getClassWithName(objClassName);
        assert.isDefined(objClass);
        assert.isNotNull(objClass);

        const fields = objClass!.getFields();
        expect(fields.map(field => field.getName())).toEqual(['targetValue']);
        expect(fields.map(field => field.getType().toString())).toEqual(['number']);

        const stmts = fooMethod?.getCfg()?.getStmts();
        assert.isDefined(stmts);
        const fieldLoadStmt = stmts?.find(stmt => stmt.toString().includes(': SourceFieldHolder.sourceValue>')) as ArkAssignStmt | undefined;
        const fieldAssignStmt = stmts?.find(stmt => stmt.toString().includes('.targetValue> =')) as ArkAssignStmt | undefined;
        assert.isDefined(fieldLoadStmt);
        assert.isDefined(fieldAssignStmt);
        assert.isTrue(fieldLoadStmt?.getLeftOp() instanceof Local);
        assert.equal(fieldAssignStmt?.getRightOp(), fieldLoadStmt?.getLeftOp());
    });

    it('object literal method properties are indexed and resolvable (A2: arkMethods fill)', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'ObjectLiteralMethodTest.ts');
        assert.isDefined(arkFile);

        const buildCounter = arkFile?.getDefaultClass().getMethodWithName('buildCounter');
        assert.isDefined(buildCounter);
        const counterLocal = buildCounter?.getBody()?.getLocals().get('counter');
        assert.isDefined(counterLocal);
        assert.isTrue(counterLocal!.getType() instanceof ClassType);

        const objClassName = (counterLocal!.getType() as ClassType).getClassSignature().getClassName();
        const objClass = arkFile?.getClassWithName(objClassName);
        assert.isDefined(objClass);
        assert.isNotNull(objClass);

        // A2 (round10): method properties reach addMethod finalization — they appear in
        // getMethods() and the name index (previously the arkMethods array was never
        // filled, leaving getMethodWithName/findPropertyInClass/round29 normalization
        // blind on object-literal method properties and the dump omitting them).
        expect(objClass!.getMethods().map(m => m.getName())).toEqual(['increment', 'double']);
        assert.isDefined(objClass!.getMethodWithName('increment'));
        assert.isDefined(objClass!.getMethodWithName('double'));

        // this.increment() inside double(): the round29 normalization now matches the
        // unique same-name method — direct formal signature, no temp stub.
        const doubleStmts = objClass!.getMethodWithName('double')?.getCfg()?.getStmts();
        assert.isDefined(doubleStmts);
        const incrementInvokes = doubleStmts!
            .map(stmt => (stmt.getExprs() ?? []).find(expr => expr instanceof ArkInstanceInvokeExpr))
            .filter((expr): expr is ArkInstanceInvokeExpr => expr instanceof ArkInstanceInvokeExpr);
        expect(incrementInvokes.length).toEqual(2);
        for (const invoke of incrementInvokes) {
            expect(invoke.getMethodSigID()).toBeGreaterThan(0);
            expect(invoke.getMethodSignature().toString()).toEqual(`@expression/ObjectLiteralMethodTest.ts: ${objClassName}.increment()`);
        }
    });
});

describe('New Class Test', () => {
    let scene: ReturnType<typeof buildScene>;

    beforeAll(() => {
        scene = buildScene(path.join(__dirname, '../../../resources/model/class'));
    });

    it('new class ir', async () => {
        const arkFile = scene.getFiles().find(file => file.getName() === 'class.ts');

        const defaultMethod = arkFile?.getDefaultClass().getDefaultArkMethod();
        assert.isDefined(defaultMethod);
        assert.isNotNull(defaultMethod);
        let defaultPrinter = new ArkIRMethodPrinter(defaultMethod!);
        let defaultIr = defaultPrinter.dump();
        assert.equal(defaultIr, New_Class_In_Default_Method);

        const assignLocal1 = defaultMethod?.getBody()?.getLocals().get('%0');
        assert.isDefined(assignLocal1);
        assert.equal(assignLocal1?.getType().toString(), '@class/class.ts: TestClass');
        const defaultStmts = defaultMethod!.getBody()?.getCfg().getStmts();
        assert.isDefined(defaultStmts);
        assert.isAtLeast(defaultStmts!.length, 3);
        assert.equal(
            fullPositionArray2String(defaultStmts![3].getOperandOriginalPositions()!),
            '[[[28, 5], [28, 17]], [[28, 20], [28, 35]], [[28, 20], [28, 35]], [[28, 20], [28, 35]]]'
        );

        const testMethod = arkFile?.getDefaultClass().getMethodWithName('test');
        assert.isDefined(testMethod);
        assert.isNotNull(testMethod);
        let testPrinter = new ArkIRMethodPrinter(testMethod!);
        let testIr = testPrinter.dump();
        assert.equal(testIr, New_Class_In_Function);

        const assignLocal2 = testMethod?.getBody()?.getLocals().get('%0');
        assert.isDefined(assignLocal2);
        assert.equal(assignLocal2?.getType().toString(), '@class/class.ts: TestClass');
        const testStmts = testMethod!.getBody()?.getCfg().getStmts();
        assert.isDefined(testStmts);
        assert.isAtLeast(testStmts!.length, 3);
        assert.equal(
            fullPositionArray2String(testStmts![3].getOperandOriginalPositions()!),
            '[[[32, 9], [32, 21]], [[32, 24], [32, 39]], [[32, 24], [32, 39]], [[32, 24], [32, 39]]]'
        );
    });
});

describe('ArkClass Position Test', () => {
    let scene: ReturnType<typeof buildScene>;
    let arkFile: ReturnType<typeof scene.getFiles>[number] | undefined;

    beforeAll(() => {
        scene = buildScene(path.join(__dirname, '../../../resources/model/class'));
        arkFile = scene.getFiles().find(file => file.getName() === 'ClassWithConstructor.ts');
    });

    it('test getOriginFullPosition for ClassWithNoConstructor class', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithNoConstructor');
        assert.isDefined(arkClass);

        const position = arkClass!.getOriginFullPosition();
        assert.isDefined(position);
        expect(position!.getFirstLine()).eq(16);
        expect(position!.getFirstCol()).eq(1);
        expect(position!.getLastLine()).eq(20);
        expect(position!.getLastCol()).eq(2);
    });

    it('test getLine for ClassWithNoConstructor class', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithNoConstructor');
        assert.isDefined(arkClass);
        expect(arkClass!.getLine()).eq(16);
    });

    it('test getColumn for ClassWithNoConstructor class', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithNoConstructor');
        assert.isDefined(arkClass);
        expect(arkClass!.getColumn()).eq(1);
    });

    it('test getOriginFullPosition for ClassWithParamsConstructor class', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithParamsConstructor');
        assert.isDefined(arkClass);

        const position = arkClass!.getOriginFullPosition();
        assert.isDefined(position);
        expect(position!.getFirstLine()).eq(30);
        expect(position!.getFirstCol()).eq(1);
        expect(position!.getLastLine()).eq(37);
        expect(position!.getLastCol()).eq(2);
    });

    it('test getLine for ClassWithParamsConstructor class', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithParamsConstructor');
        assert.isDefined(arkClass);
        expect(arkClass!.getLine()).eq(30);
    });

    it('test getColumn for ClassWithParamsConstructor class', async () => {
        const arkClass = arkFile?.getClassWithName('ClassWithParamsConstructor');
        assert.isDefined(arkClass);
        expect(arkClass!.getColumn()).eq(1);
    });
});

describe('ArkClass packed origin position', () => {
    it('returns undefined when no position is set', () => {
        const arkClass = new ArkClass();
        expect(arkClass.getOriginFullPosition()).toBeUndefined();
        expect(arkClass.getLine()).toBe(-1);
        expect(arkClass.getColumn()).toBe(-1);
    });

    it('round-trips setOriginFullPosition', () => {
        const arkClass = new ArkClass();
        arkClass.setOriginFullPosition(new FullPosition(3, 4, 5, 6));
        const position = arkClass.getOriginFullPosition()!;
        expect(position.getFirstLine()).toBe(3);
        expect(position.getFirstCol()).toBe(4);
        expect(position.getLastLine()).toBe(5);
        expect(position.getLastCol()).toBe(6);
        expect(arkClass.getLine()).toBe(3);
        expect(arkClass.getColumn()).toBe(4);
    });

    it('setLine/setColumn update only the first packed word', () => {
        const arkClass = new ArkClass();
        arkClass.setOriginFullPosition(new FullPosition(3, 4, 5, 6));
        arkClass.setLine(7);
        arkClass.setColumn(8);
        const position = arkClass.getOriginFullPosition()!;
        expect(position.getFirstLine()).toBe(7);
        expect(position.getFirstCol()).toBe(8);
        expect(position.getLastLine()).toBe(5);
        expect(position.getLastCol()).toBe(6);
    });
});

describe('ArkClass ts2cxxFuncMap lazy storage', () => {
    it('creates the map on demand and preserves insertion order', () => {
        const arkClass = new ArkClass();
        const internal = arkClass as unknown as { ts2cxxFuncMap?: unknown };
        expect(internal.ts2cxxFuncMap).toBeUndefined();

        const map = arkClass.getTs2cxxFuncMap();
        expect(internal.ts2cxxFuncMap).toBe(map);
        expect(map.size).toBe(0);

        arkClass.addTs2cxxFuncMapElement('first', []);
        arkClass.addTs2cxxFuncMapElement('second', []);
        arkClass.addTs2cxxFuncMapElement('first', []);
        expect(map.size).toBe(2);
        expect([...map.keys()]).toEqual(['first', 'second']);
        expect(arkClass.getTs2cxxFuncMap()).toBe(map);
    });
});

describe('ArkClass heritageClasses lazy storage', () => {
    interface HeritageMapLike {
        size: number;
        keys(): IterableIterator<string>;
        get(key: string): unknown;
    }

    it('creates the map on demand and preserves heritage order', () => {
        const arkClass = new ArkClass();
        const internal = arkClass as unknown as { heritageClasses?: HeritageMapLike };
        expect(internal.heritageClasses).toBeUndefined();
        expect(arkClass.getSuperClassName()).toBe('');

        arkClass.addHeritageClassName('Base');
        const map = internal.heritageClasses;
        assert.isDefined(map);
        expect(map!.size).toBe(1);
        expect(arkClass.getSuperClassName()).toBe('Base');

        arkClass.addHeritageClassName('IFace');
        expect(arkClass.getImplementedInterfaceNames()).toEqual(['IFace']);
        expect(arkClass.hasImplementedInterface('IFace')).toBe(true);
        expect(arkClass.hasImplementedInterface('Base')).toBe(false);

        arkClass.addHeritageClassName('Base');
        expect([...map!.keys()]).toEqual(['Base', 'IFace']);
        expect(map!.get('Base')).toBeUndefined();
    });

    it('stores heritage info and keeps insertion order in the compact map', () => {
        const arkClass = new ArkClass();
        const info = { baseClass: undefined, isVirtual: true, access: 'public' };
        arkClass.addHeritageClassName('Base');
        arkClass.addHeritageClassNameWithInfo('VirtualBase', info);

        const map = (arkClass as unknown as { heritageClasses: HeritageMapLike }).heritageClasses;
        expect([...map.keys()]).toEqual(['Base', 'VirtualBase']);
        expect(map.get('VirtualBase')).toBe(info);
    });
});
