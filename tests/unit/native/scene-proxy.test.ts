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
import { afterEach, describe, expect, it } from 'vitest';
import { Scene } from '../../../src/Scene';
import { SceneConfig } from '../../../src/Config';
import { SignatureCanonicalizerRegistry } from '../../../src/core/common/SignatureCanonicalizerRegistry';
import { loadNativeAddon, NativeLoadError, NATIVE_ENABLE_ENV } from '../../../src/native';
import { LEGACY_TS_ENV } from '../../../src/native/protocol';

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

function buildScene(projectPath: string, legacy: boolean): Scene {
    SignatureCanonicalizerRegistry.dispose();
    const saved = process.env[LEGACY_TS_ENV];
    if (legacy) {
        process.env[LEGACY_TS_ENV] = '1';
    } else {
        Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
    }
    try {
        const config = new SceneConfig();
        config.buildFromProjectDir(projectPath);
        const scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        return scene;
    } finally {
        if (saved === undefined) {
            Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        } else {
            process.env[LEGACY_TS_ENV] = saved;
        }
    }
}

interface SceneSnapshot {
    files: string[];
    classes: string[];
    methods: string[];
}

function snapshot(scene: Scene): SceneSnapshot {
    const files: string[] = [];
    const classes: string[] = [];
    const methods: string[] = [];
    for (const file of scene.getFiles()) {
        files.push(file.getName());
        for (const cls of file.getClasses()) {
            classes.push(`${file.getName()}#${cls.getName()}`);
            for (const method of cls.getMethods()) {
                methods.push(`${file.getName()}#${cls.getName()}.${method.getName()}`);
            }
        }
    }
    return { files: files.sort(), classes: classes.sort(), methods: methods.sort() };
}

const projectDir = path.resolve(__dirname, '..', '..', 'resources', 'defUseChain');

describe('Scene native proxy', () => {
    afterEach(() => {
        Reflect.deleteProperty(process.env, NATIVE_ENABLE_ENV);
        SignatureCanonicalizerRegistry.dispose();
    });

    it.skipIf(!nativeAvailable())('exposes the same files, classes and methods as the TypeScript core', () => {
        const tsSnapshot = snapshot(buildScene(projectDir, true));

        process.env[NATIVE_ENABLE_ENV] = '1';
        const nativeScene = buildScene(projectDir, false);
        const nativeSnapshot = snapshot(nativeScene);
        const scene = nativeScene;

        expect(nativeSnapshot.files).toEqual(tsSnapshot.files);
        expect(nativeSnapshot.classes).toEqual(tsSnapshot.classes);
        expect(nativeSnapshot.methods).toEqual(tsSnapshot.methods);

        const file = scene.getFiles()[0];
        expect(file.getCode().length).toBeGreaterThan(0);
        expect(file.getAST()?.statements.length).toBeGreaterThan(0);
    });

    it.skipIf(!nativeAvailable())('hydrates native bodies from the file JSON', () => {
        process.env[NATIVE_ENABLE_ENV] = '1';
        const scene = buildScene(projectDir, false);
        const methods = scene
            .getFiles()
            .flatMap(file => file.getClasses())
            .flatMap(arkClass => arkClass.getMethods());
        const withBody = methods.filter(method => method.getBody() !== undefined);
        expect(withBody.length).toBeGreaterThan(0);
        const withStatements = withBody.filter(method => (method.getBody()!.getCfg().getStmts().length ?? 0) > 0);
        expect(withStatements.length).toBeGreaterThan(0);
        for (const method of withBody) {
            expect(method.getBody()!.getCfg().getDeclaringMethod().getName()).toBe(method.getName());
        }
    });
});
