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
import { ArkReturnVoidStmt, GlobalRef, Local } from '../../../src';
import { EMPTY_STMTS } from '../../../src/core/base/Value';

function rawUsedStmts(value: Local | GlobalRef): unknown {
    return (value as unknown as Record<string, unknown>)['_usedStmts'];
}

describe('usedStmts single-entry union storage', () => {
    it('Local returns the shared empty array before any add', () => {
        const local = new Local('a');
        expect(local.getUsedStmts()).toBe(EMPTY_STMTS);
        expect(local.usedStmts).toBe(EMPTY_STMTS);
        expect(rawUsedStmts(local)).toBeUndefined();
    });

    it('Local stores the first statement directly without allocating an array', () => {
        const local = new Local('a');
        const stmt = new ArkReturnVoidStmt();
        local.addUsedStmt(stmt);
        expect(rawUsedStmts(local)).toBe(stmt);
        expect(local.getUsedStmts()).toEqual([stmt]);
    });

    it('Local upgrades to an array on the second statement and preserves order and duplicates', () => {
        const local = new Local('a');
        const first = new ArkReturnVoidStmt();
        const second = new ArkReturnVoidStmt();
        local.addUsedStmt(first);
        local.addUsedStmt(second);
        local.addUsedStmt(first);
        expect(Array.isArray(rawUsedStmts(local))).toBe(true);
        expect(local.getUsedStmts()).toEqual([first, second, first]);
    });

    it('Local single-entry reads return a fresh array that cannot mutate the backing store', () => {
        const local = new Local('a');
        const stmt = new ArkReturnVoidStmt();
        const intruder = new ArkReturnVoidStmt();
        local.addUsedStmt(stmt);
        const firstRead = local.getUsedStmts();
        const secondRead = local.getUsedStmts();
        expect(firstRead).not.toBe(secondRead);
        firstRead.push(intruder);
        expect(local.getUsedStmts()).toEqual([stmt]);
        expect(rawUsedStmts(local)).toBe(stmt);
    });

    it('deprecated Local usedStmts getter mirrors getUsedStmts', () => {
        const local = new Local('a');
        const stmt = new ArkReturnVoidStmt();
        local.addUsedStmt(stmt);
        expect(local.usedStmts).toEqual([stmt]);
    });

    it('Local compact keeps a single statement direct and clones arrays', () => {
        const single = new Local('single');
        const only = new ArkReturnVoidStmt();
        single.addUsedStmt(only);
        single.compactOccupiedMemory();
        expect(rawUsedStmts(single)).toBe(only);

        const arrayLocal = new Local('array');
        const first = new ArkReturnVoidStmt();
        const second = new ArkReturnVoidStmt();
        arrayLocal.addUsedStmt(first);
        arrayLocal.addUsedStmt(second);
        const backing = rawUsedStmts(arrayLocal);
        arrayLocal.compactOccupiedMemory();
        expect(rawUsedStmts(arrayLocal)).not.toBe(backing);
        expect(arrayLocal.getUsedStmts()).toEqual([first, second]);
    });
});

describe('GlobalRef usedStmts single-entry union storage', () => {
    it('returns the shared empty array before any add', () => {
        const global = new GlobalRef('g');
        expect(global.getUsedStmts()).toBe(EMPTY_STMTS);
        expect(global.usedStmts).toBe(EMPTY_STMTS);
        expect(rawUsedStmts(global)).toBeUndefined();
    });

    it('stores the first statement directly without allocating an array', () => {
        const global = new GlobalRef('g');
        const stmt = new ArkReturnVoidStmt();
        global.addUsedStmts(stmt);
        expect(rawUsedStmts(global)).toBe(stmt);
        expect(global.getUsedStmts()).toEqual([stmt]);
    });

    it('upgrades to an array for batch adds and preserves order', () => {
        const global = new GlobalRef('g');
        const first = new ArkReturnVoidStmt();
        const second = new ArkReturnVoidStmt();
        const third = new ArkReturnVoidStmt();
        global.addUsedStmts(first);
        global.addUsedStmts([second, third]);
        expect(Array.isArray(rawUsedStmts(global))).toBe(true);
        expect(global.getUsedStmts()).toEqual([first, second, third]);
    });

    it('single-entry reads return a fresh array that cannot mutate the backing store', () => {
        const global = new GlobalRef('g');
        const stmt = new ArkReturnVoidStmt();
        const intruder = new ArkReturnVoidStmt();
        global.addUsedStmts(stmt);
        const read = global.getUsedStmts();
        read.push(intruder);
        expect(global.getUsedStmts()).toEqual([stmt]);
        expect(rawUsedStmts(global)).toBe(stmt);
    });

    it('compact keeps a single statement direct and clones arrays', () => {
        const single = new GlobalRef('single');
        const only = new ArkReturnVoidStmt();
        single.addUsedStmts(only);
        single.compactOccupiedMemory();
        expect(rawUsedStmts(single)).toBe(only);

        const arrayGlobal = new GlobalRef('array');
        const first = new ArkReturnVoidStmt();
        const second = new ArkReturnVoidStmt();
        arrayGlobal.addUsedStmts([first, second]);
        const backing = rawUsedStmts(arrayGlobal);
        arrayGlobal.compactOccupiedMemory();
        expect(rawUsedStmts(arrayGlobal)).not.toBe(backing);
        expect(arrayGlobal.getUsedStmts()).toEqual([first, second]);
    });
});
