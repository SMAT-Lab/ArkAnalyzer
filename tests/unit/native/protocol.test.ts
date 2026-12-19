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

import { describe, expect, it } from 'vitest';
import { ArkNativeError, callNative, toArkNativeError } from '../../../src/native/errors';
import { Handle, HandleStore, HandleOwner } from '../../../src/native/handles';
import {
    HandleKind,
    LEGACY_TS_ENV,
    NATIVE_API_VERSION,
    NATIVE_ENABLE_ENV,
    NATIVE_MODE_ENV,
    NATIVE_PATH_ENV,
    NativeErrorCode,
    legacyTsForced,
    nativeCoreEnabled,
    nativeMode,
} from '../../../src/native/protocol';
import { nativeCoreEnabled as sceneProxyNativeCoreEnabled } from '../../../src/native/scene-proxy';

describe('native protocol', () => {
    it('exposes the ABI version and environment keys', () => {
        expect(NATIVE_API_VERSION).toBe(1);
        expect(NATIVE_PATH_ENV).toBe('ARKANALYZER_NATIVE_PATH');
        expect(NATIVE_ENABLE_ENV).toBe('ARKANALYZER_NATIVE');
    });

    it('reads the enable flag from the environment', () => {
        const saved = process.env[NATIVE_ENABLE_ENV];
        const savedMode = process.env[NATIVE_MODE_ENV];
        Reflect.deleteProperty(process.env, NATIVE_ENABLE_ENV);
        Reflect.deleteProperty(process.env, NATIVE_MODE_ENV);
        expect(nativeMode()).toBe('on');
        expect(nativeCoreEnabled()).toBe(true);
        process.env[NATIVE_MODE_ENV] = 'off';
        expect(nativeCoreEnabled()).toBe(false);
        Reflect.deleteProperty(process.env, NATIVE_MODE_ENV);
        process.env[NATIVE_ENABLE_ENV] = '1';
        expect(nativeCoreEnabled()).toBe(true);
        if (saved === undefined) {
            Reflect.deleteProperty(process.env, NATIVE_ENABLE_ENV);
        } else {
            process.env[NATIVE_ENABLE_ENV] = saved;
        }
        if (savedMode === undefined) {
            Reflect.deleteProperty(process.env, NATIVE_MODE_ENV);
        } else {
            process.env[NATIVE_MODE_ENV] = savedMode;
        }
    });

    it('resolves the native mode from the mode and legacy switches', () => {
        const keys = [NATIVE_MODE_ENV, NATIVE_ENABLE_ENV, LEGACY_TS_ENV];
        const saved = keys.map(key => [key, process.env[key]] as const);
        for (const key of keys) {
            Reflect.deleteProperty(process.env, key);
        }
        expect(nativeMode()).toBe('on');
        expect(nativeCoreEnabled()).toBe(true);
        process.env[NATIVE_ENABLE_ENV] = '1';
        expect(nativeMode()).toBe('on');
        process.env[NATIVE_MODE_ENV] = 'auto';
        expect(nativeMode()).toBe('auto');
        expect(nativeCoreEnabled()).toBe(true);
        process.env[NATIVE_MODE_ENV] = 'off';
        expect(nativeMode()).toBe('off');
        expect(nativeCoreEnabled()).toBe(false);
        process.env[NATIVE_MODE_ENV] = 'auto';
        process.env[LEGACY_TS_ENV] = '1';
        expect(nativeMode()).toBe('off');
        for (const [key, value] of saved) {
            if (value === undefined) {
                Reflect.deleteProperty(process.env, key);
            } else {
                process.env[key] = value;
            }
        }
    });

    it('applies the legacy switch to the scene proxy as well', () => {
        const savedNative = process.env[NATIVE_ENABLE_ENV];
        const savedLegacy = process.env[LEGACY_TS_ENV];
        process.env[NATIVE_ENABLE_ENV] = '1';
        process.env[LEGACY_TS_ENV] = '1';
        expect(sceneProxyNativeCoreEnabled()).toBe(false);
        Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        expect(sceneProxyNativeCoreEnabled()).toBe(true);
        if (savedNative === undefined) {
            Reflect.deleteProperty(process.env, NATIVE_ENABLE_ENV);
        } else {
            process.env[NATIVE_ENABLE_ENV] = savedNative;
        }
        if (savedLegacy === undefined) {
            Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        } else {
            process.env[LEGACY_TS_ENV] = savedLegacy;
        }
    });

    it('lets the legacy TS switch win over the native flag', () => {
        const savedNative = process.env[NATIVE_ENABLE_ENV];
        const savedLegacy = process.env[LEGACY_TS_ENV];
        process.env[NATIVE_ENABLE_ENV] = '1';
        Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        expect(LEGACY_TS_ENV).toBe('ARKANALYZER_LEGACY_TS');
        expect(legacyTsForced()).toBe(false);
        expect(nativeCoreEnabled()).toBe(true);
        process.env[LEGACY_TS_ENV] = '1';
        expect(legacyTsForced()).toBe(true);
        expect(nativeCoreEnabled()).toBe(false);
        if (savedNative === undefined) {
            Reflect.deleteProperty(process.env, NATIVE_ENABLE_ENV);
        } else {
            process.env[NATIVE_ENABLE_ENV] = savedNative;
        }
        if (savedLegacy === undefined) {
            Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        } else {
            process.env[LEGACY_TS_ENV] = savedLegacy;
        }
    });

    it('names the error codes with the ARK_E_ prefix', () => {
        for (const code of Object.values(NativeErrorCode)) {
            expect(code.startsWith('ARK_E_')).toBe(true);
        }
    });
});

describe('native error mapping', () => {
    it('splits the coded native message', () => {
        const mapped = toArkNativeError(new Error(`${NativeErrorCode.NOT_FOUND}: file not found: 3`));
        expect(mapped).toBeInstanceOf(ArkNativeError);
        expect(mapped.code).toBe(NativeErrorCode.NOT_FOUND);
        expect(mapped.message).toBe('file not found: 3');
    });

    it('keeps an already mapped error unchanged', () => {
        const original = new ArkNativeError(NativeErrorCode.PARSE, 'bad input');
        expect(toArkNativeError(original)).toBe(original);
    });

    it('falls back to the internal code for plain errors', () => {
        const mapped = toArkNativeError('boom');
        expect(mapped.code).toBe(NativeErrorCode.INTERNAL);
        expect(mapped.message).toBe('boom');
    });

    it('normalises thrown values through callNative', () => {
        expect(() =>
            callNative(() => {
                throw new Error(`${NativeErrorCode.CONFIG}: missing sdk`);
            }),
        ).toThrowError(ArkNativeError);
        expect(callNative(() => 42)).toBe(42);
    });
});

interface TestOwner extends HandleOwner {
    readonly label: string;
}

describe('native handle store', () => {
    it('returns the same wrapper for the same handle', () => {
        const store = new HandleStore<TestOwner>();
        const handle: Handle = { kind: HandleKind.CLASS, id: 7 };
        let created = 0;
        const factory = (owner: Handle): TestOwner => {
            created++;
            return { handle: owner, label: `class-${owner.id}` };
        };
        const first = store.wrap(handle, factory);
        const second = store.wrap({ kind: HandleKind.CLASS, id: 7 }, factory);
        expect(first).toBe(second);
        expect(created).toBe(1);
        expect(store.size).toBe(1);
        expect(store.get(handle)?.label).toBe('class-7');
    });

    it('separates wrappers by kind and by id', () => {
        const store = new HandleStore<TestOwner>();
        const factory = (owner: Handle): TestOwner => ({ handle: owner, label: `${owner.kind}:${owner.id}` });
        const file = store.wrap({ kind: HandleKind.FILE, id: 1 }, factory);
        const cls = store.wrap({ kind: HandleKind.CLASS, id: 1 }, factory);
        const other = store.wrap({ kind: HandleKind.FILE, id: 2 }, factory);
        expect(file).not.toBe(cls);
        expect(file).not.toBe(other);
        expect(store.size).toBe(3);
        expect(store.get({ kind: HandleKind.METHOD, id: 1 })).toBeUndefined();
    });

    it('clears every cached wrapper', () => {
        const store = new HandleStore<TestOwner>();
        store.wrap({ kind: HandleKind.STMT, id: 1 }, owner => ({ handle: owner, label: 'stmt' }));
        store.clear();
        expect(store.size).toBe(0);
        expect(store.get({ kind: HandleKind.STMT, id: 1 })).toBeUndefined();
    });
});
