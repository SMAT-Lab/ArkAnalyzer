/*
 * Copyright (c) 2024-2026 Huawei Device Co., Ltd.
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

import { assert, beforeAll, describe, expect, it, vi } from 'vitest';
import path from 'path';
import {
    ArkAssignStmt,
    ArkClass,
    ArkFile,
    ArkInstanceFieldRef,
    ArkStaticFieldRef,
    ClassType,
    CONSTRUCTOR_NAME,
    MethodSignature,
    Printer,
    Scene,
    SceneConfig,
    TypeInference,
} from '../../src';
import { OperandOriginalPositions_Expect_IR } from '../resources/inferType/IRChange/OperandOriginalPositionsExpect';
import { testMethodStmts } from './common';
import { ArkIRFilePrinter } from '../../src/save/arkir/ArkIRFilePrinter';
import { SignatureCanonicalizerRegistry } from '../../src';

describe('StaticSingleAssignmentFormer Test', () => {
    let scene: Scene;
    let methods: ReturnType<Scene['getMethods']>;

    beforeAll(() => {
        SignatureCanonicalizerRegistry.dispose();
        let config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir(path.join(__dirname, '../resources/save'));
        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        methods = scene.getMethods();
    });

    it('inferTypeInMethod case', () => {
        let method = methods[0];
        if (method == null) {
            assert.isNotNull(methods);
            return;
        }

        const spy = vi.spyOn(method, 'getBody');
        TypeInference.inferTypeInMethod(method);
        expect(spy).toHaveBeenCalledTimes(14);
    });

    it('inferSimpleTypeInMethod case', () => {
        if (methods == null) {
            assert.isNotNull(methods);
            return;
        }

        for (const method of methods) {
            const spy = vi.spyOn(method, 'getBody');
            TypeInference.inferSimpleTypeInMethod(method);
            expect(spy).toHaveBeenCalledTimes(1);
        }
    });
});

describe('Infer Method Return Type', () => {
    let scene: Scene;
    let sampleClass: ArkClass | null | undefined;

    beforeAll(() => {
        SignatureCanonicalizerRegistry.dispose();
        let config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir(path.join(__dirname, '../resources/inferType'));
        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        sampleClass = scene
            .getFiles()
            .find(file => file.getName() === 'inferSample.ts')
            ?.getClassWithName('Sample');
    });

    it('constructor method return type infer case', () => {
        assert.isDefined(sampleClass);
        assert.isNotNull(sampleClass);

        let method = (sampleClass as ArkClass).getMethodWithName(CONSTRUCTOR_NAME);
        assert.isNotNull(method);
        let signature = method?.getImplementationSignature();
        assert.isDefined(signature);
        assert.isNotNull(signature);
        TypeInference.inferSignatureReturnType(signature!, method!);
        expect(signature?.toString()).toEqual('@inferType/inferSample.ts: Sample.constructor()');
        assert.isTrue(signature?.getReturnType() instanceof ClassType);
        expect(signature?.getReturnType().toString()).toEqual('@inferType/inferSample.ts: Sample');
    });

    it('declare method return type infer case', () => {
        assert.isDefined(sampleClass);
        assert.isNotNull(sampleClass);

        let method = (sampleClass as ArkClass).getMethodWithName('sampleMethod');
        assert.isNotNull(method);
        TypeInference.inferTypeInMethod(method!);
        let signatures = method?.getDeclareSignatures();
        assert.isDefined(signatures);
        assert.isNotNull(signatures);
        expect((signatures as MethodSignature[])[0].toString()).toEqual('@inferType/inferSample.ts: Sample.sampleMethod()');
        assert.isTrue((signatures as MethodSignature[])[0].getReturnType() instanceof ClassType);
        expect((signatures as MethodSignature[])[0].getReturnType().toString()).toEqual('@inferType/inferSample.ts: Sample');
        expect((signatures as MethodSignature[])[1].toString()).toEqual('@inferType/inferSample.ts: Sample.sampleMethod(number)');
        assert.isTrue((signatures as MethodSignature[])[1].getReturnType() instanceof ClassType);
        expect((signatures as MethodSignature[])[1].getReturnType().toString()).toEqual('@inferType/inferSample.ts: Sample');

        let signature = method?.getImplementationSignature();
        assert.isDefined(signature);
        assert.isNotNull(signature);
        expect(signature?.toString()).toEqual('@inferType/inferSample.ts: Sample.sampleMethod(number)');
        assert.isTrue(signature?.getReturnType() instanceof ClassType);
        expect(signature?.getReturnType().toString()).toEqual('@inferType/inferSample.ts: Sample');
    });

    it('method return with any type infer case', () => {
        const method = scene
            .getFiles()
            .find(file => file.getName() === 'inferSample.ts')
            ?.getDefaultClass()
            .getMethodWithName('returnWithAny');
        assert.isDefined(method);
        assert.isNotNull(method);

        TypeInference.inferTypeInMethod(method!);
        const returnType = method?.getReturnType();
        assert.isDefined(returnType);
        assert.equal(returnType!.toString(), 'any[]');
    });
});

describe('infer order', () => {
    let scene: Scene;

    beforeAll(() => {
        SignatureCanonicalizerRegistry.dispose();
        let config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir(path.join(__dirname, '../resources/inferType/exportAll'));
        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
    });

    it('file order case', () => {
        // 新不变量：builtFileOrder（setFile 后序记录）为拓扑序，推断期按其正序遍历——
        // sortByDependency 已随该不变量删除。
        const reg = SignatureCanonicalizerRegistry.getInstance();
        const arkFiles = scene
            .getBuiltFileOrder()
            .map(id => reg.fileSigCanonicalizer.getModel(id))
            .filter((f): f is ArkFile => f !== undefined);
        assert.equal(arkFiles.length, scene.getFiles().length);
        // toMapKey is the collision-free identity projection (projectName + fileName).
        const expectedOrders = ['@exportAll/util/test2.ets: ', '@exportAll/main/MyComponent.ets: ', '@exportAll/main/Index.ets: '];
        arkFiles.forEach((file, index) => {
            assert.equal(file.getFileSignature().toMapKey(), expectedOrders[index]);
        });
    });
});

describe('IR Changes with Type Inference Test', () => {
    let scene: Scene;

    beforeAll(() => {
        SignatureCanonicalizerRegistry.dispose();
        let config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir(path.join(__dirname, '../resources/inferType/IRChange'));
        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        scene.inferTypes();
    });

    it('operand original positions case', () => {
        testMethodStmts(scene, 'OperandOriginalPositionsTest.ts', OperandOriginalPositions_Expect_IR.stmts, 'Sample', 'testOperandOriginalPositions');
    });
});

describe('Import Type Inference Test', () => {
    let scene: Scene;

    beforeAll(() => {
        SignatureCanonicalizerRegistry.dispose();
        let config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir(path.join(__dirname, '../resources/typeInference/importType'));
        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        scene.inferTypes();
    });

    const CASE1_EXPECT = `class %dflt {
  %dflt(): void {
    label0:
      this = this: @importType/MyComponent2.ets: %dflt
      return
  }
}
import * as XX from './MyComponent';
import {f, MyComponent} from './MyComponent';
@Component
struct MyComponent2 {
  %instInit(): void {
    label0:
      this = this: @importType/MyComponent2.ets: MyComponent2
      return
  }

  static %statInit(): void {
    label0:
      this = this: @importType/MyComponent2.ets: MyComponent2
      return
  }

  constructor(##storage?: LocalStorage): @importType/MyComponent2.ets: MyComponent2 {
    label0:
      ##storage = parameter0: LocalStorage
      this = this: @importType/MyComponent2.ets: MyComponent2
      instanceinvoke this.<@importType/MyComponent2.ets: MyComponent2.%instInit()>()
      return this
  }

  build(): void {
    label0:
      this = this: @importType/MyComponent2.ets: MyComponent2
      %0 = staticinvoke <@%unk/%unk: Row.create()>()
      %1 = new @importType/MyComponent2.ets: %AC0$MyComponent2-build
      %1 = instanceinvoke %1.<@importType/MyComponent2.ets: %AC0$MyComponent2-build.constructor()>()
      %1.<@importType/MyComponent2.ets: %AC0$MyComponent2-build.status1> = 'aaa'
      %1.<@importType/MyComponent2.ets: %AC0$MyComponent2-build.status2> = 'bbb'
      %1.<@importType/MyComponent2.ets: %AC0$MyComponent2-build.callback> = %AM0$build
      instanceinvoke XX.<@importType/MyComponent.ets: MyComponent.constructor(string)>(%1)
      %2 = new @importType/MyComponent2.ets: %AC1$MyComponent2-build
      %2 = instanceinvoke %2.<@importType/MyComponent2.ets: %AC1$MyComponent2-build.constructor()>()
      %2.<@importType/MyComponent2.ets: %AC1$MyComponent2-build.status1> = 'xxxx'
      %3 = new @importType/MyComponent.ets: MyComponent
      %3 = instanceinvoke %3.<@importType/MyComponent.ets: MyComponent.constructor(string)>(%2)
      %4 = staticinvoke <@%unk/%unk: View.create()>(%3)
      staticinvoke <@%unk/%unk: View.pop()>()
      staticinvoke <@%unk/%unk: Row.pop()>()
      return
  }

  %AM0$build(): void {
    label0:
      this = this: @importType/MyComponent2.ets: MyComponent2
      instanceinvoke console.<@%unk/%unk: %unk.log()>('cccc')
      staticinvoke <@importType/MyComponent.ets: %dflt.f(string)>('hello')
      staticinvoke <@importType/MyComponent.ets: %dflt.f(string)>('hello2')
      return
  }
}
object %AC0$MyComponent2-build {
  status1: string
  status2: string
  callback: @importType/MyComponent2.ets: MyComponent2.%AM0$build()

  %instInit(): void {
    label0:
      this = this: @importType/MyComponent2.ets: %AC0$MyComponent2-build
      return
  }

  constructor(): @importType/MyComponent2.ets: %AC0$MyComponent2-build {
    label0:
      this = this: @importType/MyComponent2.ets: %AC0$MyComponent2-build
      instanceinvoke this.<@importType/MyComponent2.ets: %AC0$MyComponent2-build.%instInit()>()
      return this
  }
}
object %AC1$MyComponent2-build {
  status1: string

  %instInit(): void {
    label0:
      this = this: @importType/MyComponent2.ets: %AC1$MyComponent2-build
      return
  }

  constructor(): @importType/MyComponent2.ets: %AC1$MyComponent2-build {
    label0:
      this = this: @importType/MyComponent2.ets: %AC1$MyComponent2-build
      instanceinvoke this.<@importType/MyComponent2.ets: %AC1$MyComponent2-build.%instInit()>()
      return this
  }
}
`;

    it('case1: ', () => {
        let arkfile = scene.getFiles().find(value => {
            return value.getName().endsWith('MyComponent2.ets');
        });
        assert.isDefined(arkfile);
        let printer: Printer = new ArkIRFilePrinter(arkfile!);
        let ir = printer.dump();
        expect(ir).eq(CASE1_EXPECT);
    });
});

describe('Static Params Field Ref Retire With Replacement Test', () => {
    let scene: Scene;

    beforeAll(() => {
        SignatureCanonicalizerRegistry.dispose();
        let config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir(path.join(__dirname, '../resources/inferType/StaticRefInNonAssignStmt'));
        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
    });

    const getAssignStmtWithInstanceFieldRef = (methodName: string): ArkAssignStmt | undefined => {
        const method = scene
            .getFiles()
            .find(file => file.getName() === 'StaticRefInNonAssignStmtTest.ts')
            ?.getClassWithName('Sample')
            ?.getMethodWithName(methodName);
        assert.isDefined(method);
        const stmts = method!.getCfg()?.getStmts();
        assert.isDefined(stmts);
        return stmts!.find(stmt => stmt instanceof ArkAssignStmt && stmt.getRightOp() instanceof ArkInstanceFieldRef) as ArkAssignStmt | undefined;
    };

    it('params+static refs keep resolvable signature after replacement case', () => {
        const nsStmt = getAssignStmtWithInstanceFieldRef('returnNamespaceConst');
        const enumStmt = getAssignStmtWithInstanceFieldRef('returnEnumMember');
        assert.isDefined(nsStmt);
        assert.isDefined(enumStmt);
        const oldNsRef = nsStmt!.getRightOp() as ArkInstanceFieldRef;
        const oldEnumRef = enumStmt!.getRightOp() as ArkInstanceFieldRef;

        scene.inferTypes();

        // formal 命中（enum 成员）：埋葬带归宿，旧 ref 经 getReplacement 三级兜底跟随。
        assert.equal(oldEnumRef.getFieldSignature().toString(), '@StaticRefInNonAssignStmt/StaticRefInNonAssignStmtTest.ts: Color.[static]Red');
        // formal miss（namespace const）：行共享——旧 ref 与新 staticRef 持同一 temp 行，
        // 就地演进对旧 ref 实时可见（视图同步）。
        assert.equal(oldNsRef.getFieldSignature().toString(), '@StaticRefInNonAssignStmt/StaticRefInNonAssignStmtTest.ts: NS.[static]flag');
        assert.isTrue(nsStmt!.getRightOp() instanceof ArkStaticFieldRef);
        assert.isTrue(enumStmt!.getRightOp() instanceof ArkStaticFieldRef);
        // 行共享 / 带归宿埋葬路径不产生钉活标记（该场景集无 ArkArrayRef / getter 替换）。
        assert.equal(SignatureCanonicalizerRegistry.getInstance().tempFieldSigCanonicalizer.getStats().pinnedCount, 0);
    });
});

describe('Pinned Temp Row on Non-FieldRef Replacement Test', () => {
    let scene: Scene;

    beforeAll(() => {
        SignatureCanonicalizerRegistry.dispose();
        let config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir(path.join(__dirname, '../resources/inferType/FieldRefRetireScenarios'));
        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
    });

    const getInstanceFieldRef = (methodName: string, pred: (ref: ArkInstanceFieldRef) => boolean): ArkInstanceFieldRef | undefined => {
        const method = scene
            .getFiles()
            .find(file => file.getName() === 'FieldRefRetireScenariosTest.ts')
            ?.getClassWithName('Sample')
            ?.getMethodWithName(methodName);
        assert.isDefined(method);
        const stmts = method!.getCfg()?.getStmts();
        assert.isDefined(stmts);
        const refs: ArkInstanceFieldRef[] = [];
        for (const stmt of stmts!) {
            for (const v of stmt.getDefAndUses()) {
                if (v instanceof ArkInstanceFieldRef) {
                    refs.push(v);
                }
            }
        }
        return refs.find(pred);
    };

    it('dynamic array and getter replacement keep old refs resolvable case', () => {
        const dynamicRef = getInstanceFieldRef('readUnionArray', r => r.isDynamic());
        const getterRef = getInstanceFieldRef('readGetter', r => r.getFieldName() === 'val');
        assert.isDefined(dynamicRef);
        assert.isDefined(getterRef);
        const dynamicTempId = dynamicRef!.getTempSigID();
        const getterTempId = getterRef!.getTempSigID();

        scene.inferTypes();

        // 产物（ArkArrayRef/invokeExpr）无字段归宿可记——旧 ref 的 temp 行钉活，
        // 仍持有旧 ref 的一方可解析（修复前：无归宿 retire 使三级查找全落空）。
        assert.isDefined(dynamicRef!.getFieldSignature());
        assert.isDefined(getterRef!.getFieldSignature());
        // 钉活行带 pinned 标记（未来批量清理的埋点证据）。
        const tempFieldSigTable = SignatureCanonicalizerRegistry.getInstance().tempFieldSigCanonicalizer;
        assert.isTrue(tempFieldSigTable.isPinned(dynamicTempId!));
        assert.isTrue(tempFieldSigTable.isPinned(getterTempId!));
        const pinned = tempFieldSigTable.pinnedIds();
        assert.include(pinned, dynamicTempId!);
        assert.include(pinned, getterTempId!);
    });
});
