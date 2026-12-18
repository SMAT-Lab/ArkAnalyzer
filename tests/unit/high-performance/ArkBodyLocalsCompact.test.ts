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

describe('ArkBody locals compact storage', () => {
    it('builds from a set and keeps map-compatible mutations', () => {
        const first = new Local('first', UnknownType.getInstance());
        const second = new Local('second', UnknownType.getInstance());
        const body = new ArkBody(new Set([first, second]), new Cfg());

        expect(body.getLocalsStorage()).toBeInstanceOf(CompactMap);
        expect(body.getLocals().size).toBe(2);
        expect(body.getLocals().get('first')).toBe(first);
        expect(body.getLocals().get('second')).toBe(second);

        const third = new Local('third', UnknownType.getInstance());
        body.addLocal('third', third);
        expect(body.getLocals().get('third')).toBe(third);

        body.setLocals(new Set([second]));
        expect(body.getLocals().size).toBe(1);
        expect(body.getLocals().get('second')).toBe(second);
        expect(body.getLocalsStorage()).toBeInstanceOf(CompactMap);
    });

    it('keeps the last value for duplicate names built from a set', () => {
        const first = new Local('same', UnknownType.getInstance());
        const second = new Local('same', UnknownType.getInstance());
        const body = new ArkBody(new Set([first, second]), new Cfg());

        expect(body.getLocals().size).toBe(1);
        expect(body.getLocals().get('same')).toBe(second);
    });
});
