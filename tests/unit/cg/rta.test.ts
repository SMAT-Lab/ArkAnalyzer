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

import { assert, beforeAll, describe, it } from 'vitest';
import { ArkMethod, SceneConfig, Scene, CallGraph, CallGraphBuilder, CallGraphNode } from '../../../src';

function calleeNames(cg: CallGraph, method: ArkMethod): string[] {
    const cgNode = cg.getCallGraphNodeByMethod(method.getSignature());
    const names: string[] = [];
    for (const edge of cgNode.getOutgoingEdges() ?? []) {
        const callee = (edge.getDstNode() as CallGraphNode).getMethod();
        names.push(`${callee.getDeclaringClassSignature().getClassName()}.${callee.getMethodSubSignature().getMethodName()}`);
    }
    names.sort();
    return names;
}

describe('RTA test', () => {
    let scene: Scene;
    let cg: CallGraph;

    beforeAll(() => {
        const config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir('./tests/resources/callgraph/cha_rta_test');

        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        scene.inferTypes();

        cg = new CallGraph(scene);
        const cgBuilder = new CallGraphBuilder(cg, scene);

        const mainMethod = scene.getMethods().find(m => m.getName() === 'main')!;
        cgBuilder.buildRapidTypeCallGraph([mainMethod.getSignature()], true);
    });

    it('case1: inheritance test (RTA) - should include instantiated subclasses', () => {
        const makeSoundMethod = scene.getMethods().find(m => m.getName() === 'makeSound')!;
        assert.deepEqual(calleeNames(cg, makeSoundMethod), ['Cat.sound', 'Dog.sound']);
    });

    it('case2: super test (RTA) - should include instantiated implementations', () => {
        const dogSoundMethod = scene.getClasses().find(c => c.getName() === 'Dog')!
            .getMethods().find(m => m.getName() === 'sound')!;
        assert.deepEqual(calleeNames(cg, dogSoundMethod), ['Cat.sound', 'Dog.sound']);
    });
});

describe('RTA whole-project (projectStart)', () => {
    let cg: CallGraph;
    let scene: Scene;

    beforeAll(() => {
        const config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir('./tests/resources/callgraph/cha_rta_test');

        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        scene.inferTypes();

        cg = new CallGraph(scene);
        const cgBuilder = new CallGraphBuilder(cg, scene);
        cgBuilder.buildRTA4WholeProject(true);
    });

    it('builds without preset entries and still resolves instantiated virtual callees', () => {
        const entries = cg.getEntries();
        assert(entries !== undefined && entries.length > 0, 'projectStart should set CG entries');

        const makeSoundMethod = scene.getMethods().find(m => m.getName() === 'makeSound')!;
        assert.deepEqual(calleeNames(cg, makeSoundMethod), ['Cat.sound', 'Dog.sound']);
    });
});


function buildEntryCallGraph(projectDir: string): { scene: Scene; cg: CallGraph } {
    const config: SceneConfig = new SceneConfig();
    config.buildFromProjectDir(projectDir);

    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    scene.inferTypes();

    const cg = new CallGraph(scene);
    const cgBuilder = new CallGraphBuilder(cg, scene);
    const mainMethod = scene.getMethods().find(m => m.getName() === 'main')!;
    cgBuilder.buildRapidTypeCallGraph([mainMethod.getSignature()], true);
    return { scene, cg };
}

describe('RTA interface dispatch', () => {
    it('dispatches through the interface to the instantiated implementor only', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_interface');
        const makeSound = scene.getMethods().find(m => m.getName() === 'makeSound')!;
        assert.deepEqual(calleeNames(cg, makeSound), ['Dog.sound']);
    });
});

describe('RTA class-typed parameter override', () => {
    it('resolves the override of a method declared with a class-typed parameter', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_typed_param');
        const feed = scene.getMethods().find(m => m.getName() === 'feed')!;
        assert.deepEqual(calleeNames(cg, feed), ['Cow.eat', 'Food.constructor']);
    });
});

describe('RTA constructor dispatch', () => {
    it('never dispatches a base constructor call to a subclass constructor', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_constructor');
        const useBase = scene.getMethods().find(m => m.getName() === 'useBase')!;
        assert.deepEqual(calleeNames(cg, useBase), ['Base.constructor', 'Base.greet', 'Derived.greet']);
    });

    it('resolves a subclass construction through new', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_constructor');
        const useDerived = scene.getMethods().find(m => m.getName() === 'useDerived')!;
        assert.deepEqual(calleeNames(cg, useDerived), ['Derived.constructor', 'Derived.greet']);
    });
});

describe('RTA generic base override', () => {
    it('resolves the override of a generic base class', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_generic_base');
        const fill = scene.getMethods().find(m => m.getName() === 'fill')!;
        assert.deepEqual(calleeNames(cg, fill), ['NumberBox.put']);
    });
});

describe('RTA entry reachability', () => {
    it('ignores classes instantiated only in unreachable methods', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_unreachable');
        const useBase = scene.getMethods().find(m => m.getName() === 'useBase')!;
        assert.deepEqual(calleeNames(cg, useBase), ['Base.constructor', 'Base.greet']);
    });

    it('keeps them in whole-project mode', () => {
        const config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir('./tests/resources/callgraph/rta_unreachable');
        const scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        scene.inferTypes();
        const cg = new CallGraph(scene);
        new CallGraphBuilder(cg, scene).buildRTA4WholeProject(true);
        const useBase = scene.getMethods().find(m => m.getName() === 'useBase')!;
        assert.deepEqual(calleeNames(cg, useBase), ['Base.constructor', 'Base.greet', 'Ghost.greet']);
    });
});

describe('RTA namespace isolation', () => {
    it('does not dispatch across same-named classes in different namespaces', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_namespace');
        const useA = scene.getMethods().find(m => m.getName() === 'useA')!;
        const useB = scene.getMethods().find(m => m.getName() === 'useB')!;
        assert.deepEqual(calleeNames(cg, useA), ['Impl.greet']);
        assert.deepEqual(calleeNames(cg, useB), ['Impl.greet']);
    });
});

describe('RTA callback binding', () => {
    it('connects every function argument to the callee parameter call site', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_callback');
        const invoke = scene.getMethods().find(m => m.getName() === 'invoke')!;
        assert.deepEqual(calleeNames(cg, invoke), ['%dflt.first', '%dflt.second']);
    });
});

describe('RTA array literal instantiation', () => {
    it('treats an array literal as an Array instance so built-in calls resolve', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_array');
        const useArray = scene.getMethods().find(m => m.getName() === 'useArray')!;
        assert.deepEqual(calleeNames(cg, useArray), ['Array.push']);
    });
});

describe('RTA callback forwarding', () => {
    it('forwards a callback parameter into the next callee slot', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_callback_forward');
        const schedule = scene.getMethods().find(m => m.getName() === 'schedule')!;
        assert.deepEqual(calleeNames(cg, schedule), ['%dflt.job']);
    });
});

describe('RTA field callback', () => {
    it('connects an instance callback field to the invocation site', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_field_callback');
        const invoke = scene.getClasses().find(c => c.getName() === 'Holder')!
            .getMethods().find(m => m.getName() === 'invoke')!;
        assert.deepEqual(calleeNames(cg, invoke), ['%dflt.onReady']);
    });
});


describe('RTA SDK dispatch gate', () => {
    it('keeps SDK declared targets reachable without a local new', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_sdk_gate');
        const usePromise = scene.getMethods().find(m => m.getName() === 'usePromise')!;
        assert.deepEqual(calleeNames(cg, usePromise), ['%dflt.%AM0$usePromise', 'Promise.then', 'PromiseConstructor.resolve']);
    });
});

describe('RTA Callback class-typed slot', () => {
    it('binds a function argument to a Callback<T>-typed parameter', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_class_callback');
        const notify = scene.getMethods().find(m => m.getName() === 'notify')!;
        assert.deepEqual(calleeNames(cg, notify), ['%dflt.onReady']);
    });
});

describe('RTA closure capture', () => {
    it('resolves a captured callback parameter through the closure environment', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_closure');
        const runLater = scene.getMethods().find(m => m.getName() === 'runLater')!;
        assert.deepEqual(calleeNames(cg, runLater), ['%dflt.%AM1$runLater']);
        const wrapper = scene.getMethods().find(m => m.getName() === '%AM1$runLater')!;
        assert.deepEqual(calleeNames(cg, wrapper), ['%dflt.job']);
    });
});

describe('RTA built-in container whitelist', () => {
    it('does not synthesize a callback edge for Array.push', () => {
        const { scene, cg } = buildEntryCallGraph('./tests/resources/callgraph/rta_container');
        const useArray = scene.getMethods().find(m => m.getName() === 'useArray')!;
        assert.deepEqual(calleeNames(cg, useArray), ['Array.push']);
    });
});
