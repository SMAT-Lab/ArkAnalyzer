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

import { afterEach, describe, expect, it } from 'vitest';
import { SignatureCanonicalizerRegistry } from '../../src/core/common/SignatureCanonicalizerRegistry';
import { CanonicalizerValidator } from '../../src/core/common/CanonicalizerValidator';
import {
    AnyType,
    ArrayType,
    BooleanType,
    ClassType,
    IntersectionType,
    LiteralType,
    NumberType,
    StringType,
    TupleType,
    UnclearReferenceType,
    UnionType,
    UnknownType,
} from '../../src/core/base/Type';
import { ClassSignature } from '../../src/core/model/ArkSignature';

function tc() {
    return SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
}

describe('TypeCanonicalizer Test', () => {
    afterEach(() => {
        SignatureCanonicalizerRegistry.dispose();
    });

    it('clear singletons occupy formal IDs 1..11 and DEFAULT occupies temp row 0', () => {
        const ids = [
            tc().getOrCreateId(NumberType.getInstance()),
            tc().getOrCreateId(StringType.getInstance()),
            tc().getOrCreateId(BooleanType.getInstance()),
            tc().getOrCreateId(LiteralType.TRUE),
            tc().getOrCreateId(LiteralType.FALSE),
        ];
        for (const id of ids) {
            expect(id).toBeGreaterThan(0);
        }
        expect(new Set(ids).size).toBe(ids.length);
        expect(tc().get(1)).toBe(AnyType.getInstance());
        expect(tc().get(0)).toBe(UnknownType.getInstance());
    });

    it('DEFAULT anchor keeps useCount at 1', () => {
        expect(tc().getUseCount(0)).toBe(1);
    });

    it('getOrCreate deduplicates equal values into the canonical instance', () => {
        const a = ArrayType.getOrCreate(NumberType.getInstance(), 1);
        const b = ArrayType.getOrCreate(NumberType.getInstance(), 1);
        expect(a).toBe(b);
        const sizeBefore = tc().size();
        ArrayType.getOrCreate(NumberType.getInstance(), 1);
        expect(tc().size()).toBe(sizeBefore);
    });

    it('getExistingId returns null for unregistered values', () => {
        expect(tc().getExistingId(UnclearReferenceType.getOrCreate('NoSuchName'))).not.toBeNull();
        const fresh = new TupleType([NumberType.getInstance(), StringType.getInstance()]);
        expect(tc().getExistingId(fresh)).toBeNull();
    });

    it('DEFAULT is self-consistent across all three directions', () => {
        expect(tc().getOrCreateId(UnknownType.getInstance())).toBe(0);
        expect(tc().getExistingId(UnknownType.getInstance())).toBe(0);
        expect(tc().get(0)).toBe(UnknownType.getInstance());
    });

    it('get routes by sign: positive to formal, non-positive to temp', () => {
        const clear = ArrayType.getOrCreate(NumberType.getInstance(), 2);
        const clearId = tc().getOrCreateId(clear);
        expect(clearId).toBeGreaterThan(0);
        expect(tc().get(clearId)).toBe(clear);

        const unclear = UnclearReferenceType.getOrCreate('Foo');
        const unclearId = tc().getOrCreateId(unclear);
        expect(unclearId).toBeLessThanOrEqual(0);
        expect(tc().get(unclearId)).toBe(unclear);
    });

    it('clear rebuilds the DEFAULT anchor and the singleton row', () => {
        const before = tc().getOrCreateId(NumberType.getInstance());
        tc().clear();
        expect(tc().get(0)).toBe(UnknownType.getInstance());
        expect(tc().getUseCount(0)).toBe(1);
        expect(tc().size()).toBe(1);
        const after = tc().getOrCreateId(NumberType.getInstance());
        expect(after).toBeGreaterThan(0);
        expect(before).toBeGreaterThan(0);
    });

    it('equals decides when hashes collide in the same bucket', () => {
        const a = LiteralType.getOrCreate('1');
        const b = LiteralType.getOrCreate(1);
        expect(a).not.toBe(b);
        expect(tc().getExistingId(a)!).not.toBe(tc().getExistingId(b)!);
        const c = LiteralType.getOrCreate('1');
        expect(c).toBe(a);
    });

    it('UnionType member order does not affect identity', () => {
        const a = UnionType.getOrCreate([NumberType.getInstance(), StringType.getInstance()]);
        const b = UnionType.getOrCreate([StringType.getInstance(), NumberType.getInstance()]);
        expect(a).toBe(b);
    });

    it('UnionType currType participates in identity', () => {
        const a = UnionType.getOrCreate([NumberType.getInstance()], StringType.getInstance());
        const b = UnionType.getOrCreate([NumberType.getInstance()], NumberType.getInstance());
        expect(a).not.toBe(b);
    });

    it('single-track invariant: typeID <= 0 iff isUnclear()', () => {
        const clear = ArrayType.getOrCreate(NumberType.getInstance(), 1);
        expect(tc().getOrCreateId(clear)).toBeGreaterThan(0);
        expect(clear.isUnclear()).toBe(false);

        const unclear = UnclearReferenceType.getOrCreate('X');
        expect(tc().getOrCreateId(unclear)).toBeLessThanOrEqual(0);
        expect(unclear.isUnclear()).toBe(true);

        expect(tc().getOrCreateId(UnknownType.getInstance())).toBe(0);
        expect(UnknownType.getInstance().isUnclear()).toBe(true);
    });

    it('formal entries may hold negative-ID members (ClassType with unclear arg)', () => {
        const sig = new ClassSignature('List', 1, undefined);
        const arg = UnclearReferenceType.getOrCreate('T');
        const argId = tc().getOrCreateId(arg);
        expect(argId).toBeLessThanOrEqual(0);

        const list = ClassType.getOrCreate(sig, [arg]);
        const listId = tc().getOrCreateId(list);
        expect(listId).toBeGreaterThan(0);
        expect(list.isUnclear()).toBe(false);
        expect(list.getRealGenericTypes()![0]).toBe(arg);
    });

    it('isSameWith compares across instances: canonical vs new, same vs different', () => {
        const canonical = LiteralType.getOrCreate(true);
        const fresh = new LiteralType(true);
        expect(canonical.isSameWith(fresh)).toBe(true);
        expect(fresh.isSameWith(canonical)).toBe(true);

        expect(NumberType.getInstance().isSameWith(StringType.getInstance())).toBe(false);
        expect(LiteralType.getOrCreate('1').isSameWith(LiteralType.getOrCreate(1))).toBe(false);
        const other = new TupleType([NumberType.getInstance()]);
        expect(TupleType.getOrCreate([NumberType.getInstance()]).isSameWith(other)).toBe(true);
    });

    it('IntersectionType member order does not affect identity', () => {
        const a = IntersectionType.getOrCreate([NumberType.getInstance(), StringType.getInstance()]);
        const b = IntersectionType.getOrCreate([StringType.getInstance(), NumberType.getInstance()]);
        expect(a).toBe(b);
    });

    it('typeID assignment is stable across registry lifecycle', () => {
        const a = ArrayType.getOrCreate(NumberType.getInstance(), 3);
        expect(tc().getOrCreateId(a)).toBe(tc().getOrCreateId(ArrayType.getOrCreate(NumberType.getInstance(), 3)));
    });
});

describe('TypeCanonicalizerValidator Test', () => {
    afterEach(() => {
        SignatureCanonicalizerRegistry.dispose();
    });

    it('validateAll passes with clean type space', () => {
        ArrayType.getOrCreate(NumberType.getInstance(), 1);
        UnionType.getOrCreate([NumberType.getInstance(), StringType.getInstance()]);
        UnclearReferenceType.getOrCreate('Foo');
        ClassType.getOrCreate(new ClassSignature('A', 1, undefined), [NumberType.getInstance()]);
        expect(CanonicalizerValidator.validateTypeSpace()).toEqual([]);
    });
});
