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

const EMPTY_VALUE: unique symbol = Symbol('CompactSet.empty');

function sameValue(a: unknown, b: unknown): boolean {
    return a === b || (a !== a && b !== b);
}

/**
 * A more memory-efficient replacement for native Set for small tables: one element is stored
 * inline, further elements share one flat array instead of a hash table (an empty native Set is
 * ~160B). Values use SameValueZero, matching native Set semantics.
 *
 * When to use:
 * - Small sets (recommended: fewer than 16 elements, typically 0-1) that are not hot and not
 *   looked up frequently. add/has/delete scan linearly (O(n)), while native Set is O(1) (hash
 *   table); large or hot sets should stay native Set.
 *
 * Compatibility caveats:
 * - Not a native Set: `instanceof Set` and `structuredClone` do not work.
 * - `delete` during iteration differs from native Set: deleting the current (or an already
 *   visited) element shifts later elements left and skips the next one. Avoid mutating while iterating.
 */
export class CompactSet<V> {
    private first: V | typeof EMPTY_VALUE;
    private rest: V[] | undefined;

    constructor() {
        this.first = EMPTY_VALUE;
        this.rest = undefined;
    }

    /** @internal Builds a set with exact entry-array capacity, preserving insertion order. */
    public static fromSet<V>(items: Set<V>): CompactSet<V> {
        const set = new CompactSet<V>();
        const count = items.size;
        if (count === 0) {
            return set;
        }
        const iterator = items.values();
        set.first = iterator.next().value as V;
        if (count === 1) {
            return set;
        }
        const rest = new Array<V>(count - 1);
        for (let i = 1; i < count; i++) {
            rest[i - 1] = iterator.next().value as V;
        }
        set.rest = rest;
        return set;
    }

    public get size(): number {
        if (this.first === EMPTY_VALUE) {
            return 0;
        }
        const rest = this.rest;
        return rest === undefined ? 1 : rest.length + 1;
    }

    public get [Symbol.toStringTag](): string {
        return 'Set';
    }

    public add(value: V): this {
        if (this.first === EMPTY_VALUE) {
            this.first = value;
            return this;
        }
        if (sameValue(this.first, value)) {
            return this;
        }
        const rest = this.rest;
        if (rest === undefined) {
            this.rest = [value];
            return this;
        }
        for (let i = 0; i < rest.length; i++) {
            if (sameValue(rest[i], value)) {
                return this;
            }
        }
        rest.push(value);
        return this;
    }

    public has(value: V): boolean {
        if (this.first === EMPTY_VALUE) {
            return false;
        }
        if (sameValue(this.first, value)) {
            return true;
        }
        const rest = this.rest;
        if (rest !== undefined) {
            for (let i = 0; i < rest.length; i++) {
                if (sameValue(rest[i], value)) {
                    return true;
                }
            }
        }
        return false;
    }

    public delete(value: V): boolean {
        if (this.first === EMPTY_VALUE) {
            return false;
        }
        if (sameValue(this.first, value)) {
            const rest = this.rest;
            if (rest === undefined) {
                this.first = EMPTY_VALUE;
                return true;
            }
            this.first = rest[0];
            rest.splice(0, 1);
            if (rest.length === 0) {
                this.rest = undefined;
            }
            return true;
        }
        const rest = this.rest;
        if (rest === undefined) {
            return false;
        }
        for (let i = 0; i < rest.length; i++) {
            if (sameValue(rest[i], value)) {
                rest.splice(i, 1);
                if (rest.length === 0) {
                    this.rest = undefined;
                }
                return true;
            }
        }
        return false;
    }

    public clear(): void {
        this.first = EMPTY_VALUE;
        this.rest = undefined;
    }

    public forEach(callbackfn: (value: V, value2: V, set: Set<V>) => void, thisArg?: unknown): void {
        if (this.first === EMPTY_VALUE) {
            return;
        }
        callbackfn.call(thisArg, this.first as V, this.first as V, this as unknown as Set<V>);
        let index = 0;
        while (true) {
            const rest = this.rest;
            if (rest === undefined || index >= rest.length) {
                return;
            }
            const value = rest[index];
            callbackfn.call(thisArg, value, value, this as unknown as Set<V>);
            index++;
        }
    }

    public *values(): IterableIterator<V> {
        if (this.first === EMPTY_VALUE) {
            return;
        }
        yield this.first as V;
        const rest = this.rest;
        if (rest !== undefined) {
            for (let i = 0; i < rest.length; i++) {
                yield rest[i];
            }
        }
    }

    public *keys(): IterableIterator<V> {
        yield* this.values();
    }

    public *entries(): IterableIterator<[V, V]> {
        for (const value of this.values()) {
            yield [value, value];
        }
    }

    public [Symbol.iterator](): IterableIterator<V> {
        return this.values();
    }
}
