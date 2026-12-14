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

import { existsSync, mkdtempSync, readFileSync, rmSync } from 'fs';
import { tmpdir } from 'os';
import * as path from 'path';
import { describe, expect, it } from 'vitest';
import { buildSceneConfigFromProject, Scene } from '../../../src';
import { ScenePrinter } from '../../../src/save/PrinterBuilder';
import { loadNativeAddon, NativeLoadError } from '../../../src/native';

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

const resourcesDir = path.resolve(__dirname, '..', '..', 'resources');
const projectDir = path.join(resourcesDir, 'defUseChain');
const arkUiProjectDir = path.join(resourcesDir, 'scene');

interface NativeFileLike {
    id: number;
    name: string;
    getClassesDirectly(): Array<{ name: string }>;
}

describe('native parity', () => {
    it.skipIf(!nativeAvailable())('builds the same files and top-level classes as the TypeScript core', () => {
        const config = buildSceneConfigFromProject(projectDir, undefined);
        const tsScene = new Scene();
        tsScene.buildSceneFromProjectDir(config);

        const addon = loadNativeAddon();
        const nativeScene = new addon.NativeScene();
        nativeScene.buildSceneFromProjectDir(projectDir, null);

        const tsFileNames = tsScene.getFiles().map(file => file.getName());
        expect(nativeScene.projectFileNames()).toEqual(tsFileNames);

        const nativeFiles = nativeScene.getFiles() as NativeFileLike[];
        expect(nativeFiles.length).toBe(tsFileNames.length);
        for (let index = 0; index < nativeFiles.length; index++) {
            const tsClasses = tsScene
                .getFiles()
                [index].getClasses()
                .map(cls => cls.getName())
                .sort();
            const nativeClasses = nativeFiles[index]
                .getClassesDirectly()
                .map(cls => cls.name)
                .sort();
            expect(nativeClasses).toEqual(tsClasses);
        }
    });

    it.skipIf(!nativeAvailable())('returns identical text IR for a plain project and an ArkUI struct project', () => {
        for (const project of [projectDir, arkUiProjectDir]) {
            compareTextIr(project);
        }
    });

    it('surfaces a stable error code when the addon is missing', () => {
        let addon;
        try {
            addon = loadNativeAddon();
        } catch (error) {
            expect(error).toBeInstanceOf(NativeLoadError);
            expect((error as NativeLoadError).code).toMatch(/^ARK_E_/);
            return;
        }
        expect(addon.nativeApiVersion()).toBe(1);
    });
});

function compareTextIr(projectDirPath: string): void {
        const config = buildSceneConfigFromProject(projectDirPath, undefined);
        const tsScene = new Scene();
        tsScene.buildSceneFromProjectDir(config);
        tsScene.inferTypes(1);

        const outputDir = mkdtempSync(path.join(tmpdir(), 'ark-native-ir-'));
        new ScenePrinter(tsScene, outputDir).dumpToIR();

        const addon = loadNativeAddon();
        const nativeScene = new addon.NativeScene();
        nativeScene.buildSceneFromProjectDir(projectDirPath, null);
        nativeScene.inferTypes(1);

        const files = nativeScene.getFiles() as NativeFileLike[];
        expect(files.length).toBeGreaterThan(0);
        let compared = 0;
        for (const file of files) {
            const tsIrPath = path.join(outputDir, `${file.name}.ir`);
            if (!existsSync(tsIrPath)) {
                continue;
            }
            compared++;
            expect(nativeScene.dumpFileToIr(file.id)).toBe(readFileSync(tsIrPath, 'utf-8'));
        }
        expect(compared).toBeGreaterThan(0);
        rmSync(outputDir, { recursive: true, force: true });
}
