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

const EMPTY_VALUE: unique symbol = Symbol('CompactMap.empty');

function sameKey(a: unknown, b: unknown): boolean {
    return a === b || (a !== a && b !== b);
}

/**
 * A more memory-efficient replacement for native Map for small tables: one entry is stored inline,
 * further entries share one flat [key, value, ...] array instead of a hash table (an empty native
 * Map is ~192B). Keys use SameValueZero, matching native Map semantics.
 *
 * When to use:
 * - Small tables (recommended: fewer than 16 entries, typically 0-1) that are not hot and not
 *   looked up frequently. get/set/has/delete scan linearly (O(n)), while native Map is O(1)
 *   (hash table); large or hot tables should stay native Map.
 *
 * Compatibility caveats:
 * - Not a native Map: `instanceof Map` and `structuredClone` do not work.
 * - `delete` during iteration differs from native Map: deleting the current (or an already
 *   visited) entry shifts later entries left and skips the next one. Avoid mutating while iterating.
 */
export class CompactMap<K, V> {
    private firstKey: K | undefined;
    private firstValue: V | typeof EMPTY_VALUE;
    private rest: Array<K | V> | undefined;

    constructor() {
        this.firstKey = undefined;
        this.firstValue = EMPTY_VALUE;
        this.rest = undefined;
    }

    /** @internal Builds a map from a set with exact entry-array capacity, preserving last-wins duplicates. */
    public static fromSet<K, V>(items: Set<V>, keyOf: (item: V) => K): CompactMap<K, V> {
        const map = new CompactMap<K, V>();
        const count = items.size;
        if (count === 0) {
            return map;
        }
        const iterator = items.values();
        const first = iterator.next().value as V;
        map.firstKey = keyOf(first);
        map.firstValue = first;
        if (count === 1) {
            return map;
        }
        const rest = new Array<K | V>(2 * (count - 1));
        let write = 0;
        for (let i = 1; i < count; i++) {
            const item = iterator.next().value as V;
            const key = keyOf(item);
            if (sameKey(key, map.firstKey)) {
                map.firstValue = item;
                continue;
            }
            let duplicate = -1;
            for (let j = 0; j < write; j += 2) {
                if (sameKey(rest[j], key)) {
                    duplicate = j;
                    break;
                }
            }
            if (duplicate >= 0) {
                rest[duplicate + 1] = item;
                continue;
            }
            rest[write++] = key;
            rest[write++] = item;
        }
        rest.length = write;
        map.rest = write === 0 ? undefined : rest;
        return map;
    }

    /** @internal Builds a map from a native Map with exact entry-array capacity. */
    public static fromMap<K, V>(source: Map<K, V>): CompactMap<K, V> {
        const map = new CompactMap<K, V>();
        const count = source.size;
        if (count === 0) {
            return map;
        }
        const iterator = source.entries();
        const first = iterator.next().value as [K, V];
        map.firstKey = first[0];
        map.firstValue = first[1];
        if (count === 1) {
            return map;
        }
        const rest = new Array<K | V>(2 * (count - 1));
        let write = 0;
        for (let i = 1; i < count; i++) {
            const [key, value] = iterator.next().value as [K, V];
            rest[write++] = key;
            rest[write++] = value;
        }
        map.rest = rest;
        return map;
    }

    public get size(): number {
        if (this.firstValue === EMPTY_VALUE) {
            return 0;
        }
        const rest = this.rest;
        return rest === undefined ? 1 : (rest.length >> 1) + 1;
    }

    public get [Symbol.toStringTag](): string {
        return 'Map';
    }

    public clear(): void {
        this.firstKey = undefined;
        this.firstValue = EMPTY_VALUE;
        this.rest = undefined;
    }

    public delete(key: K): boolean {
        if (this.firstValue === EMPTY_VALUE) {
            return false;
        }
        if (sameKey(this.firstKey, key)) {
            const rest = this.rest;
            if (rest === undefined) {
                this.firstKey = undefined;
                this.firstValue = EMPTY_VALUE;
                return true;
            }
            this.firstKey = rest[0] as K;
            this.firstValue = rest[1] as V;
            rest.splice(0, 2);
            if (rest.length === 0) {
                this.rest = undefined;
            }
            return true;
        }
        const rest = this.rest;
        if (rest === undefined) {
            return false;
        }
        for (let i = 0; i < rest.length; i += 2) {
            if (sameKey(rest[i], key)) {
                rest.splice(i, 2);
                if (rest.length === 0) {
                    this.rest = undefined;
                }
                return true;
            }
        }
        return false;
    }

    public get(key: K): V | undefined {
        if (this.firstValue === EMPTY_VALUE) {
            return undefined;
        }
        if (sameKey(this.firstKey, key)) {
            return this.firstValue as V;
        }
        const rest = this.rest;
        if (rest !== undefined) {
            for (let i = 0; i < rest.length; i += 2) {
                if (sameKey(rest[i], key)) {
                    return rest[i + 1] as V;
                }
            }
        }
        return undefined;
    }

    public has(key: K): boolean {
        if (this.firstValue === EMPTY_VALUE) {
            return false;
        }
        if (sameKey(this.firstKey, key)) {
            return true;
        }
        const rest = this.rest;
        if (rest !== undefined) {
            for (let i = 0; i < rest.length; i += 2) {
                if (sameKey(rest[i], key)) {
                    return true;
                }
            }
        }
        return false;
    }

    public set(key: K, value: V): this {
        if (this.firstValue === EMPTY_VALUE) {
            this.firstKey = key;
            this.firstValue = value;
            return this;
        }
        if (sameKey(this.firstKey, key)) {
            this.firstValue = value;
            return this;
        }
        const rest = this.rest;
        if (rest === undefined) {
            this.rest = [key, value];
            return this;
        }
        for (let i = 0; i < rest.length; i += 2) {
            if (sameKey(rest[i], key)) {
                rest[i + 1] = value;
                return this;
            }
        }
        rest.push(key, value);
        return this;
    }

    public forEach(callbackfn: (value: V, key: K, map: Map<K, V>) => void, thisArg?: unknown): void {
        if (this.firstValue === EMPTY_VALUE) {
            return;
        }
        callbackfn.call(thisArg, this.firstValue as V, this.firstKey as K, this as unknown as Map<K, V>);
        let index = 0;
        while (true) {
            const rest = this.rest;
            if (rest === undefined || index >= rest.length) {
                return;
            }
            callbackfn.call(thisArg, rest[index + 1] as V, rest[index] as K, this as unknown as Map<K, V>);
            index += 2;
        }
    }

    public *entries(): IterableIterator<[K, V]> {
        if (this.firstValue === EMPTY_VALUE) {
            return;
        }
        yield [this.firstKey as K, this.firstValue as V];
        const rest = this.rest;
        if (rest !== undefined) {
            for (let i = 0; i < rest.length; i += 2) {
                yield [rest[i] as K, rest[i + 1] as V];
            }
        }
    }

    public *keys(): IterableIterator<K> {
        if (this.firstValue === EMPTY_VALUE) {
            return;
        }
        yield this.firstKey as K;
        const rest = this.rest;
        if (rest !== undefined) {
            for (let i = 0; i < rest.length; i += 2) {
                yield rest[i] as K;
            }
        }
    }

    public *values(): IterableIterator<V> {
        if (this.firstValue === EMPTY_VALUE) {
            return;
        }
        yield this.firstValue as V;
        const rest = this.rest;
        if (rest !== undefined) {
            for (let i = 0; i < rest.length; i += 2) {
                yield rest[i + 1] as V;
            }
        }
    }

    public [Symbol.iterator](): IterableIterator<[K, V]> {
        return this.entries();
    }
}
