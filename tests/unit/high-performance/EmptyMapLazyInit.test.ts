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
import { ArkBody, ArkClass, Cfg } from '../../../src';
import { CompactMap } from '../../../src/utils/HighPerfUtils/CompactMap';

function rawField(target: object, key: string): unknown {
    return (target as unknown as Record<string, unknown>)[key];
}

describe('P9 empty map lazy initialization', () => {
    it('ArkBody does not allocate an empty aliasTypeMap', () => {
        const body = new ArkBody(new Set(), new Cfg(), new Map());
        expect(rawField(body, 'aliasTypeMap')).toBeUndefined();
        expect(body.getAliasTypeMapIDs()).toBeUndefined();

        body.setAliasType('T', 1, undefined as never);
        expect(rawField(body, 'aliasTypeMap') instanceof CompactMap).toBe(true);
        expect(body.getAliasTypeMapIDs()?.size).toBe(1);
    });

    it('ArkClass does not allocate an empty heritageClasses map', () => {
        const cls = new ArkClass();
        expect(rawField(cls, 'heritageClasses')).toBeUndefined();
        expect(cls.getSuperClassName()).toBe('');
        expect(cls.getAllHeritageClasses()).toEqual([]);
        expect(cls.getImplementedInterfaceNames()).toEqual([]);

        cls.addHeritageClassName('Base');
        expect(rawField(cls, 'heritageClasses') instanceof CompactMap).toBe(true);
        expect(cls.getSuperClassName()).toBe('Base');
    });
});
