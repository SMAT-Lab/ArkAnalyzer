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
import { ArkInvokeStmt, ArkStaticInvokeExpr, Local, MethodSignature } from '../../../src';
import { EMPTY_VALUES } from '../../../src/core/base/Value';

function rawArgs(expr: ArkStaticInvokeExpr): unknown {
    return (expr as unknown as Record<string, unknown>)['args'];
}

describe('invoke expression args single-entry union storage', () => {
    it('returns the shared empty args before any argument is added', () => {
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        expect(expr.getArgs()).toBe(EMPTY_VALUES);
        expect(rawArgs(expr)).toBe(EMPTY_VALUES);
    });

    it('stores a single argument directly and wraps it on read', () => {
        const arg = new Local('a');
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, [arg]);
        expect(rawArgs(expr)).toBe(arg);
        const args = expr.getArgs();
        expect(args).toEqual([arg]);
        expect(args).not.toBe(expr.getArgs());
        expect(expr.getArg(0)).toBe(arg);
        expect(expr.getArg(1)).toBeUndefined();
    });

    it('upgrades to an array for multiple arguments', () => {
        const first = new Local('a');
        const second = new Local('b');
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, [first, second]);
        expect(Array.isArray(rawArgs(expr))).toBe(true);
        expect(expr.getArgs()).toEqual([first, second]);
    });

    it('setArgs normalizes empty/single/multiple forms', () => {
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        const first = new Local('a');
        const second = new Local('b');

        expr.setArgs([first]);
        expect(rawArgs(expr)).toBe(first);
        expect(expr.getArgs()).toEqual([first]);

        expr.setArgs([first, second]);
        expect(Array.isArray(rawArgs(expr))).toBe(true);
        expect(expr.getArgs()).toEqual([first, second]);

        expr.setArgs([]);
        expect(expr.getArgs()).toBe(EMPTY_VALUES);
    });

    it('single-argument reads cannot mutate the backing store', () => {
        const arg = new Local('a');
        const intruder = new Local('b');
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, [arg]);
        const read = expr.getArgs();
        read.push(intruder);
        expect(expr.getArgs()).toEqual([arg]);
        expect(rawArgs(expr)).toBe(arg);
    });

    it('replaceUse updates a single stored argument', () => {
        const oldArg = new Local('a');
        const newArg = new Local('b');
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, [oldArg]);
        const stmt = new ArkInvokeStmt(expr);

        stmt.replaceUse(oldArg, newArg);
        expect(rawArgs(expr)).toBe(newArg);
        expect(expr.getArgs()).toEqual([newArg]);
    });

    it('getUses includes the direct single argument', () => {
        const arg = new Local('a');
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, [arg]);
        expect(expr.getUses()).toEqual([arg]);
    });
});
