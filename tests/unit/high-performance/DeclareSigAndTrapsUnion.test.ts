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
import { ArkBody, ArkMethod, Cfg, MethodSignature } from '../../../src';
import { Trap } from '../../../src/core/base/Trap';

function rawField(target: object, key: string): unknown {
    return (target as unknown as Record<string, unknown>)[key];
}

describe('declareSigIDs / traps union storage', () => {
    it('stores a single declare signature inline and promotes to array', () => {
        const method = new ArkMethod();
        method.setDeclareSignatures(MethodSignature.DEFAULT);
        expect(typeof rawField(method, 'declareSigIDs')).toBe('number');
        expect(method.getDeclareSigIDs()?.length).toBe(1);
        expect(method.getDeclareSigIDs()?.[0]).toBe(method.getId());

        method.setDeclareSignatures([MethodSignature.DEFAULT, MethodSignature.DEFAULT]);
        expect(Array.isArray(rawField(method, 'declareSigIDs'))).toBe(true);
        expect(method.getDeclareSigIDs()?.length).toBe(2);
    });

    it('setDeclareSignatureWithIndex supports inline and array forms', () => {
        const method = new ArkMethod();
        method.setDeclareSignatures(MethodSignature.DEFAULT);
        const id = method.getId();

        method.setDeclareSignatureWithIndex(MethodSignature.DEFAULT, 1);
        expect(method.getDeclareSigIDs()).toEqual([id]);

        method.setDeclareSignatureWithIndex(MethodSignature.DEFAULT, 0);
        expect(typeof rawField(method, 'declareSigIDs')).toBe('number');

        method.setDeclareSignatures([MethodSignature.DEFAULT, MethodSignature.DEFAULT]);
        method.setDeclareSignatureWithIndex(MethodSignature.DEFAULT, 1);
        expect(method.getDeclareSigIDs()?.length).toBe(2);
    });

    it('compactOccupiedMemory downgrades a single-element declareSigIDs array', () => {
        const method = new ArkMethod();
        method.setDeclareSignatures(MethodSignature.DEFAULT);
        const id = method.getId();

        (method as unknown as Record<string, unknown>)['declareSigIDs'] = [id];
        method.compactOccupiedMemory();
        expect(rawField(method, 'declareSigIDs')).toBe(id);
    });

    it('ArkBody stores a single trap inline and returns an array view', () => {
        const trap = new Trap([], []);
        const body = new ArkBody(new Set(), new Cfg(), undefined, [trap]);
        expect(rawField(body, 'traps')).toBe(trap);
        expect(body.getTraps()).toEqual([trap]);

        const trap2 = new Trap([], []);
        const body2 = new ArkBody(new Set(), new Cfg(), undefined, [trap, trap2]);
        expect(Array.isArray(rawField(body2, 'traps'))).toBe(true);
        expect(body2.getTraps()).toEqual([trap, trap2]);
    });

    it('ArkBody compact downgrades a single-element trap array', () => {
        const trap = new Trap([], []);
        const body = new ArkBody(new Set(), new Cfg());
        expect(body.getTraps()).toBeUndefined();

        (body as unknown as Record<string, unknown>)['traps'] = [trap];
        body.compactOccupiedMemory();
        expect(rawField(body, 'traps')).toBe(trap);
    });
});
