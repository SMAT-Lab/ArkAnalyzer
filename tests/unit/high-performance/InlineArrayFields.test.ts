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
import { ArkField, ArkReturnVoidStmt, ArkStaticInvokeExpr, Local, MethodSignature } from '../../../src';
import { EMPTY_STMTS } from '../../../src/core/base/Value';

function rawField(target: object, key: string): unknown {
    return (target as unknown as Record<string, unknown>)[key];
}

describe('inline single-element arrays', () => {
    it('invoke args store a single argument inline and expose count/index APIs', () => {
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        expect(expr.getArgsLength()).toBe(0);
        expect(expr.getArgs().length).toBe(0);

        const a = new Local('a');
        expr.setArgs([a]);
        expect(rawField(expr, 'args')).toBe(a);
        expect(expr.getArgsLength()).toBe(1);
        expect(expr.getArg(0)).toBe(a);
        expect(expr.getArg(1)).toBeUndefined();

        expr.setArgs([a, new Local('b')]);
        expect(Array.isArray(rawField(expr, 'args'))).toBe(true);
        expect(expr.getArgsLength()).toBe(2);
        expect(expr.getArg(2)).toBeUndefined();
    });

    it('setArg replaces in place and validates bounds', () => {
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        const a = new Local('a');
        const b = new Local('b');
        const c = new Local('c');

        expr.setArgs([a]);
        expect(expr.setArg(1, b)).toBe(false);
        expect(expr.setArg(0, b)).toBe(true);
        expect(expr.getArg(0)).toBe(b);
        expect(rawField(expr, 'args')).toBe(b);

        expr.setArgs([a, b]);
        expect(expr.setArg(2, c)).toBe(false);
        expect(expr.setArg(1, c)).toBe(true);
        expect(expr.getArg(1)).toBe(c);
    });

    it('single-argument getArgs materializes a detached array', () => {
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        const a = new Local('a');
        const b = new Local('b');
        expr.setArgs([a]);

        const snapshot = expr.getArgs();
        snapshot[0] = b;
        expect(expr.getArg(0)).toBe(a);
    });

    it('addInitializerStmts appends across empty/single/multi forms', () => {
        const field = new ArkField();
        expect(field.getInitializer()).toBe(EMPTY_STMTS);

        field.addInitializerStmts([]);
        expect(field.getInitializer()).toBe(EMPTY_STMTS);

        const s1 = new ArkReturnVoidStmt();
        const s2 = new ArkReturnVoidStmt();
        const s3 = new ArkReturnVoidStmt();
        const s4 = new ArkReturnVoidStmt();

        field.addInitializerStmts([s1]);
        expect(field.getInitializer()).toEqual([s1]);
        field.addInitializerStmts([s2]);
        expect(field.getInitializer()).toEqual([s1, s2]);
        field.addInitializerStmts([s3, s4]);
        expect(field.getInitializer()).toEqual([s1, s2, s3, s4]);

        field.setInitializer([]);
        expect(field.getInitializer()).toBe(EMPTY_STMTS);
    });
});
