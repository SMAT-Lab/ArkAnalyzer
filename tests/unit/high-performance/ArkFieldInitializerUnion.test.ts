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
import { ArkField } from '../../../src/core/model/ArkField';
import { ArkReturnVoidStmt } from '../../../src/core/base/Stmt';
import { EMPTY_STMTS } from '../../../src/core/base/Value';

function rawInitializer(field: ArkField): unknown {
    return (field as unknown as Record<string, unknown>)['initializer'];
}

describe('ArkField initializer single-entry union storage', () => {
    it('returns the shared empty array before any initializer is set', () => {
        const field = new ArkField();
        expect(field.getInitializer()).toBe(EMPTY_STMTS);
        expect(rawInitializer(field)).toBeUndefined();
    });

    it('stores a single-element array directly without keeping the array', () => {
        const field = new ArkField();
        const stmt = new ArkReturnVoidStmt();
        field.setInitializer([stmt]);
        expect(rawInitializer(field)).toBe(stmt);
        expect(field.getInitializer()).toEqual([stmt]);
    });

    it('accepts a single statement directly', () => {
        const field = new ArkField();
        const stmt = new ArkReturnVoidStmt();
        field.setInitializer(stmt);
        expect(rawInitializer(field)).toBe(stmt);
        expect(field.getInitializer()).toEqual([stmt]);
    });

    it('keeps multi-element arrays and preserves order', () => {
        const field = new ArkField();
        const first = new ArkReturnVoidStmt();
        const second = new ArkReturnVoidStmt();
        field.setInitializer([first, second]);
        expect(Array.isArray(rawInitializer(field))).toBe(true);
        expect(field.getInitializer()).toEqual([first, second]);
    });

    it('normalizes an empty array to the shared empty backing store', () => {
        const field = new ArkField();
        field.setInitializer([]);
        expect(rawInitializer(field)).toBeUndefined();
        expect(field.getInitializer()).toBe(EMPTY_STMTS);
    });

    it('single-entry reads return a fresh array that cannot mutate the backing store', () => {
        const field = new ArkField();
        const stmt = new ArkReturnVoidStmt();
        const intruder = new ArkReturnVoidStmt();
        field.setInitializer([stmt]);
        const firstRead = field.getInitializer();
        const secondRead = field.getInitializer();
        expect(firstRead).not.toBe(secondRead);
        firstRead.push(intruder);
        expect(field.getInitializer()).toEqual([stmt]);
        expect(rawInitializer(field)).toBe(stmt);
    });

    it('compact keeps a single statement direct and clones arrays', () => {
        const single = new ArkField();
        const only = new ArkReturnVoidStmt();
        single.setInitializer([only]);
        single.compactOccupiedMemory();
        expect(rawInitializer(single)).toBe(only);

        const arrayField = new ArkField();
        const first = new ArkReturnVoidStmt();
        const second = new ArkReturnVoidStmt();
        arrayField.setInitializer([first, second]);
        const backing = rawInitializer(arrayField);
        arrayField.compactOccupiedMemory();
        expect(rawInitializer(arrayField)).not.toBe(backing);
        expect(arrayField.getInitializer()).toEqual([first, second]);
    });
});
