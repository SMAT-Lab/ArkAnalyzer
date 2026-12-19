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
import { createNativeScene, loadNativeAddon, NativeLoadError } from '../../../src/native';

const modulesProject = path.resolve(__dirname, '..', '..', '..', 'rust', 'crates', 'arkanalyzer-core', 'tests', 'fixtures', 'modules', 'project');

function nativeAvailable(): boolean {
    try {
        loadNativeAddon();
        return true;
    } catch (error) {
        if (error instanceof NativeLoadError) {
            return false;
        }
        throw error;
    }
}

describe('native facade: module snapshots', () => {
    const available = nativeAvailable();

    it.skipIf(!available)('returns a snapshot for every module and rejects unknown ids', () => {
        const facade = createNativeScene();
        facade.buildByModule(modulesProject);
        const modules = facade.modules();
        expect(modules.length).toBeGreaterThan(0);
        for (const module of modules) {
            const snapshot = facade.moduleSnapshot(module.id);
            expect(snapshot).not.toBeNull();
            expect(snapshot!.counts.files).toBe(module.fileCount);
            for (const fileId of snapshot!.files.id) {
                expect(snapshot!.files.id).toContain(fileId);
            }
        }
        const classSnapshot = facade.classSceneSnapshot(facade.sceneSnapshot(false).classes.id[0] as number);
        expect(classSnapshot).not.toBeNull();
        expect(classSnapshot!.counts.classes).toBe(1);
        for (const methodClass of classSnapshot!.methods.classId) {
            expect(methodClass).toBe(classSnapshot!.classes.id[0]);
        }
        const classBytes = facade.classSceneSnapshotBinary(classSnapshot!.classes.id[0] as number);
        expect(classBytes).not.toBeNull();
        expect(Array.from(classBytes!.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(classBytes!.length).toBeGreaterThan(8);
        expect(facade.classSceneSnapshotBinary(999999)).toBeNull();
        expect(facade.classSceneSnapshot(999999)).toBeNull();
        const moduleBytes = facade.moduleSnapshotBinary(modules[0].id);
        expect(moduleBytes).not.toBeNull();
        expect(Array.from(moduleBytes!.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(moduleBytes!.length).toBeGreaterThan(8);
        expect(facade.moduleSnapshotBinary(999999)).toBeNull();
        const namespaceSnapshot = facade.namespaceSceneSnapshot(999999);
        expect(namespaceSnapshot).toBeNull();
        const methodId = facade.sceneSnapshot(false).methods.id[0] as number;
        const methodSnapshot = facade.methodSceneSnapshot(methodId);
        expect(methodSnapshot).not.toBeNull();
        expect(methodSnapshot!.counts.methods).toBe(1);
        expect(methodSnapshot!.methods.id).toEqual([methodId]);
        expect(facade.methodSceneSnapshot(999999)).toBeNull();
        const methodBytes = facade.methodSceneSnapshotBinary(methodId);
        expect(methodBytes).not.toBeNull();
        expect(Array.from(methodBytes!.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(facade.moduleSnapshot(999999)).toBeNull();
        expect(facade.moduleSnapshot(-1)).toBeNull();
    });
});
