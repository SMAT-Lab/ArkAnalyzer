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

import fs from 'fs';
import path from 'path';
import { assert, expect } from 'vitest';
import { SceneConfig } from '../../src/Config';
import { Scene } from '../../src/Scene';
import { SignatureCanonicalizerRegistry } from '../../src/core/common/SignatureCanonicalizerRegistry';
import { ArkClass } from '../../src/core/model/ArkClass';
import { ViewTreeNode } from '../../src/core/graph/ViewTree';

export interface ViewTreeSceneSpec {
    kind: 'projectDir' | 'projectJson';
    dir?: string;
    config?: string;
}

export interface ViewTreeExpectation {
    name: string;
    children: ViewTreeExpectation[];
    attributes?: string[];
    stateValues?: string[];
    skip?: boolean;
}

export interface ViewTreeCase {
    id: string;
    scene: string;
    file: string;
    namespace: string | null;
    class: string | null;
    method: string | null;
    expectation: string;
    dotHash: string | null;
    skipReason: string | null;
    expect: ViewTreeExpectation;
}

export interface ViewTreeCaseManifest {
    generatedFrom: string;
    scenes: Record<string, ViewTreeSceneSpec>;
    cases: ViewTreeCase[];
}

const MANIFEST_PATH = path.join(__dirname, '../resources/viewtree/viewtree-cases.json');

export function loadViewTreeCases(): ViewTreeCaseManifest {
    return JSON.parse(fs.readFileSync(MANIFEST_PATH, 'utf8')) as ViewTreeCaseManifest;
}

export function buildViewTreeScene(manifest: ViewTreeCaseManifest, sceneKey: string): Scene {
    SignatureCanonicalizerRegistry.dispose();
    const spec = manifest.scenes[sceneKey];
    assert.isDefined(spec);
    const config = new SceneConfig();
    config.getSdksObj().push({ moduleName: '', name: 'etsSdk', path: path.join(__dirname, '../resources/Sdk') });
    const viewtreeRoot = path.join(__dirname, '../resources/viewtree');
    if (spec.kind === 'projectJson') {
        config.buildFromJson(path.join(viewtreeRoot, spec.config!));
    } else {
        config.buildFromProjectDir(path.join(viewtreeRoot, spec.dir!));
    }
    const scene = new Scene();
    if (spec.kind === 'projectJson') {
        scene.buildBasicInfo(config);
        scene.buildScene4HarmonyProject();
    } else {
        scene.buildSceneFromProjectDir(config);
    }
    scene.inferTypes();
    return scene;
}

export function findViewTreeClass(scene: Scene, testCase: ViewTreeCase): ArkClass | null {
    const arkFile = scene.getFiles().find((file) => file.getName().endsWith(testCase.file));
    assert.isDefined(arkFile, `file ${testCase.file} not found`);
    if (testCase.namespace) {
        const namespace = arkFile!.getNamespaceWithName(testCase.namespace);
        assert.isDefined(namespace, `namespace ${testCase.namespace} not found`);
        return namespace!.getClassWithName(testCase.class!);
    }
    return arkFile!.getClassWithName(testCase.class!);
}

export function expectViewTree(root: ViewTreeNode | null, expectTree: ViewTreeExpectation): void {
    if (!root) {
        assert.isDefined(root);
        return;
    }
    if (expectTree.skip) {
        return;
    }
    expect(root.name).eq(expectTree.name);
    expect(root.children.length).eq(expectTree.children.length);
    if (expectTree.attributes) {
        expect(root.attributes.size).eq(expectTree.attributes.length);
        const set = new Set(expectTree.attributes);
        root.attributes.forEach((_value, key) => {
            expect(set.has(key)).eq(true);
        });
    }
    const actualStateValues = root.stateValues;
    const expectedStateValues = expectTree.stateValues;
    if ((actualStateValues?.size ?? 0) > 0 || (expectedStateValues?.length ?? 0) > 0) {
        assert.isDefined(actualStateValues);
        assert.isDefined(expectedStateValues);
        expect(actualStateValues!.size).eq(expectedStateValues!.length);
        const set = new Set(expectedStateValues);
        actualStateValues!.forEach((value) => {
            expect(set.has(value.getName())).eq(true);
        });
    }
    root.children.forEach((child, index) => {
        expectViewTree(child, expectTree.children[index]);
    });
}
