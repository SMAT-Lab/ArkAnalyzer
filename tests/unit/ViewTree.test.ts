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
import * as crypto from 'crypto';
import { Scene, ViewTreePrinter } from '../../src';
import { Decorator } from '../../src/core/base/Decorator';
import { ArkField } from '../../src/core/model/ArkField';
import { buildViewTreeScene, expectViewTree, findViewTreeClass, loadViewTreeCases, ViewTreeCase } from './viewtreeCases';

const manifest = loadViewTreeCases();

const casesByScene = new Map<string, ViewTreeCase[]>();
for (const testCase of manifest.cases) {
    const group = casesByScene.get(testCase.scene);
    if (group) {
        group.push(testCase);
    } else {
        casesByScene.set(testCase.scene, [testCase]);
    }
}

for (const [sceneKey, cases] of casesByScene) {
    describe(`viewtree ${sceneKey}`, () => {
        let scene: Scene;
        beforeAll(() => {
            scene = buildViewTreeScene(manifest, sceneKey);
        });
        for (const testCase of cases) {
            const runner = testCase.skipReason ? it.skip : it;
            runner(testCase.id, async () => {
                assert.isNull(testCase.method, 'method level cases must declare skipReason');
                const arkClass = findViewTreeClass(scene, testCase);
                assert.isDefined(arkClass);
                const viewTree = arkClass!.getViewTree();
                assert.isDefined(viewTree);
                expectViewTree(viewTree!.getRoot(), testCase.expect);

                if (testCase.id === 'normal/ParentComponent') {
                    const root = viewTree!.getRoot();
                    root?.children[3].stateValuesTransfer?.forEach((value, key) => {
                        expect(value.getName()).eq('countDownStartValue');
                        expect(key.getName()).eq('count');
                    });
                }

                if (testCase.id === 'normal/ControlCenterComplexToggleLayout') {
                    const fieldType = viewTree!.getClassFieldType('mComplexToggleLayout');
                    expect((fieldType as Decorator).getKind()).eq('StorageLink');
                    const stateValues = viewTree!.getStateValues();
                    expect(stateValues.size).eq(2);
                    expect(stateValues.get(arkClass!.getFieldWithName('mComplexToggleLayout') as ArkField)?.size).eq(2);
                }

                if (testCase.dotHash) {
                    const printer = new ViewTreePrinter(viewTree!);
                    expect(crypto.createHash('sha256').update(printer.dump()).digest('base64url')).eq(testCase.dotHash);
                }
            });
        }
    });
}

describe('viewtree decorators', () => {
    let scene: Scene;
    beforeAll(() => {
        scene = buildViewTreeScene(manifest, 'root');
    });

    it('detects @Entry and @Component on LocalStorageTest1', () => {
        const arkFile = scene.getFiles().find((file) => file.getName().endsWith('LocalStorageTest1.ets'));
        const arkClass = arkFile?.getClassWithName('LocalStorageTest1');
        expect(arkClass?.hasEntryDecorator()).eq(true);
        expect(arkClass?.hasComponentDecorator()).eq(true);
    });

    it('detects @Builder on a builder method', () => {
        const arkFile = scene.getFiles().find((file) => file.getName().endsWith('bindContentCoverTest.ets'));
        const method = arkFile?.getClassWithName('bindContentCoverTest')?.getMethodWithName('myBuilder');
        assert.isDefined(method);
        expect(method!.getDecorators().some((decorator) => decorator.getKind() === 'Builder')).eq(true);
    });

    it('detects @Entry on ParentComponent', () => {
        const arkFile = scene.getFiles().find((file) => file.getName().endsWith('ParentComponent.ets'));
        const arkClass = arkFile?.getClassWithName('ParentComponent');
        expect(arkClass?.hasEntryDecorator()).eq(true);
    });
});
