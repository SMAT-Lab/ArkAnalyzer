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

import { NativeScene } from './binding';
import { NativeSceneFacade } from './convert';
import { ArkNativeError } from './errors';
import { loadNativeAddon } from './loader';
import { nativeCoreEnabled } from './protocol';

export { decodeArkb, ArkbDecodeError } from './arkb';
export { NativeSceneFacade } from './convert';
export type { CallGraphSnapshot, ClassSnapshot, FileSnapshot, MethodSnapshot, PtaSnapshot, SceneSnapshot, StreamingBuildOptions } from './convert';
export { ArkNativeError } from './errors';
export { HandleStore } from './handles';
export type { Handle, HandleOwner } from './handles';
export { loadNativeAddon, resetNativeAddonCache, NativeLoadError } from './loader';
import { nativeMode } from './protocol';
export { nativeMode } from './protocol';
export * from './protocol';

export function createNativeScene(): NativeSceneFacade {
    const addon = loadNativeAddon();
    return new NativeSceneFacade(new addon.NativeScene());
}

export function createNativeSceneIfEnabled(): NativeSceneFacade | undefined {
    if (!nativeCoreEnabled()) {
        return undefined;
    }
    try {
        return createNativeScene();
    } catch (error) {
        if (nativeMode() === 'auto') {
            return undefined;
        }
        throw error;
    }
}

export function nativeAddonAvailable(): boolean {
    try {
        loadNativeAddon();
        return true;
    } catch (error) {
        if (error instanceof ArkNativeError) {
            return false;
        }
        return false;
    }
}

export type { NativeScene };
export type {
    IrReleaseStatsDto,
    MemoryUsageDto,
    ModuleBuildReportDto,
    NativeAddon,
    NativeClass,
    NativeField,
    NativeFile,
    NativeMethod,
    NativeNamespace,
    NativeStmt,
    NativeValue,
    SceneBuildReportDto,
} from './binding';
