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

import { NativeErrorCode } from './protocol';

export class ArkNativeError extends Error {
    public readonly code: string;

    constructor(code: string, message: string) {
        super(message);
        this.name = 'ArkNativeError';
        this.code = code;
    }
}

const CODE_PREFIX = 'ARK_E_';

export function toArkNativeError(error: unknown): ArkNativeError {
    if (error instanceof ArkNativeError) {
        return error;
    }
    const raw = error instanceof Error ? error.message : String(error);
    const separator = raw.indexOf(': ');
    if (raw.startsWith(CODE_PREFIX) && separator > 0) {
        return new ArkNativeError(raw.slice(0, separator), raw.slice(separator + 2));
    }
    return new ArkNativeError(NativeErrorCode.INTERNAL, raw);
}

export function callNative<T>(action: () => T): T {
    try {
        return action();
    } catch (error) {
        throw toArkNativeError(error);
    }
}
