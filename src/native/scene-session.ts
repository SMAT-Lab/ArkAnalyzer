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

import fs from 'fs';
import { SceneConfig, SceneOptions } from '../Config';
import { SdkUtils } from '../core/common/SdkUtils';
import { SignatureCanonicalizerRegistry } from '../core/common/SignatureCanonicalizerRegistry';
import type { Scene } from '../Scene';
import { NativeScene } from './binding';
import { nativeMode, nativeStrictEnabled } from './protocol';
import { buildSceneFromNative, refreshHydratedBodies, refreshMirrorSignatures } from './scene-proxy';

interface NativeSceneSession {
    nativeScene?: NativeScene;
    fallbackReason?: string;
}

interface SceneBuildFields {
    sceneConfig?: SceneConfig;
    options: SceneOptions;
    projectName: string;
    realProjectDir: string;
    includeDirs: string[];
    ccjsonPath: string;
    cppAstPath: string;
    builtFileOrder: number[];
}

const sessions = new WeakMap<Scene, NativeSceneSession>();

function sessionOf(scene: Scene): NativeSceneSession {
    let session = sessions.get(scene);
    if (session === undefined) {
        session = {};
        sessions.set(scene, session);
    }
    return session;
}

function sceneFields(scene: Scene): SceneBuildFields {
    return scene as unknown as SceneBuildFields;
}

export function applyNativeSceneConfig(scene: Scene, sceneConfig: SceneConfig): void {
    const fields = sceneFields(scene);
    fields.sceneConfig = sceneConfig;
    fields.options = sceneConfig.getOptions();
    fields.projectName = sceneConfig.getTargetProjectName();
    fields.realProjectDir = fs.realpathSync(sceneConfig.getTargetProjectDirectory());
    fields.includeDirs = sceneConfig.getIncludeDirs();
    fields.ccjsonPath = sceneConfig.getCcjsonPath();
    fields.cppAstPath = sceneConfig.getCppAstPath();
}

export function resetNativeBuildArtifacts(scene: Scene): void {
    sceneFields(scene).builtFileOrder = [];
    scene.getUnhandledFileSet().clear();
}

export function replaceBuiltFileOrder(scene: Scene, order: number[]): void {
    sceneFields(scene).builtFileOrder = order.slice();
}

export function getNativeFallbackReason(scene: Scene): string | undefined {
    return sessions.get(scene)?.fallbackReason;
}

export function disposeNativeScene(scene: Scene): void {
    sessions.delete(scene);
}

export function tryInferNativeSceneTypes(scene: Scene, times: number): boolean {
    const nativeScene = sessions.get(scene)?.nativeScene;
    if (nativeScene === undefined) {
        return false;
    }
    nativeScene.inferTypes(times);
    refreshMirrorSignatures(scene, nativeScene);
    refreshHydratedBodies(scene, nativeScene);
    return true;
}

export function tryBuildNativeScene(scene: Scene, sceneConfig: SceneConfig): boolean {
    const session = sessionOf(scene);
    session.nativeScene = undefined;
    session.fallbackReason = undefined;
    const mode = nativeMode();
    if (mode === 'off') {
        return false;
    }
    try {
        applyNativeSceneConfig(scene, sceneConfig);
        const sdks = sceneConfig.getSdksObj().map(sdk => ({ name: sdk.name, path: sdk.path, moduleName: sdk.moduleName }));
        const sdkGlobalFolders = [...(sceneConfig.getOptions().sdkGlobalFolders ?? []), SdkUtils.getBuiltInSdk().path];
        session.nativeScene = buildSceneFromNative(scene, scene.getProjectName(), scene.getRealProjectDir(), undefined, sdks, {
            sdkGlobalFolders,
        });
        return true;
    } catch (error) {
        if (mode === 'on' && nativeStrictEnabled()) {
            throw error;
        }
        session.nativeScene = undefined;
        session.fallbackReason = error instanceof Error ? error.message : String(error);
        resetNativeBuildArtifacts(scene);
        SignatureCanonicalizerRegistry.dispose();
        if (mode === 'on') {
            process.emitWarning(`[arkanalyzer] native scene unavailable, falling back to the TypeScript core: ${session.fallbackReason}`);
        }
        return false;
    }
}
