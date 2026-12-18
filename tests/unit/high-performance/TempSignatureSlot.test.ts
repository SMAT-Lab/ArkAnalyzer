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
import { ClassSignature, FieldSignature, MethodSignature, MethodSubSignature } from '../../../src/core/model/ArkSignature';
import { UnknownType } from '../../../src/core/base/Type';
import { SignatureCanonicalizerRegistry } from '../../../src/core/common/SignatureCanonicalizerRegistry';
import { TempSignatureCanonicalizer } from '../../../src/core/common/TempSignatureCanonicalizer';
import { createObjectIdentitySlot } from '../../../src/utils/Canonicalizer';

interface SlotSig {
    name: string;
    canonicalizerSlot?: number;
}

interface PlainSig {
    name: string;
}

describe('TempSignature declaration slot', () => {
    afterEach(() => {
        SignatureCanonicalizerRegistry.dispose();
    });

    it('signature classes declare canonicalizerSlot in constructor', () => {
        const classSig = new ClassSignature('SlotClass', 0);
        const fieldSig = new FieldSignature('slotField', 0, UnknownType.getInstanceID(), false);
        const methodSig = new MethodSignature(0, new MethodSubSignature('slotMethod', [], UnknownType.getInstanceID(), false));

        for (const sig of [classSig, fieldSig, methodSig]) {
            expect(Object.prototype.hasOwnProperty.call(sig, 'canonicalizerSlot')).toBe(true);
            expect(sig.canonicalizerSlot).toBeUndefined();
        }
    });

    it('registry temp canonicalizers use slots without Symbol tagging', () => {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        const classSig = new ClassSignature('TempSlotClass', 1, undefined);
        const fieldSig = new FieldSignature('tempSlotField', 1, UnknownType.getInstanceID(), false);
        const methodSig = new MethodSignature(1, new MethodSubSignature('tempSlotMethod', [], UnknownType.getInstanceID(), false));

        const checkSlot = <T extends { canonicalizerSlot?: number }>(sig: T, canonicalizer: TempSignatureCanonicalizer<T>): void => {
            const id = canonicalizer.register(sig);
            expect(id).toBeGreaterThanOrEqual(0);
            expect(Object.getOwnPropertySymbols(sig)).toEqual([]);
            expect(sig.canonicalizerSlot).toBeDefined();
            expect(canonicalizer.getExistingTempId(sig)).toBe(id);
            expect(canonicalizer.get(id)).toBe(sig);
        };
        checkSlot(classSig, reg.tempClassSigCanonicalizer);
        checkSlot(fieldSig, reg.tempFieldSigCanonicalizer);
        checkSlot(methodSig, reg.tempMethodSigCanonicalizer);
    });

    it('retire keeps slot value, clear invalidates epoch, re-register writes new slot', () => {
        const canonicalizer = new TempSignatureCanonicalizer<SlotSig>(createObjectIdentitySlot<SlotSig>());
        const sig: SlotSig = { name: 'slot', canonicalizerSlot: undefined };
        const id = canonicalizer.register(sig);
        expect(Object.getOwnPropertySymbols(sig)).toEqual([]);
        expect(sig.canonicalizerSlot).toBeDefined();

        canonicalizer.retire(id);
        expect(canonicalizer.get(id)).toBeUndefined();
        expect(canonicalizer.getExistingTempId(sig)).toBe(id);
        expect(sig.canonicalizerSlot).toBeDefined();

        canonicalizer.clear();
        expect(canonicalizer.getExistingTempId(sig)).toBe(-1);
        const newId = canonicalizer.register(sig);
        expect(newId).toBe(0);
        expect(canonicalizer.getExistingTempId(sig)).toBe(newId);
        expect(canonicalizer.get(newId)).toBe(sig);
    });

    it('falls back to Symbol when no slot is provided', () => {
        const canonicalizer = new TempSignatureCanonicalizer<PlainSig>();
        const sig: PlainSig = { name: 'plain' };
        const id = canonicalizer.register(sig);
        expect(id).toBe(0);
        expect(Object.getOwnPropertySymbols(sig).length).toBeGreaterThan(0);
        expect(canonicalizer.getExistingTempId(sig)).toBe(id);
        canonicalizer.clear();
        expect(canonicalizer.getExistingTempId(sig)).toBe(-1);
    });
});
