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
import { LexicalEnvType, Local, MethodSignature } from '../../../src';

function rawField(target: object, key: string): unknown {
    return (target as unknown as Record<string, unknown>)[key];
}

describe('P8 single-entry union storage', () => {
    it('LexicalEnvType stores one closure directly and upgrades on add', () => {
        const first = new Local('a');
        const second = new Local('b');
        const type = new LexicalEnvType(MethodSignature.DEFAULT, [first]);

        expect(rawField(type, 'closures')).toBe(first);
        expect(type.getClosures()).toEqual([first]);
        expect(type.getClosures()).not.toBe(type.getClosures());

        type.addClosure(second);
        expect(Array.isArray(rawField(type, 'closures'))).toBe(true);
        expect(type.getClosures()).toEqual([first, second]);
    });

});
