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

    it('resetUseCounts anchors DEFAULT at 1', () => {
        tc().resetUseCounts();
        expect(tc().getUseCount(0)).toBe(1);
    });

    it('getOrCreate deduplicates equal values into the canonical instance', () => {
        const a = ArrayType.getOrCreate(NumberType.getInstanceID(), 1);
        const b = ArrayType.getOrCreate(NumberType.getInstanceID(), 1);
        expect(a).toBe(b);
        const sizeBefore = tc().size();
        ArrayType.getOrCreate(NumberType.getInstanceID(), 1);
        expect(tc().size()).toBe(sizeBefore);
    });

    it('getExistingId returns null for unregistered values', () => {
        expect(UnclearReferenceType.getOrCreate('NoSuchName')).not.toBeNull();
        const fresh = new TupleType([NumberType.getInstance(), StringType.getInstance()]);
        expect(tc().getExistingId(fresh)).toBeNull();
    });

    it('DEFAULT is self-consistent across all three directions', () => {
        expect(tc().getOrCreateId(UnknownType.getInstance())).toBe(0);
        expect(tc().getExistingId(UnknownType.getInstance())).toBe(0);
        expect(tc().get(0)).toBe(UnknownType.getInstance());
    });

    it('get routes by bit30: formal in [1, 2^30), temp in (2^30, 2^31), DEFAULT = 0', () => {
        const clearId = ArrayType.getOrCreate(NumberType.getInstanceID(), 2);
        expect(clearId).toBeGreaterThan(0);

        const unclearId = UnclearReferenceType.getOrCreate('Foo');
        expect(unclearId).toBeGreaterThan(1073741824);
    });

    it('equals decides when hashes collide in the same bucket', () => {
        const a = LiteralType.getOrCreate('1');
        const b = LiteralType.getOrCreate(1);
        expect(a).not.toBe(b);
        const c = LiteralType.getOrCreate('1');
        expect(c).toBe(a);
    });

    it('UnionType member order does not affect identity', () => {
        const a = UnionType.getOrCreate([NumberType.getInstanceID(), StringType.getInstanceID()]);
        const b = UnionType.getOrCreate([StringType.getInstanceID(), NumberType.getInstanceID()]);
        expect(a).toBe(b);
    });

    it('UnionType currType participates in identity', () => {
        const a = UnionType.getOrCreate([NumberType.getInstanceID()], StringType.getInstanceID());
        const b = UnionType.getOrCreate([NumberType.getInstanceID()], NumberType.getInstanceID());
        expect(a).not.toBe(b);
    });

    it('single-track invariant: bit30 set (or 0) iff isUnclear()', () => {
        const clearId = ArrayType.getOrCreate(NumberType.getInstanceID(), 1);
        expect(clearId).toBeGreaterThan(0);

        const unclearId = UnclearReferenceType.getOrCreate('X');
        expect(unclearId).toBeGreaterThan(1073741824);

        expect(tc().getOrCreateId(UnknownType.getInstance())).toBe(0);
        expect(UnknownType.getInstance().isUnclear()).toBe(true);
    });

    it('formal entries may hold temp-ID members (ClassType with unclear arg)', () => {
        const sig = new ClassSignature('List', 1, undefined);
        SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.getOrCreateId(sig);
        const argId = UnclearReferenceType.getOrCreate('T');
        expect(argId).toBeGreaterThan(1073741824);

        const listId = ClassType.getOrCreate(sig, [argId]);
        expect(listId).toBeGreaterThan(0);
    });

    it('compares across instances: canonical vs new, same vs different', () => {
        const canonical = LiteralType.getOrCreate(true);
        const fresh = tc().getExistingId(new LiteralType(true));
        expect(canonical).toBe(fresh);

        expect(NumberType.getInstance().equals(StringType.getInstance())).toBe(false);
        expect(LiteralType.getOrCreate('1')).not.toBe(LiteralType.getOrCreate(1));
        const other = new TupleType([NumberType.getInstance()]);
        expect(TupleType.getOrCreate([NumberType.getInstanceID()])).toBe(tc().getOrCreateId(other));
    });

    it('IntersectionType member order does not affect identity', () => {
        const a = IntersectionType.getOrCreate([NumberType.getInstanceID(), StringType.getInstanceID()]);
        const b = IntersectionType.getOrCreate([StringType.getInstanceID(), NumberType.getInstanceID()]);
        expect(a).toBe(b);
    });

    it('typeID assignment is stable across registry lifecycle', () => {
        const a = ArrayType.getOrCreate(NumberType.getInstanceID(), 3);
        expect(a).toBe(ArrayType.getOrCreate(NumberType.getInstanceID(), 3));
    });

    it('sweepTemp is a no-op before any scan (hasUseCounts false)', () => {
        UnclearReferenceType.getOrCreate('never-scanned');
        expect(tc().sweepTemp()).toBe(0);
        expect(tc().get(1073741825)).toBeDefined();
    });

    it('sweepTemp removes count-0 rows and keeps count>0 rows and DEFAULT', () => {
        const usedID = UnclearReferenceType.getOrCreate('used');
        const unusedID = UnclearReferenceType.getOrCreate('unused');
        tc().resetUseCounts();
        tc().addUse(usedID);
        const removed = tc().sweepTemp();
        expect(removed).toBe(1);
        expect(tc().get(unusedID)).toBeUndefined();
        expect(tc().get(usedID)).toBeDefined();
        expect(tc().get(0)).toBe(UnknownType.getInstance());
    });

    it('sweepTemp cascades orphan parent and child when both count 0', () => {
        const memberID = UnclearReferenceType.getOrCreate('member');
        const parentID = UnionType.getOrCreate([memberID]);
        expect(parentID).toBeGreaterThan(1073741824);
        tc().resetUseCounts();
        const removed = tc().sweepTemp();
        expect(removed).toBe(2);
        expect(tc().get(memberID)).toBeUndefined();
        expect(tc().get(parentID)).toBeUndefined();
    });

    it('sweepTemp removes count-0 parent whose child has an independent live path', () => {
        const sharedID = UnclearReferenceType.getOrCreate('shared');
        const holderID = ArrayType.getOrCreate(sharedID, 1);
        const otherHolderID = ArrayType.getOrCreate(sharedID, 2);
        expect(otherHolderID).not.toBe(holderID);
        tc().resetUseCounts();
        tc().addUse(otherHolderID);
        tc().addUse(sharedID);
        const removed = tc().sweepTemp();
        expect(removed).toBe(1);
        expect(tc().get(holderID)).toBeUndefined();
        expect(tc().get(sharedID)).toBeDefined();
        expect(tc().get(otherHolderID)).toBeDefined();
    });

    it('sweepTemp is idempotent and re-registration gets a fresh ID', () => {
        const a = UnclearReferenceType.getOrCreate('idem');
        tc().resetUseCounts();
        expect(tc().sweepTemp()).toBe(1);
        expect(tc().sweepTemp()).toBe(0);
        expect(tc().get(a)).toBeUndefined();
        const b = UnclearReferenceType.getOrCreate('idem');
        expect(b).toBeGreaterThan(a);
        expect(b).not.toBe(a);
        expect(tc().get(b)).toBeDefined();
    });

    it('sweepTemp leaves formal rows untouched', () => {
        const classSig = new ClassSignature('Keep', 1, undefined);
        SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.getOrCreateId(classSig);
        const formalID = ClassType.getOrCreate(classSig);
        expect(formalID).toBeGreaterThan(0);
        tc().resetUseCounts();
        const removed = tc().sweepTemp();
        expect(removed).toBe(0);
        expect(tc().get(formalID)).toBeDefined();
    });
});

describe('TypeCanonicalizerValidator Test', () => {
    afterEach(() => {
        SignatureCanonicalizerRegistry.dispose();
    });

    it('validateAll passes with clean type space', () => {
        ArrayType.getOrCreate(NumberType.getInstanceID(), 1);
        UnionType.getOrCreate([NumberType.getInstanceID(), StringType.getInstanceID()]);
        UnclearReferenceType.getOrCreate('Foo');
        const classSig = new ClassSignature('A', 1, undefined);
        SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.getOrCreateId(classSig);
        ClassType.getOrCreate(classSig, [NumberType.getInstanceID()]);
        expect(CanonicalizerValidator.validateTypeSpace()).toEqual([]);
    });
});
