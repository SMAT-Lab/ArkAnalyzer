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

export const NATIVE_API_VERSION = 1;

export const NATIVE_PATH_ENV = 'ARKANALYZER_NATIVE_PATH';

export const NATIVE_ENABLE_ENV = 'ARKANALYZER_NATIVE';

export const LEGACY_TS_ENV = 'ARKANALYZER_LEGACY_TS';

export const NATIVE_STRICT_ENV = 'ARKANALYZER_NATIVE_STRICT';

export const NATIVE_MODE_ENV = 'ARKANALYZER_NATIVE_MODE';

export enum NativeErrorCode {
    NOT_FOUND = 'ARK_E_NOT_FOUND',
    INVALID_ARGUMENT = 'ARK_E_INVALID_ARGUMENT',
    LOCK_POISONED = 'ARK_E_LOCK_POISONED',
    PARSE = 'ARK_E_PARSE',
    CONFIG = 'ARK_E_CONFIG',
    IO = 'ARK_E_IO',
    UNSUPPORTED = 'ARK_E_UNSUPPORTED',
    INVALID_HANDLE = 'ARK_E_INVALID_HANDLE',
    INTERNAL = 'ARK_E_INTERNAL',
    VERSION_MISMATCH = 'ARK_E_VERSION_MISMATCH',
}

export enum HandleKind {
    FILE = 1,
    CLASS = 2,
    METHOD = 3,
    FIELD = 4,
    NAMESPACE = 5,
    STMT = 6,
    VALUE = 7,
    TYPE = 8,
    BLOCK = 9,
}

export function legacyTsForced(): boolean {
    return process.env[LEGACY_TS_ENV] === '1';
}

export type NativeMode = 'off' | 'auto' | 'on';

export function nativeMode(): NativeMode {
    if (legacyTsForced()) {
        return 'off';
    }
    const configured = process.env[NATIVE_MODE_ENV];
    if (configured === 'off' || configured === 'auto' || configured === 'on') {
        return configured;
    }
    if (process.env[NATIVE_ENABLE_ENV] === '1') {
        return 'on';
    }
    return 'on';
}

export function nativeCoreEnabled(): boolean {
    return nativeMode() !== 'off';
}

export function nativeStrictEnabled(): boolean {
    return process.env[NATIVE_STRICT_ENV] === '1';
}
