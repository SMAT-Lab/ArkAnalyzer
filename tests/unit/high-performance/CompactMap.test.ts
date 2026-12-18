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
import { CompactMap } from '../../../src/utils/HighPerfUtils/CompactMap';

describe('CompactMap', () => {
    it('behaves like an insertion-ordered map across single and multi entry shapes', () => {
        const map = new CompactMap<string, number>();
        expect(map.size).toBe(0);
        expect(map.get('a')).toBeUndefined();

        map.set('a', 1);
        expect(map.size).toBe(1);
        expect(map.get('a')).toBe(1);
        expect(map.has('a')).toBe(true);
        expect(map.has('b')).toBe(false);

        map.set('b', 2);
        map.set('c', 3);
        map.set('b', 20);
        expect(map.size).toBe(3);
        expect([...map.keys()]).toEqual(['a', 'b', 'c']);
        expect([...map.values()]).toEqual([1, 20, 3]);
        expect([...map.entries()]).toEqual([
            ['a', 1],
            ['b', 20],
            ['c', 3],
        ]);
        expect([...map]).toEqual([...map.entries()]);

        const visited: Array<[string, number]> = [];
        map.forEach((value, key) => visited.push([key, value]));
        expect(visited).toEqual([
            ['a', 1],
            ['b', 20],
            ['c', 3],
        ]);
    });

    it('deletes entries in order and demotes back to the single-entry shape', () => {
        const map = new CompactMap<string, number>();
        map.set('a', 1);
        map.set('b', 2);
        map.set('c', 3);
        map.set('d', 4);

        expect(map.delete('x')).toBe(false);
        expect(map.delete('b')).toBe(true);
        expect([...map.keys()]).toEqual(['a', 'c', 'd']);
        expect(map.delete('a')).toBe(true);
        expect([...map.keys()]).toEqual(['c', 'd']);
        expect(map.delete('c')).toBe(true);
        expect(map.size).toBe(1);
        expect(map.get('d')).toBe(4);
        expect(map.delete('d')).toBe(true);
        expect(map.size).toBe(0);
        expect(map.has('d')).toBe(false);
    });

    it('clears all shapes and reports the Map string tag', () => {
        const map = new CompactMap<string, string>();
        map.set('a', 'x');
        map.set('b', 'y');
        map.clear();
        expect(map.size).toBe(0);
        expect([...map.values()]).toEqual([]);

        map.set('c', 'z');
        expect(map.get('c')).toBe('z');
        expect(Object.prototype.toString.call(map)).toBe('[object Map]');
    });

    it('keeps entries usable after factory construction and later growth', () => {
        const map = CompactMap.fromSet(new Set(['a', 'b', 'c']), item => item);
        expect([...map.keys()]).toEqual(['a', 'b', 'c']);
        map.set('d', 'd');
        expect(map.size).toBe(4);
        map.delete('b');
        expect([...map.keys()]).toEqual(['a', 'c', 'd']);
    });

    it('deduplicates factory keys with last-wins semantics', () => {
        const first = { name: 'dup', value: 1 };
        const second = { name: 'other', value: 2 };
        const third = { name: 'dup', value: 3 };
        const map = CompactMap.fromSet(new Set([first, second, third]), item => item.name);

        expect(map.size).toBe(2);
        expect([...map.keys()]).toEqual(['dup', 'other']);
        expect(map.get('dup')?.value).toBe(3);

        const source = new Map<string, number>();
        source.set('x', 1);
        source.set('y', 2);
        const copied = CompactMap.fromMap(source);
        expect([...copied.entries()]).toEqual([
            ['x', 1],
            ['y', 2],
        ]);
    });

    it('supports non-string keys with SameValueZero semantics', () => {
        const objectKey = { id: 1 };
        const otherObjectKey = { id: 1 };
        const map = new CompactMap<unknown, string>();
        map.set(objectKey, 'object');
        map.set(otherObjectKey, 'other-object');
        map.set(3, 'number');
        map.set(undefined, 'undefined');
        map.set(NaN, 'nan');

        expect(map.size).toBe(5);
        expect(map.get(objectKey)).toBe('object');
        expect(map.get(otherObjectKey)).toBe('other-object');
        expect(map.get(3)).toBe('number');
        expect(map.get(undefined)).toBe('undefined');
        expect(map.get(NaN)).toBe('nan');
        expect(map.has(NaN)).toBe(true);
        expect(map.has({ id: 1 })).toBe(false);

        expect(map.delete(NaN)).toBe(true);
        expect(map.has(NaN)).toBe(false);
        expect([...map.keys()]).toEqual([objectKey, otherObjectKey, 3, undefined]);
    });

    it('copies numeric-keyed maps with exact capacity', () => {
        const source = new Map<number, string>();
        for (let i = 0; i < 9; i++) {
            source.set(i, `v${i}`);
        }
        const copied = CompactMap.fromMap(source);
        expect([...copied.entries()]).toEqual([...source.entries()]);
        expect(copied.get(4)).toBe('v4');
        expect(copied.delete(4)).toBe(true);
        expect(copied.size).toBe(8);
    });

    it('skips the next entry when the current one is deleted during forEach', () => {
        const map = new CompactMap<string, number>();
        ['a', 'b', 'c', 'd'].forEach((key, index) => map.set(key, index + 1));

        const visited: string[] = [];
        map.forEach((_value, key) => {
            visited.push(key);
            if (key === 'b') {
                map.delete('b');
            }
        });

        expect(visited).toEqual(['a', 'b', 'd']);
        expect([...map.keys()]).toEqual(['a', 'c', 'd']);
    });
});
