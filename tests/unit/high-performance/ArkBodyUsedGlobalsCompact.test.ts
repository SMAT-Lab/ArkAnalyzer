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
import { ArkBody, Cfg, Local, UnknownType } from '../../../src';
import { CompactMap } from '../../../src/utils/HighPerfUtils/CompactMap';

describe('ArkBody usedGlobals compact storage', () => {
    it('creates the map on demand and adopts producer maps', () => {
        const body = new ArkBody(new Set(), new Cfg());
        expect(body.getUsedGlobals()).toBeUndefined();

        const ensured = body.ensureUsedGlobals();
        expect(body.getUsedGlobalsStorage()).toBe(ensured);
        const first = new Local('first', UnknownType.getInstance());
        ensured.set('first', first);
        expect(body.getUsedGlobals()?.get('first')).toBe(first);

        const source = new Map<string, Local>();
        const second = new Local('second', UnknownType.getInstance());
        source.set('second', second);
        body.setUsedGlobals(source);
        expect(body.getUsedGlobals()).not.toBe(source);
        expect(body.getUsedGlobals()?.get('second')).toBe(second);

        source.set('third', new Local('third', UnknownType.getInstance()));
        expect(body.getUsedGlobals()?.has('third')).toBe(false);

        const internal = body as unknown as { usedGlobals?: unknown };
        expect(internal.usedGlobals).toBeInstanceOf(CompactMap);
    });

    it('adopts a CompactMap without copying', () => {
        const body = new ArkBody(new Set(), new Cfg());
        const compact = new CompactMap<string, Local>();
        const global = new Local('compact', UnknownType.getInstance());
        compact.set('compact', global);

        body.adoptUsedGlobals(compact);
        expect(body.getUsedGlobalsStorage()).toBe(compact);
        expect(body.getUsedGlobals()?.get('compact')).toBe(global);
    });

    it('keeps setUsedGlobals as an adopting compatibility entry', () => {
        const body = new ArkBody(new Set(), new Cfg());
        const source = new Map<string, Local>();
        const global = new Local('global', UnknownType.getInstance());
        source.set('global', global);

        body.setUsedGlobals(source);
        expect(body.getUsedGlobals()).not.toBe(source);
        expect(body.getUsedGlobals()?.get('global')).toBe(global);
    });
});
