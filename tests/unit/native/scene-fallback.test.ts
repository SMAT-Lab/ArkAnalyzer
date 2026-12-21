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
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { buildSceneConfigFromProject, Scene } from '../../../src';
import { loadNativeAddon, NativeLoadError, resetNativeAddonCache } from '../../../src/native';
import { LEGACY_TS_ENV, NATIVE_ENABLE_ENV, NATIVE_MODE_ENV, NATIVE_PATH_ENV, NATIVE_STRICT_ENV } from '../../../src/native/protocol';
import { getNativeFallbackReason } from '../../../src/native/scene-session';

const projectDir = path.resolve(__dirname, '..', '..', 'resources', 'defUseChain');

function addonAvailable(): boolean {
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
const envKeys = [NATIVE_ENABLE_ENV, NATIVE_MODE_ENV, NATIVE_PATH_ENV, NATIVE_STRICT_ENV, LEGACY_TS_ENV];

describe('native scene fallback', () => {
    const saved = new Map<string, string | undefined>();

    beforeEach(() => {
        saved.clear();
        for (const key of envKeys) {
            saved.set(key, process.env[key]);
        }
        resetNativeAddonCache();
    });

    afterEach(() => {
        for (const [key, value] of saved) {
            if (value === undefined) {
                Reflect.deleteProperty(process.env, key);
            } else {
                process.env[key] = value;
            }
        }
        resetNativeAddonCache();
    });

    it('falls back to the TypeScript core with an explicit warning when the addon cannot load', () => {
        process.env[NATIVE_ENABLE_ENV] = '1';
        process.env[NATIVE_PATH_ENV] = path.join(projectDir, 'missing-addon.node');
        Reflect.deleteProperty(process.env, NATIVE_STRICT_ENV);
        Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        resetNativeAddonCache();
        const warning = vi.spyOn(process, 'emitWarning').mockImplementation(() => undefined);

        const scene = new Scene();
        scene.buildSceneFromProjectDir(buildSceneConfigFromProject(projectDir, undefined));

        expect(getNativeFallbackReason(scene)).toBeDefined();
        expect(scene.getFiles().length).toBeGreaterThan(0);
        expect(warning).toHaveBeenCalled();
        warning.mockRestore();
    });

    it('falls back silently in auto mode', () => {
        Reflect.deleteProperty(process.env, NATIVE_ENABLE_ENV);
        process.env[NATIVE_MODE_ENV] = 'auto';
        process.env[NATIVE_PATH_ENV] = path.join(projectDir, 'missing-addon.node');
        Reflect.deleteProperty(process.env, NATIVE_STRICT_ENV);
        Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        resetNativeAddonCache();
        const warning = vi.spyOn(process, 'emitWarning').mockImplementation(() => undefined);

        const scene = new Scene();
        scene.buildSceneFromProjectDir(buildSceneConfigFromProject(projectDir, undefined));

        expect(getNativeFallbackReason(scene)).toBeDefined();
        expect(scene.getFiles().length).toBeGreaterThan(0);
        expect(warning).not.toHaveBeenCalled();
        warning.mockRestore();
    });

    it.skipIf(!addonAvailable())('uses the native core in auto mode when the addon loads', () => {
        Reflect.deleteProperty(process.env, NATIVE_ENABLE_ENV);
        process.env[NATIVE_MODE_ENV] = 'auto';
        Reflect.deleteProperty(process.env, NATIVE_STRICT_ENV);
        Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        resetNativeAddonCache();

        const scene = new Scene();
        scene.buildSceneFromProjectDir(buildSceneConfigFromProject(projectDir, undefined));

        expect(getNativeFallbackReason(scene)).toBeUndefined();
        expect(scene.getFiles().length).toBeGreaterThan(0);
    });

    it('rethrows the native error in strict mode', () => {
        process.env[NATIVE_ENABLE_ENV] = '1';
        process.env[NATIVE_PATH_ENV] = path.join(projectDir, 'missing-addon.node');
        process.env[NATIVE_STRICT_ENV] = '1';
        Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        resetNativeAddonCache();

        const scene = new Scene();
        expect(() => scene.buildSceneFromProjectDir(buildSceneConfigFromProject(projectDir, undefined))).toThrow();
    });

    it('never attempts the addon when the legacy switch is on', () => {
        process.env[NATIVE_ENABLE_ENV] = '1';
        process.env[NATIVE_PATH_ENV] = path.join(projectDir, 'missing-addon.node');
        process.env[LEGACY_TS_ENV] = '1';
        Reflect.deleteProperty(process.env, NATIVE_STRICT_ENV);
        resetNativeAddonCache();

        const scene = new Scene();
        scene.buildSceneFromProjectDir(buildSceneConfigFromProject(projectDir, undefined));

        expect(getNativeFallbackReason(scene)).toBeUndefined();
        expect(scene.getFiles().length).toBeGreaterThan(0);
    });
});
