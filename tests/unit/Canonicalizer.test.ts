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
import { Canonicalizer } from '../../src/utils/Canonicalizer';

describe('Canonicalizer Test', () => {
    it('getId allocates consecutive ids starting at 0', () => {
        const c = new Canonicalizer<object>();
        expect(c.getId({})).toBe(0);
        expect(c.getId({})).toBe(1);
        expect(c.getId({})).toBe(2);
    });

    it('getId is idempotent for the same object', () => {
        const c = new Canonicalizer<object>();
        const obj = { tag: 'x' };
        const id = c.getId(obj);
        expect(c.getId(obj)).toBe(id);
        expect(c.size()).toBe(1);
    });

    it('get returns the registered item by id', () => {
        const c = new Canonicalizer<object>();
        const obj = { tag: 'reverse' };
        const id = c.getId(obj);
        expect(c.get(id)).toBe(obj);
    });

    it('get returns undefined for out-of-bounds ids', () => {
        const c = new Canonicalizer<object>();
        expect(c.get(0)).toBeUndefined();
        expect(c.get(-1)).toBeUndefined();
        c.getId({});
        expect(c.get(5)).toBeUndefined();
    });

    it('size reports the number of registered items', () => {
        const c = new Canonicalizer<object>();
        expect(c.size()).toBe(0);
        c.getId({});
        expect(c.size()).toBe(1);
        c.getId({});
        expect(c.size()).toBe(2);
    });

    it('getExistingId returns the same id as getId for registered items', () => {
        const c = new Canonicalizer<object>();
        const obj = { tag: 'reg' };
        const id = c.getId(obj);
        expect(c.getExistingId(obj)).toBe(id);
    });

    it('getExistingId returns -1 for unregistered items without allocating', () => {
        const c = new Canonicalizer<object>();
        c.getId({}); // id 0
        const before = c.size();
        expect(c.getExistingId({ tag: 'unregistered' })).toBe(-1);
        expect(c.size()).toBe(before);
    });

    it('getExistingId returns -1 on an uninitialized canonicalizer', () => {
        const c = new Canonicalizer<object>();
        expect(c.getExistingId({})).toBe(-1);
        expect(c.size()).toBe(0);
    });

    it('clear resets all mappings and the strategy', () => {
        const c = new Canonicalizer<object>();
        const obj = { tag: 'clear' };
        c.getId(obj);
        expect(c.size()).toBe(1);
        c.clear();
        expect(c.size()).toBe(0);
        expect(c.getStats().strategy).toBe('uninitialized');
        expect(c.get(0)).toBeUndefined();
        // After clear the Symbol marker is gone, so the object gets a fresh id.
        expect(c.getId(obj)).toBe(0);
    });

    it('getStats reports strategy, size, bucketCount and collisionCount', () => {
        const c = new Canonicalizer<object>();
        c.getId({});
        c.getId({});
        const stats = c.getStats();
        expect(stats.strategy).toBe('objectIdentity');
        expect(stats.size).toBe(2);
        expect(stats.bucketCount).toBe(0);
        expect(stats.collisionCount).toBe(0);
    });

    it('auto-selects objectIdentity for objects', () => {
        const c = new Canonicalizer<object>();
        c.getId({ a: 1 });
        expect(c.getStats().strategy).toBe('objectIdentity');
    });

    it('auto-selects stringIdentity for strings', () => {
        const c = new Canonicalizer<string>();
        c.getId('hello');
        expect(c.getStats().strategy).toBe('stringIdentity');
    });

    it('auto-selects numberWithEquality for numbers with a comparer', () => {
        const c = new Canonicalizer<number>(undefined, (a, b) => a === b);
        c.getId(42);
        expect(c.getStats().strategy).toBe('numberWithEquality');
    });

    it('objectIdentity throws when passed a frozen object', () => {
        const c = new Canonicalizer<object>();
        const frozen = Object.freeze({ tag: 'frozen' });
        expect(() => c.getId(frozen)).toThrow();
        expect(c.size()).toBe(0);
        // getExistingId does not throw, it just reports not registered.
        expect(c.getExistingId(frozen)).toBe(-1);
    });

    it('handles different concrete object types under objectIdentity', () => {
        class A {}
        class B {}
        const c = new Canonicalizer<object>();
        const a = new A();
        const b = new B();
        const arr = [1, 2, 3];
        const fn = (): number => 0;
        expect(c.getId(a)).toBe(0);
        expect(c.getId(b)).toBe(1);
        expect(c.getId(arr)).toBe(2);
        expect(c.getId(fn)).toBe(3);
        // idempotent across mixed types
        expect(c.getId(a)).toBe(0);
        expect(c.getId(fn)).toBe(3);
        expect(c.size()).toBe(4);
        expect(c.get(0)).toBe(a);
        expect(c.get(3)).toBe(fn);
    });

    it('stringIdentity canonicalizes strings by value', () => {
        const c = new Canonicalizer<string>();
        expect(c.getId('a')).toBe(0);
        expect(c.getId('b')).toBe(1);
        // Same string value yields the same id, even from a different reference.
        expect(c.getId('a')).toBe(0);
        expect(c.size()).toBe(2);
    });

    it('stringIdentity supports reverse lookup and existing-id queries', () => {
        const c = new Canonicalizer<string>();
        expect(c.getId('alpha')).toBe(0);
        expect(c.getId('beta')).toBe(1);
        expect(c.get(0)).toBe('alpha');
        expect(c.get(1)).toBe('beta');
        expect(c.getExistingId('alpha')).toBe(0);
        expect(c.getExistingId('gamma')).toBe(-1);
    });

    it('stringIdentity resizes its bucket table under heavy load', () => {
        const c = new Canonicalizer<string>();
        const n = 200;
        for (let i = 0; i < n; i++) {
            c.getId(`str${i}`);
        }
        expect(c.size()).toBe(n);
        for (let i = 0; i < n; i++) {
            expect(c.getExistingId(`str${i}`)).toBe(i);
            expect(c.get(i)).toBe(`str${i}`);
        }
        expect(c.getStats().bucketCount).toBeGreaterThan(0);
    });

    it('numberWithEquality canonicalizes with a custom key extractor and comparer', () => {
        interface Pt {
            x: number;
            y: number;
        }
        const c = new Canonicalizer<Pt>(
            p => p.x,
            (a, b) => a.x === b.x
        );
        const p1: Pt = { x: 1, y: 10 };
        const p2: Pt = { x: 1, y: 20 }; // same x => equal per comparer
        const p3: Pt = { x: 2, y: 30 };
        expect(c.getId(p1)).toBe(0);
        expect(c.getId(p2)).toBe(0);
        expect(c.getId(p3)).toBe(1);
        expect(c.size()).toBe(2);
        expect(c.getStats().strategy).toBe('numberWithEquality');
        expect(c.get(0)).toBe(p1);
    });

    it('numberWithEquality resizes under heavy load', () => {
        const c = new Canonicalizer<number>(undefined, (a, b) => a === b);
        const n = 300;
        for (let i = 0; i < n; i++) {
            expect(c.getId(i)).toBe(i);
        }
        expect(c.size()).toBe(n);
        for (let i = 0; i < n; i++) {
            expect(c.getExistingId(i)).toBe(i);
            expect(c.get(i)).toBe(i);
        }
        expect(c.getStats().bucketCount).toBeGreaterThan(0);
    });

    it('numberWithEquality chain walk skips a removed slot at the chain head', () => {
        interface Named {
            name: string;
        }
        const c = new Canonicalizer<Named>(
            p => 1, // same key => same hash bucket => forced chain
            (a, b) => a.name === b.name
        );
        const first: Named = { name: 'first' };
        const second: Named = { name: 'second' };
        const idFirst = c.getId(first);
        const idSecond = c.getId(second);
        expect(idSecond).not.toBe(idFirst);

        c.removeAt(idFirst); // remove the chain head slot

        expect(c.getExistingId(second)).toBe(idSecond); // live row still hit through the removed slot
        expect(c.getExistingId({ name: 'first' })).toBe(-1); // removed value must not match
        const reId = c.getId({ name: 'first' }); // re-register equal value => fresh ID
        expect(reId).not.toBe(idFirst);
        expect(reId).toBeGreaterThan(idSecond);
        expect(c.get(reId)!.name).toBe('first');
    });

    it('numberWithEquality chain walk skips a removed slot in the middle of the chain', () => {
        interface Named {
            name: string;
        }
        const c = new Canonicalizer<Named>(
            p => 1,
            (a, b) => a.name === b.name
        );
        const a1: Named = { name: 'a1' };
        const b1: Named = { name: 'b1' };
        const c1: Named = { name: 'c1' };
        const idA = c.getId(a1);
        const idB = c.getId(b1);
        const idC = c.getId(c1);
        expect(idC).toBeGreaterThan(idB);
        expect(idB).toBeGreaterThan(idA);

        c.removeAt(idB); // remove the middle link

        expect(c.getExistingId(c1)).toBe(idC); // tail reached through the removed middle
        expect(c.getExistingId(a1)).toBe(idA); // head still reachable
        expect(c.getExistingId({ name: 'b1' })).toBe(-1);
        expect(c.getId({ name: 'b1' })).not.toBe(idB); // fresh ID on re-register
    });

    it('numberWithEquality registers new values after the whole chain is removed', () => {
        interface Named {
            name: string;
        }
        const c = new Canonicalizer<Named>(
            p => 1,
            (a, b) => a.name === b.name
        );
        const id1 = c.getId({ name: 'one' });
        const id2 = c.getId({ name: 'two' });
        c.removeAt(id1);
        c.removeAt(id2);

        const fresh: Named = { name: 'fresh' };
        const idFresh = c.getId(fresh); // chain walk passes two removed slots, appends
        expect(idFresh).toBeGreaterThan(id2);
        expect(c.getExistingId(fresh)).toBe(idFresh);
        expect(c.get(idFresh)).toBe(fresh);
        expect(c.getExistingId({ name: 'one' })).toBe(-1);
        expect(c.getExistingId({ name: 'two' })).toBe(-1);
    });
});
