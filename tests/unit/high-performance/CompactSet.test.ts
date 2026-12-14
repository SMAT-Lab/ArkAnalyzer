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
import { CompactSet } from '../../../src/utils/HighPerfUtils/CompactSet';

describe('CompactSet', () => {
    it('preserves insertion order and Set semantics across growth and deletion', () => {
        const set = new CompactSet<string>();
        expect(set.size).toBe(0);
        expect(set.has('a')).toBe(false);

        set.add('a');
        expect(set.size).toBe(1);
        expect(set.has('a')).toBe(true);

        set.add('b');
        set.add('c');
        set.add('b');
        expect(set.size).toBe(3);
        expect([...set]).toEqual(['a', 'b', 'c']);
        expect([...set.keys()]).toEqual(['a', 'b', 'c']);
        expect([...set.entries()]).toEqual([
            ['a', 'a'],
            ['b', 'b'],
            ['c', 'c'],
        ]);

        const visited: string[] = [];
        set.forEach(value => visited.push(value));
        expect(visited).toEqual(['a', 'b', 'c']);

        expect(set.delete('b')).toBe(true);
        expect([...set]).toEqual(['a', 'c']);
        expect(set.delete('a')).toBe(true);
        expect(set.size).toBe(1);
        expect(set.delete('c')).toBe(true);
        expect(set.size).toBe(0);
    });

    it('supports SameValueZero values and factory construction', () => {
        const object = { id: 1 };
        const set = new CompactSet<unknown>();
        set.add(NaN);
        set.add(NaN);
        set.add(undefined);
        set.add(object);
        set.add({ id: 1 });

        expect(set.size).toBe(4);
        expect(set.has(NaN)).toBe(true);
        expect(set.has(undefined)).toBe(true);
        expect(set.has(object)).toBe(true);
        expect(set.has({ id: 1 })).toBe(false);

        const copied = CompactSet.fromSet(new Set([3, 1, 2]));
        expect([...copied]).toEqual([3, 1, 2]);
        expect(copied.size).toBe(3);
    });

    it('clears and reports the Set string tag', () => {
        const set = new CompactSet<number>();
        set.add(1);
        set.add(2);
        set.clear();
        expect(set.size).toBe(0);
        expect([...set]).toEqual([]);

        set.add(3);
        expect(Object.prototype.toString.call(set)).toBe('[object Set]');
    });

    it('skips the next entry when the current one is deleted during forEach', () => {
        const set = new CompactSet<string>();
        ['a', 'b', 'c', 'd'].forEach(value => set.add(value));

        const visited: string[] = [];
        set.forEach(value => {
            visited.push(value);
            if (value === 'b') {
                set.delete('b');
            }
        });

        expect(visited).toEqual(['a', 'b', 'd']);
        expect([...set]).toEqual(['a', 'c', 'd']);
    });
});
