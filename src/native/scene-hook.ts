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

import { SceneConfig } from '../Config';
import { Scene } from '../Scene';
import { disposeNativeScene, tryBuildNativeScene, tryInferNativeSceneTypes } from './scene-session';

let installed = false;

export function installNativeSceneHook(): void {
    if (installed) {
        return;
    }
    installed = true;

    const originalBuild = Scene.prototype.buildSceneFromProjectDir;
    const originalInfer = Scene.prototype.inferTypes;
    const originalDispose = Scene.prototype.dispose;

    Scene.prototype.buildSceneFromProjectDir = function (sceneConfig: SceneConfig): void {
        if (tryBuildNativeScene(this, sceneConfig)) {
            return;
        }
        originalBuild.call(this, sceneConfig);
    };

    Scene.prototype.inferTypes = function (times: number = 1): void {
        if (times >= 1) {
            const rounds = times > 5 ? 5 : times;
            if (tryInferNativeSceneTypes(this, rounds)) {
                return;
            }
        }
        originalInfer.call(this, times);
    };

    Scene.prototype.dispose = function (): void {
        disposeNativeScene(this);
        originalDispose.call(this);
    };
}

installNativeSceneHook();
