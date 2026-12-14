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

import { existsSync } from 'fs';
import * as path from 'path';
import { NativeAddon } from './binding';
import { NATIVE_API_VERSION, NATIVE_PATH_ENV, NativeErrorCode } from './protocol';

export class NativeLoadError extends Error {
    public readonly code: string;

    constructor(code: string, message: string) {
        super(message);
        this.name = 'NativeLoadError';
        this.code = code;
    }
}

let cached: NativeAddon | undefined;

function addonFileNames(): string[] {
    const platform = process.platform;
    const arch = process.arch;
    return [
        `arkanalyzer-${platform}-${arch}.node`,
        `arkanalyzer.${platform}-${arch}.node`,
        'libarkanalyzer_napi.node',
        'arkanalyzer.node',
    ];
}

function candidateDirectories(): string[] {
    const repoRoot = path.resolve(__dirname, '..', '..');
    const platform = process.platform;
    const arch = process.arch;
    return [
        path.join(repoRoot, 'packages', 'arkanalyzer-native', 'bin'),
        path.join(repoRoot, 'node_modules', 'arkanalyzer-native', 'bin'),
        path.join(repoRoot, 'packages', 'arkanalyzer-native'),
        path.join(repoRoot, 'native'),
        path.join(repoRoot, 'rust', 'target', 'release'),
        path.join(repoRoot, 'rust', 'target', 'debug'),
    ].map(directory => directory.replace('${platform}', platform).replace('${arch}', arch));
}

function resolveAddonPath(): string {
    const configured = process.env[NATIVE_PATH_ENV];
    if (configured) {
        if (!existsSync(configured)) {
            throw new NativeLoadError(NativeErrorCode.IO, `${NATIVE_PATH_ENV} points to a missing file: ${configured}`);
        }
        return configured;
    }
    if (process.env[NATIVE_PATH_ENV] === undefined) {
        try {
            return require.resolve('arkanalyzer-native');
        } catch {
        }
    }
    const names = addonFileNames();
    for (const directory of candidateDirectories()) {
        for (const name of names) {
            const candidate = path.join(directory, name);
            if (existsSync(candidate)) {
                return candidate;
            }
        }
    }
    throw new NativeLoadError(
        NativeErrorCode.IO,
        `native addon not found; build it with "cargo build -p arkanalyzer-napi" or set ${NATIVE_PATH_ENV}`,
    );
}

export function loadNativeAddon(): NativeAddon {
    if (cached !== undefined) {
        return cached;
    }
    const addonPath = resolveAddonPath();
    let addon: NativeAddon;
    try {
        addon = require(addonPath) as NativeAddon;
    } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        throw new NativeLoadError(NativeErrorCode.INTERNAL, `failed to load native addon at ${addonPath}: ${message}`);
    }
    const version = addon.nativeApiVersion();
    if (version !== NATIVE_API_VERSION) {
        throw new NativeLoadError(
            NativeErrorCode.VERSION_MISMATCH,
            `native addon ABI ${version} does not match facade ABI ${NATIVE_API_VERSION}`,
        );
    }
    addon.assertNativeApiVersion(NATIVE_API_VERSION);
    cached = addon;
    return cached;
}

export function resetNativeAddonCache(): void {
    cached = undefined;
}
