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
import { ArkBody, Cfg } from '../../../src';
import { CompactMap } from '../../../src/utils/HighPerfUtils/CompactMap';

describe('ArkBody aliasTypeMap compact storage', () => {
    it('creates the map lazily and keeps insertion order', () => {
        const body = new ArkBody(new Set(), new Cfg());
        expect(body.getAliasTypeMapStorage()).toBeUndefined();

        body.setAliasType('T', 1, undefined as never);
        const storage = body.getAliasTypeMapStorage();
        expect(storage).toBeInstanceOf(CompactMap);
        expect(storage?.size).toBe(1);
        expect(body.getAliasTypeMapIDs()?.get('T')?.[0]).toBe(1);

        body.setAliasType('T', 2, undefined as never);
        body.setAliasType('U', 3, undefined as never);
        expect(body.getAliasTypeMapIDs()?.size).toBe(2);
        expect([...(body.getAliasTypeMapIDs()?.keys() ?? [])]).toEqual(['T', 'U']);
        expect(body.getAliasTypeMapIDs()?.get('T')?.[0]).toBe(2);

        body.clearAllReferences();
        expect(body.getAliasTypeMapStorage()).toBeUndefined();
    });
});
