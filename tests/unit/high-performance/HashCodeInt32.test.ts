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
import {
    AliasClassSignature,
    ClassSignature,
    FieldSignature,
    FileSignature,
    MethodSignature,
    MethodSubSignature,
    NamespaceSignature,
} from '../../../src/core/model/ArkSignature';
import {
    ArrayType,
    GenericType,
    IntersectionType,
    LiteralType,
    NumberType,
    StringType,
    TupleType,
    UnclearReferenceType,
    UnionType,
    UnknownType,
} from '../../../src/core/base/Type';
import { KeyofTypeExpr, TypeQueryExpr } from '../../../src/core/base/TypeExpr';
import { Local } from '../../../src/core/base/Local';
import { SignatureCanonicalizerRegistry } from '../../../src/core/common/SignatureCanonicalizerRegistry';
import { hashCombineOptionalString, hashCombineU32, hashString32 } from '../../../src/utils/HashUtils';

function expectInt32(hash: number): void {
    expect(Number.isInteger(hash)).toBe(true);
    expect(hash).toBe(hash | 0);
}

function findNegative<T extends { getHashCode(): number }>(label: string, make: (i: number) => T): T {
    for (let i = 0; i < 1000; i++) {
        const candidate = make(i);
        if (candidate.getHashCode() < 0) {
            return candidate;
        }
    }
    throw new Error(`${label}: no negative hash candidate found in 1000 tries`);
}

describe('hash code int32 storage (non-functional perf)', () => {
    afterEach(() => {
        SignatureCanonicalizerRegistry.dispose();
    });

    it('hash functions keep hash codes in int32 SMI range', () => {
        let negativeStringHash: number | undefined;
        let negativeStringInput: string | undefined;
        for (let i = 0; i < 1000; i++) {
            const input = `hash-int32-${i}`;
            const hash = hashString32(input);
            expectInt32(hash);
            expect(hashString32(input)).toBe(hash);
            if (hash < 0) {
                negativeStringHash = hash;
                negativeStringInput = input;
                break;
            }
        }
        expect(negativeStringHash).toBeDefined();
        expect(hashString32(negativeStringInput!)).toBe(negativeStringHash);

        let negativeCombine: number | undefined;
        for (let i = 0; i < 1000; i++) {
            const combined = hashCombineU32(negativeStringHash!, i - 500);
            expectInt32(combined);
            if (combined < 0) {
                negativeCombine = combined;
                break;
            }
        }
        expect(negativeCombine).toBeDefined();

        let negativeOptional: number | undefined;
        for (let i = 0; i < 1000; i++) {
            const optional = hashCombineOptionalString(i, 'hash-int32-value');
            expectInt32(optional);
            if (optional < 0) {
                negativeOptional = optional;
                break;
            }
        }
        expect(negativeOptional).toBeDefined();
    });

    it('signature cached hash codes are stored as int32 (SMI range) and remain consistent', () => {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        const fileSig = new FileSignature('proj', 'src/hash-int32.ts');
        reg.fileSigCanonicalizer.getOrCreateId(fileSig);
        const nsSig = new NamespaceSignature('ns', fileSig, null);
        const classSig = new ClassSignature('HashInt32Host', fileSig, null);
        const classSigID = reg.classSigCanonicalizer.getOrCreateId(classSig);
        const aliasClassSig = new AliasClassSignature('AliasHashInt32Host', classSig);
        const fieldSig = new FieldSignature('field', classSigID, UnknownType.getInstanceID(), false);
        const methodSig = new MethodSignature(classSigID, new MethodSubSignature('method', [], UnknownType.getInstance(), false));

        const signatures = [fileSig, nsSig, classSig, aliasClassSig, fieldSig, methodSig];
        for (const sig of signatures) {
            expectInt32(sig.getHashCode());
        }

        const negFile = findNegative('FileSignature', i => new FileSignature(`proj-${i}`, 'src/hash-int32.ts'));
        const negNs = findNegative('NamespaceSignature', i => new NamespaceSignature(`ns-${i}`, fileSig, null));
        const negClass = findNegative('ClassSignature', i => new ClassSignature(`HashInt32Host-${i}`, fileSig, null));
        const negAlias = findNegative('AliasClassSignature', i => new AliasClassSignature(`AliasHashInt32Host-${i}`, classSig));
        const negField = findNegative('FieldSignature', i => new FieldSignature(`field-${i}`, classSigID, UnknownType.getInstanceID(), false));
        const negMethod = findNegative(
            'MethodSignature',
            i => new MethodSignature(classSigID, new MethodSubSignature(`method-${i}`, [], UnknownType.getInstance(), false))
        );
        for (const sig of [negFile, negNs, negClass, negAlias, negField, negMethod]) {
            expect(sig.getHashCode()).toBeLessThan(0);
            expectInt32(sig.getHashCode());
        }
        const negClass2 = new ClassSignature(negClass.getClassName(), fileSig, null);
        expect(negClass2.getHashCode()).toBe(negClass.getHashCode());
        expect(reg.classSigCanonicalizer.getOrCreateId(negClass2)).toBe(reg.classSigCanonicalizer.getOrCreateId(negClass));
    });

    it('cached type hashes are stored as int32 (SMI range)', () => {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const ids = [
            NumberType.getInstanceID(),
            StringType.getInstanceID(),
            UnknownType.getInstanceID(),
            LiteralType.getOrCreate('literal-hash'),
            ArrayType.getOrCreate(NumberType.getInstanceID(), 1),
            UnionType.getOrCreate([NumberType.getInstanceID(), StringType.getInstanceID()]),
            IntersectionType.getOrCreate([NumberType.getInstanceID(), StringType.getInstanceID()]),
            TupleType.getOrCreate([NumberType.getInstanceID(), StringType.getInstanceID()]),
            UnclearReferenceType.getOrCreate('HashType'),
            GenericType.getOrCreate('T', undefined, undefined, 1),
            KeyofTypeExpr.getOrCreate(NumberType.getInstanceID()),
            TypeQueryExpr.getOrCreate(new Local('hashLocal', UnknownType.getInstance()), 123456),
        ];
        for (const id of ids) {
            expectInt32(tc.get(id)!.getHashCode());
        }
    });
});
