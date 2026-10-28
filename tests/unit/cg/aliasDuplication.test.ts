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
import { SceneConfig, Scene, CallGraph, CallGraphBuilder, ArkClass, ArkMethod } from '../../../src';

describe('Alias class duplication Test', () => {
    let scene: Scene;
    let cg: CallGraph;

    beforeAll(() => {
        const config: SceneConfig = new SceneConfig();
        config.buildFromProjectDir('./tests/resources/callgraph/aliasDuplication');

        scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        scene.inferTypes();

        cg = new CallGraph(scene);
        const cgBuilder = new CallGraphBuilder(cg, scene);
        cgBuilder.buildRTA4WholeProject(true);
    });

    it('getClasses returns each project class object exactly once case', () => {
        const classes = scene.getClasses();
        const countByClass = new Map<ArkClass, number>();
        for (const cls of classes) {
            countByClass.set(cls, (countByClass.get(cls) ?? 0) + 1);
        }
        for (const [cls, count] of countByClass) {
            assert.equal(count, 1, `class object ${cls.getName()} enumerated ${count} times`);
        }
        const commonInterface = classes.filter(cls => cls.getName() === 'CommonInterface');
        assert.equal(commonInterface.length, 1);
    });

    it('getMethods returns each method object exactly once case', () => {
        const seen = new Set<ArkMethod>();
        for (const method of scene.getMethods()) {
            assert.isFalse(seen.has(method), `method object ${method.getSignature().toString()} collected twice`);
            seen.add(method);
        }
    });

    it('funcID to ArkMethod object mapping is injective case', () => {
        const seen = new Set<ArkMethod>();
        for (let funcId = 0; funcId < cg.getNodeNum(); funcId++) {
            const method = cg.getArkMethodByFuncID(funcId);
            if (method === null) {
                continue;
            }
            assert.isFalse(seen.has(method), `ArkMethod ${method.getSignature().toString()} resolved by multiple funcIDs`);
            seen.add(method);
        }
    });
});
