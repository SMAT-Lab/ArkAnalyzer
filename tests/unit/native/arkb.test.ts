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
import { ArkbDecodeError, createNativeScene, decodeArkb, loadNativeAddon, NativeLoadError, type SceneSnapshot } from '../../../src/native';

const resourcesDir = path.resolve(__dirname, '..', '..', 'resources');
const projectDir = path.join(resourcesDir, 'defUseChain');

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

describe('native facade: ARKB decoding', () => {
    const available = nativeAvailable();

    it.skipIf(!available)('decodes the scene, file, class and module snapshots back to their JSON form', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const scene = facade.sceneSnapshot(false);
        expect(decodeArkb<SceneSnapshot>(facade.sceneSnapshotBinary(false))).toEqual(scene);

        const fileId = scene.files.id[0] as number;
        const fileSnapshot = facade.fileSnapshot(fileId);
        expect(decodeArkb(facade.fileSnapshotBinary(fileId)!)).toEqual(fileSnapshot);

        const delta = facade.sceneSnapshotDelta(false, [fileId]);
        expect(decodeArkb(facade.sceneSnapshotDeltaBinary(false, [fileId]))).toEqual(delta);

        const classId = scene.classes.id[0] as number;
        const classSnapshot = facade.classSceneSnapshot(classId);
        expect(decodeArkb(facade.classSceneSnapshotBinary(classId)!)).toEqual(classSnapshot);
    });

    it('rejects malformed payloads', () => {
        expect(() => decodeArkb(new Uint8Array([1, 2, 3]))).toThrow(ArkbDecodeError);
        expect(() => decodeArkb(new Uint8Array([0x58, 0x52, 0x4b, 0x42, 1]))).toThrow(ArkbDecodeError);
        expect(() => decodeArkb(new Uint8Array([0x41, 0x52, 0x4b, 0x42, 9]))).toThrow(ArkbDecodeError);
        expect(() => decodeArkb(new Uint8Array([0x41, 0x52, 0x4b, 0x42, 1, 3]))).toThrow(ArkbDecodeError);
    });
});
