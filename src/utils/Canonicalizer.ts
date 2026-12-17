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

const MIN_TABLE_CAPACITY = 16;
const DEFAULT_LOAD_FACTOR = 0.7;
const MAX_TABLE_CAPACITY = 0x40000000;
const OBJECT_IDENTITY_SLOT_EPOCH_BASE = 0x800000;

type CanonicalizerStrategy = 'uninitialized' | 'objectIdentity' | 'numberWithEquality' | 'stringIdentity';

export interface ObjectIdentitySlot<T> {
    get(item: T): number | undefined;
    set(item: T, value: number | undefined): void;
    clear(): void;
}

let nextObjectIdentitySlotEpoch = 1;

export function createObjectIdentitySlot<T extends { canonicalizerSlot?: number }>(): ObjectIdentitySlot<T> {
    let epoch = nextObjectIdentitySlotEpoch++;
    return {
        get: item => {
            const packed = item.canonicalizerSlot;
            if (packed === undefined) {
                return undefined;
            }
            const packedEpoch = Math.floor(packed / OBJECT_IDENTITY_SLOT_EPOCH_BASE);
            return packedEpoch === epoch ? packed - packedEpoch * OBJECT_IDENTITY_SLOT_EPOCH_BASE : undefined;
        },
        set: (item, value) => {
            if (value === undefined) {
                item.canonicalizerSlot = undefined;
                return;
            }
            if (value < 0 || value >= OBJECT_IDENTITY_SLOT_EPOCH_BASE) {
                throw new Error(`ObjectIdentitySlot id ${value} exceeds epoch base ${OBJECT_IDENTITY_SLOT_EPOCH_BASE}`);
            }
            item.canonicalizerSlot = epoch * OBJECT_IDENTITY_SLOT_EPOCH_BASE + value;
        },
        clear: () => {
            epoch = nextObjectIdentitySlotEpoch++;
        },
    };
}

export interface CanonicalizerStats {
    strategy: CanonicalizerStrategy;
    size: number;
    bucketCount: number;
    collisionCount: number;
    maxChainLength: number;
    unsupportedKeyFailures: number;
}

function nextPowerOfTwoAtLeast(value: number): number {
    let capacity = MIN_TABLE_CAPACITY;
    while (capacity < value) {
        capacity *= 2;
        if (capacity > MAX_TABLE_CAPACITY) {
            throw new Error(`Canonicalizer table capacity ${value} exceeds supported capacity`);
        }
    }
    return capacity;
}

function mixNumber(value: number): number {
    let hash = Math.imul(value ^ 0x9e3779b9, 0x85ebca6b);
    hash ^= hash >>> 16;
    hash = Math.imul(hash, 0x7feb352d);
    hash ^= hash >>> 15;
    return hash;
}

function hashString(value: string): number {
    let hash = 0x811c9dc5;
    for (let i = 0; i < value.length; i++) {
        hash ^= value.charCodeAt(i);
        hash = Math.imul(hash, 0x01000193);
    }
    hash ^= hash >>> 16;
    return hash;
}

/**
 * Utility class to map objects to dense integer IDs.
 * Used for performance optimization to replace object-based maps/sets with array-based structures.
 *
 * @template T - The type of items to canonicalize
 */
export class Canonicalizer<T> {
    // Array from integer ID to Item; undefined = removed via removeAt (ID is not recycled).
    private list: (T | undefined)[] = [];

    private keyExtractor: (item: T) => unknown;
    private equalityComparer?: (a: T, b: T) => boolean;
    private readonly usesDefaultKeyExtractor: boolean;

    private strategy: CanonicalizerStrategy = 'uninitialized';
    private objectIdSymbol: symbol = Symbol('HomeFlowCanonicalizerId');
    private objectIdentitySlot?: ObjectIdentitySlot<T>;

    private numberKeys: Int32Array = new Int32Array(0);
    private numberHeads: Int32Array = new Int32Array(0);
    private numberOccupied: Uint8Array = new Uint8Array(0);
    private stringHashes: Int32Array = new Int32Array(0);
    private stringHeads: Int32Array = new Int32Array(0);
    private stringOccupied: Uint8Array = new Uint8Array(0);
    private nextById: Int32Array = new Int32Array(0);

    private bucketCount: number = 0;
    private threshold: number = 0;
    private mask: number = 0;
    private collisionCount: number = 0;
    private maxChainLength: number = 0;
    private unsupportedKeyFailures: number = 0;

    private scratchFoundStored: T | undefined = undefined;

    /**
     * @param keyExtractor - Function to extract a unique key from an item.
     *                       Defaults to identity (using the item itself as key).
     */
    constructor( keyExtractor?: (item: T) => unknown,
                 equalityComparer?: (a: T, b: T) => boolean,
                 objectIdentitySlot?: ObjectIdentitySlot<T>) {
        this.usesDefaultKeyExtractor = keyExtractor === undefined;
        this.keyExtractor = keyExtractor ?? ((i) => i);
        this.equalityComparer = equalityComparer;
        this.objectIdentitySlot = objectIdentitySlot;
    }

    /**
     * Get the unique integer ID for an item.
     * If the item (or its key) has been seen before, returns the existing ID.
     * Otherwise, assigns a new ID.
     */
    public getId(item: T): number {
        const key = this.keyExtractor(item);
        this.ensureStrategy(key, item);

        if (this.strategy === 'objectIdentity') {
            return this.getObjectIdentityId(item, key);
        }
        if (this.strategy === 'numberWithEquality') {
            return this.getNumberKeyId(key as number, item);
        }
        if (this.strategy === 'stringIdentity') {
            return this.getStringKeyId(key as string, item);
        }

        return this.failUnsupportedKey(key);
    }

    private hasDuplicateKeyResolver(item: T): item is T & { preferCanonicalRepresentative(existing: T): T } {
        return (
            item !== null &&
            item !== undefined &&
            typeof (item as { preferCanonicalRepresentative?: unknown })
                .preferCanonicalRepresentative === 'function'
        );
    }

    private maybeUpdateRepresentative(id: number, incoming: T, stored: T): void {
        if (this.hasDuplicateKeyResolver(incoming)) {
            this.list[id] = incoming.preferCanonicalRepresentative(stored);
        }
    }

    /**
     * Get the integer ID of an item if it already exists.
     * Returns -1 if the item has not been canonicalized.
     */
    public getExistingId(item: T): number {
        const key = this.keyExtractor(item);
        this.ensureStrategy(key, item);

        if (this.strategy === 'objectIdentity') {
            return this.getExistingObjectIdentityId(item, key);
        }
        if (this.strategy === 'numberWithEquality') {
            return this.getExistingNumberKeyId(key as number, item);
        }
        if (this.strategy === 'stringIdentity') {
            return this.getExistingStringKeyId(key as string, item);
        }

        return this.failUnsupportedKey(key);
    }

    /**
     * Get the item associated with an integer ID.
     */
    public get(id: number): T | undefined {
        return this.list[id];
    }

    /**
     * Remove the item at the given ID by setting the slot to undefined.
     * The ID is NOT recycled — subsequent registrations still get fresh dense IDs.
     *
     * Strategy semantics of a removed slot:
     * - numberWithEquality: the ID remains on the hash chain (numberHeads/nextById);
     *   chain walks skip removed slots, so equals() never receives undefined.
     *   Re-registering an equal value allocates a fresh ID — the removed slot's ID is never reused.
     * - objectIdentity: does NOT remove the Symbol property from the object;
     *   the Symbol remains for audit traceability. Consequently the removed instance
     *   must not be passed to getId()/register again (it would resolve to the dead ID
     *   via its Symbol) — callers must guarantee this (TempSignatureCanonicalizer.retire does).
     */
    public removeAt(id: number): void {
        if (id >= 0 && id < this.list.length) {
            this.list[id] = undefined;
        }
    }

    /**
     * Get the total number of unique items seen so far (includes removed slots).
     */
    public size(): number {
        return this.list.length;
    }

    public getStats(): CanonicalizerStats {
        return {
            strategy: this.strategy,
            size: this.list.length,
            bucketCount: this.bucketCount,
            collisionCount: this.collisionCount,
            maxChainLength: this.maxChainLength,
            unsupportedKeyFailures: this.unsupportedKeyFailures,
        };
    }

    /**
     * Clear all mappings.
     */
    public clear(): void {
        this.objectIdentitySlot?.clear();
        if (this.strategy === 'objectIdentity' && this.objectIdentitySlot === undefined) {
            for (const item of this.list) {
                const candidate = item as unknown;
                if ((typeof candidate === 'object' && candidate !== null) || typeof candidate === 'function') {
                    delete (candidate as { [key: symbol]: number | undefined })[this.objectIdSymbol];
                }
            }
        }
        this.list = [];
        this.strategy = 'uninitialized';
        this.objectIdSymbol = Symbol('HomeFlowCanonicalizerId');
        this.numberKeys = new Int32Array(0);
        this.numberHeads = new Int32Array(0);
        this.numberOccupied = new Uint8Array(0);
        this.stringHashes = new Int32Array(0);
        this.stringHeads = new Int32Array(0);
        this.stringOccupied = new Uint8Array(0);
        this.nextById = new Int32Array(0);
        this.bucketCount = 0;
        this.threshold = 0;
        this.mask = 0;
        this.collisionCount = 0;
        this.maxChainLength = 0;
        this.unsupportedKeyFailures = 0;
    }

    private ensureStrategy(key: unknown, item: T): void {
        if (this.strategy !== 'uninitialized') {
            return;
        }

        if (!this.equalityComparer && this.usesDefaultKeyExtractor && this.isObjectLike(key) && key === item) {
            this.strategy = 'objectIdentity';
            return;
        }

        if (!this.equalityComparer && this.usesDefaultKeyExtractor && typeof key === 'string') {
            this.strategy = 'stringIdentity';
            this.initializeStringTable();
            return;
        }

        if (this.equalityComparer && typeof key === 'number' && Number.isInteger(key)) {
            this.strategy = 'numberWithEquality';
            this.initializeNumberTable();
            return;
        }

        this.failUnsupportedKey(key);
    }

    private getObjectIdentityId(item: T, key: unknown): number {
        if (!this.isObjectLike(key) || key !== item) {
            return this.failUnsupportedKey(key);
        }

        const slot = this.objectIdentitySlot;
        if (slot !== undefined) {
            const existing = slot.get(item);
            if (existing !== undefined) {
                return existing;
            }
            if (!Object.isExtensible(key)) {
                throw new Error('Canonicalizer objectIdentity strategy requires extensible objects');
            }
            const id = this.list.length;
            slot.set(item, id);
            this.list.push(item);
            return id;
        }

        const objectKey = key as { [key: symbol]: number | undefined };
        const existing = objectKey[this.objectIdSymbol];
        if (existing !== undefined) {
            return existing;
        }

        if (!Object.isExtensible(key)) {
            throw new Error('Canonicalizer objectIdentity strategy requires extensible objects');
        }

        const id = this.list.length;
        objectKey[this.objectIdSymbol] = id;
        this.list.push(item);
        return id;
    }

    private getExistingObjectIdentityId(item: T, key: unknown): number {
        if (!this.isObjectLike(key) || key !== item) {
            return this.failUnsupportedKey(key);
        }
        const slot = this.objectIdentitySlot;
        if (slot !== undefined) {
            const existing = slot.get(item);
            return existing === undefined ? -1 : existing;
        }
        const existing = (key as { [key: symbol]: number | undefined })[this.objectIdSymbol];
        return existing === undefined ? -1 : existing;
    }

    private getNumberKeyId(key: number, item: T): number {
        if (!Number.isInteger(key)) {
            return this.failUnsupportedKey(key);
        }
        const slot = this.findNumberSlot(key);
        if (this.numberOccupied[slot] !== 0) {
            let chainLength = 0;
            let id = this.numberHeads[slot];
            while (id !== -1) {
                const stored = this.list[id];
                if (stored === undefined) {
                    id = this.nextById[id];
                    continue;
                }
                chainLength++;
                if (this.equalityComparer!(item, stored)) {
                    this.scratchFoundStored = stored;
                    this.maybeUpdateRepresentative(id, item, stored);
                    this.updateMaxChainLength(chainLength);
                    return id;
                }
                id = this.nextById[id];
            }
            this.collisionCount++;
            this.updateMaxChainLength(chainLength + 1);
            return this.appendNumberId(slot, key, item);
        }

        return this.appendNumberBucket(slot, key, item);
    }

    /**
     * Probe-and-miss registration (numberWithEquality only): walk the hash chain
     * matching stored rows against a flyweight matcher — zero allocation on the hit
     * path. Only a miss invokes `make` to allocate the item for table insertion.
     *
     * `matcher` is a caller-owned comparison carrier (flyweight); `matches` must be a
     * static (non-capturing) function so the hit path performs no closure allocation.
     * The `make` product MUST hash to `key` (same formula the caller computes it from).
     */
    public getIdByKey<M>(
        key: number,
        matcher: M,
        matches: (stored: T, matcher: M) => boolean,
        make: () => T
    ): number {
        if (this.strategy === 'uninitialized') {
            const probe = make();
            return this.getId(probe);
        }
        if (this.strategy !== 'numberWithEquality' || !Number.isInteger(key)) {
            const probe = make();
            return this.getId(probe);
        }
        const slot = this.findNumberSlot(key);
        if (this.numberOccupied[slot] !== 0) {
            let chainLength = 0;
            let id = this.numberHeads[slot];
            while (id !== -1) {
                const stored = this.list[id];
                if (stored === undefined) {
                    id = this.nextById[id];
                    continue;
                }
                chainLength++;
                if (matches(stored, matcher)) {
                    this.updateMaxChainLength(chainLength);
                    return id;
                }
                id = this.nextById[id];
            }
            this.collisionCount++;
            this.updateMaxChainLength(chainLength + 1);
            const item = make();
            return this.appendNumberId(slot, key, item);
        }

        const item = make();
        return this.appendNumberBucket(slot, key, item);
    }

    private getExistingNumberKeyId(key: number, item: T): number {
        if (!Number.isInteger(key)) {
            return this.failUnsupportedKey(key);
        }
        const slot = this.findExistingNumberSlot(key);
        if (slot < 0) {
            return -1;
        }

        let id = this.numberHeads[slot];
        while (id !== -1) {
            const stored = this.list[id];
            if (stored === undefined) {
                id = this.nextById[id];
                continue;
            }
            if (this.equalityComparer!(item, stored)) {
                return id;
            }
            id = this.nextById[id];
        }
        return -1;
    }

    private getStringKeyId(key: string, item: T): number {
        const hash = hashString(key);
        const slot = this.findStringSlot(hash, key);
        if (this.stringOccupied[slot] !== 0) {
            return this.findStringIdOrAppend(slot, key, item);
        }
        return this.appendStringBucket(slot, hash, item);
    }

    private getExistingStringKeyId(key: string, item: T): number {
        if (!this.usesDefaultKeyExtractor || item !== key as unknown as T) {
            return this.failUnsupportedKey(key);
        }

        const hash = hashString(key);
        const slot = this.findExistingStringSlot(hash, key);
        if (slot < 0) {
            return -1;
        }

        let id = this.stringHeads[slot];
        while (id !== -1) {
            if (this.list[id] === key as unknown as T) {
                return id;
            }
            id = this.nextById[id];
        }
        return -1;
    }

    private findStringIdOrAppend(slot: number, key: string, item: T): number {
        if (!this.usesDefaultKeyExtractor || item !== key as unknown as T) {
            return this.failUnsupportedKey(key);
        }

        let chainLength = 0;
        let id = this.stringHeads[slot];
        while (id !== -1) {
            chainLength++;
            if (this.list[id] === key as unknown as T) {
                this.updateMaxChainLength(chainLength);
                return id;
            }
            id = this.nextById[id];
        }
        this.collisionCount++;
        this.updateMaxChainLength(chainLength + 1);
        return this.appendStringId(slot, item);
    }

    private appendNumberBucket(slot: number, key: number, item: T): number {
        this.ensureBucketCapacityForInsert('numberWithEquality');
        const insertSlot = this.findNumberSlot(key);
        const id = this.list.length;
        this.ensureNextCapacity(id + 1);
        this.numberKeys[insertSlot] = key | 0;
        this.numberHeads[insertSlot] = id;
        this.numberOccupied[insertSlot] = 1;
        this.nextById[id] = -1;
        this.bucketCount++;
        this.updateMaxChainLength(1);
        this.list.push(item);
        return id;
    }

    private appendNumberId(slot: number, key: number, item: T): number {
        const id = this.list.length;
        this.ensureNextCapacity(id + 1);
        this.nextById[id] = this.numberHeads[slot];
        this.numberHeads[slot] = id;
        this.list.push(item);
        return id;
    }

    private appendStringBucket(slot: number, hash: number, item: T): number {
        this.ensureBucketCapacityForInsert('stringIdentity');
        const insertSlot = this.findStringSlot(hash, item as unknown as string);
        const id = this.list.length;
        this.ensureNextCapacity(id + 1);
        this.stringHashes[insertSlot] = hash;
        this.stringHeads[insertSlot] = id;
        this.stringOccupied[insertSlot] = 1;
        this.nextById[id] = -1;
        this.bucketCount++;
        this.updateMaxChainLength(1);
        this.list.push(item);
        return id;
    }

    private appendStringId(slot: number, item: T): number {
        const id = this.list.length;
        this.ensureNextCapacity(id + 1);
        this.nextById[id] = this.stringHeads[slot];
        this.stringHeads[slot] = id;
        this.list.push(item);
        return id;
    }

    private initializeNumberTable(expectedEntries: number = 1024): void {
        const capacity = nextPowerOfTwoAtLeast(Math.ceil(expectedEntries / DEFAULT_LOAD_FACTOR));
        this.numberKeys = new Int32Array(capacity);
        this.numberHeads = new Int32Array(capacity).fill(-1);
        this.numberOccupied = new Uint8Array(capacity);
        this.nextById = new Int32Array(Math.max(16, expectedEntries)).fill(-1);
        this.mask = capacity - 1;
        this.threshold = Math.max(1, Math.floor(capacity * DEFAULT_LOAD_FACTOR));
    }

    private initializeStringTable(expectedEntries: number = 1024): void {
        const capacity = nextPowerOfTwoAtLeast(Math.ceil(expectedEntries / DEFAULT_LOAD_FACTOR));
        this.stringHashes = new Int32Array(capacity);
        this.stringHeads = new Int32Array(capacity).fill(-1);
        this.stringOccupied = new Uint8Array(capacity);
        this.nextById = new Int32Array(Math.max(16, expectedEntries)).fill(-1);
        this.mask = capacity - 1;
        this.threshold = Math.max(1, Math.floor(capacity * DEFAULT_LOAD_FACTOR));
    }

    private ensureBucketCapacityForInsert(strategy: 'numberWithEquality' | 'stringIdentity'): void {
        if (this.bucketCount + 1 <= this.threshold) {
            return;
        }

        if (strategy === 'numberWithEquality') {
            this.rehashNumberTable(this.numberKeys.length * 2);
        } else {
            this.rehashStringTable(this.stringHashes.length * 2);
        }
    }

    private ensureNextCapacity(required: number): void {
        if (required <= this.nextById.length) {
            return;
        }
        let newCapacity = this.nextById.length === 0 ? 16 : this.nextById.length;
        while (newCapacity < required) {
            newCapacity *= 2;
        }
        const next = new Int32Array(newCapacity).fill(-1);
        next.set(this.nextById);
        this.nextById = next;
    }

    private findNumberSlot(key: number): number {
        let slot = mixNumber(key | 0) & this.mask;
        while (this.numberOccupied[slot] !== 0 && this.numberKeys[slot] !== (key | 0)) {
            slot = (slot + 1) & this.mask;
        }
        return slot;
    }

    private findExistingNumberSlot(key: number): number {
        let slot = mixNumber(key | 0) & this.mask;
        while (this.numberOccupied[slot] !== 0) {
            if (this.numberKeys[slot] === (key | 0)) {
                return slot;
            }
            slot = (slot + 1) & this.mask;
        }
        return -1;
    }

    private findStringSlot(hash: number, key: string): number {
        let slot = mixNumber(hash) & this.mask;
        while (this.stringOccupied[slot] !== 0) {
            if (this.stringHashes[slot] === hash && this.stringBucketContainsKey(slot, key)) {
                return slot;
            }
            slot = (slot + 1) & this.mask;
        }
        return slot;
    }

    private findExistingStringSlot(hash: number, key: string): number {
        let slot = mixNumber(hash) & this.mask;
        while (this.stringOccupied[slot] !== 0) {
            if (this.stringHashes[slot] === hash && this.stringBucketContainsKey(slot, key)) {
                return slot;
            }
            slot = (slot + 1) & this.mask;
        }
        return -1;
    }

    private stringBucketContainsKey(slot: number, key: string): boolean {
        let id = this.stringHeads[slot];
        while (id !== -1) {
            if (this.list[id] === key as unknown as T) {
                return true;
            }
            id = this.nextById[id];
        }
        return false;
    }

    private rehashNumberTable(newCapacity: number): void {
        this.initializeNumberTableWithCapacity(newCapacity);
        const items = this.list;
        this.list = [];
        for (const item of items) {
            if (item === undefined) {
                continue; // Skip removed slots (IDs not recycled, holes preserved by nextById).
            }
            const key = this.keyExtractor(item) as number;
            const slot = this.findNumberSlot(key);
            if (this.numberOccupied[slot] === 0) {
                this.appendNumberBucket(slot, key, item);
            } else {
                this.appendNumberId(slot, key, item);
            }
        }
    }

    private rehashStringTable(newCapacity: number): void {
        this.initializeStringTableWithCapacity(newCapacity);
        const items = this.list;
        this.list = [];
        for (const item of items) {
            if (item === undefined) {
                continue; // Skip removed slots.
            }
            const key = this.keyExtractor(item) as string;
            const hash = hashString(key);
            const slot = this.findStringSlot(hash, key);
            if (this.stringOccupied[slot] === 0) {
                this.appendStringBucket(slot, hash, item);
            } else {
                this.appendStringId(slot, item);
            }
        }
    }

    private initializeNumberTableWithCapacity(capacity: number): void {
        if (capacity > MAX_TABLE_CAPACITY) {
            throw new Error(`Canonicalizer number table capacity ${capacity} exceeds supported capacity`);
        }
        this.numberKeys = new Int32Array(capacity);
        this.numberHeads = new Int32Array(capacity).fill(-1);
        this.numberOccupied = new Uint8Array(capacity);
        this.nextById = new Int32Array(Math.max(16, this.list.length * 2)).fill(-1);
        this.mask = capacity - 1;
        this.threshold = Math.max(1, Math.floor(capacity * DEFAULT_LOAD_FACTOR));
        this.bucketCount = 0;
    }

    private initializeStringTableWithCapacity(capacity: number): void {
        if (capacity > MAX_TABLE_CAPACITY) {
            throw new Error(`Canonicalizer string table capacity ${capacity} exceeds supported capacity`);
        }
        this.stringHashes = new Int32Array(capacity);
        this.stringHeads = new Int32Array(capacity).fill(-1);
        this.stringOccupied = new Uint8Array(capacity);
        this.nextById = new Int32Array(Math.max(16, this.list.length * 2)).fill(-1);
        this.mask = capacity - 1;
        this.threshold = Math.max(1, Math.floor(capacity * DEFAULT_LOAD_FACTOR));
        this.bucketCount = 0;
    }

    private updateMaxChainLength(length: number): void {
        if (length > this.maxChainLength) {
            this.maxChainLength = length;
        }
    }

    private isObjectLike(value: unknown): boolean {
        return (typeof value === 'object' && value !== null) || typeof value === 'function';
    }

    private failUnsupportedKey(key: unknown): never {
        this.unsupportedKeyFailures++;
        const keyType = key === null ? 'null' : typeof key;
        throw new Error(`Canonicalizer does not support key type '${keyType}' without an explicit optimized strategy`);
    }

    /**
     * Returns the stored item that was found during the last successful
     * {@link getNumberKeyId} lookup, or `undefined` if no such lookup has
     * occurred. This is a scratch field carried over from the homeflow
     * implementation.
     */
    public getScratchFoundStored(): T | undefined {
        return this.scratchFoundStored;
    }
}
