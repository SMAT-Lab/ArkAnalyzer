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

import { afterAll, assert, beforeAll, describe, expect, it } from 'vitest';
import path from 'path';
import {
    ArrayType,
    ClassType,
    ClassSignature,
    FieldSignature,
    Local,
    MethodSubSignature,
    NumberType,
    Scene,
    SignatureCanonicalizerRegistry,
    StringType,
    UnknownType,
} from '../../src';
import { buildScene } from './common';

function tc() {
    return SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
}

function getMethodLocal(scene: Scene, methodName: string, localName: string): Local {
    const file = scene.getFiles().find(f => f.getName() === 'main.ts');
    const method = file?.getDefaultClass().getMethodWithName(methodName);
    const local = method?.getBody()?.getLocals().get(localName);
    assert.isDefined(local);
    return local as Local;
}

describe('TypeCanonicalizerIntegration', () => {
    let scene: Scene;

    beforeAll((): void => {
        scene = buildScene(path.join(__dirname, '../resources/typeCanonicalizerIntegration'));
    });

    afterAll((): void => {
        SignatureCanonicalizerRegistry.dispose();
    });

    describe('scene-level canonical sharing', () => {
        it('two methods declaring number[] locals share the canonical instance', () => {
            const a = getMethodLocal(scene, 'useArrayA', 'a');
            const b = getMethodLocal(scene, 'useArrayB', 'b');
            expect(a.getType()).toBeInstanceOf(ArrayType);
            expect(b.getType()).toBeInstanceOf(ArrayType);
            expect((a.getType() as ArrayType).getDimension()).toBe(1);
            expect((a.getType() as ArrayType).getBaseType()).toBe(NumberType.getInstance());
            expect(a.getType()).toBe(b.getType());
            expect(a.getTypeID()).toBe(b.getTypeID());
        });

        it('ClassType generic arguments share member instances', () => {
            const ca = getMethodLocal(scene, 'useGenericA', 'ca');
            const cb = getMethodLocal(scene, 'useGenericB', 'cb');
            expect(ca.getType()).toBeInstanceOf(ClassType);
            expect(cb.getType()).toBeInstanceOf(ClassType);
            expect(ca.getType()).toBe(cb.getType());
            expect(ca.getTypeID()).toBe(cb.getTypeID());
            expect((ca.getType() as ClassType).getRealGenericTypes()?.[0]).toBe(NumberType.getInstance());
        });

        it('different values do not collapse into one canonical instance', () => {
            const a = getMethodLocal(scene, 'useArrayA', 'a');
            const ca = getMethodLocal(scene, 'useGenericA', 'ca');
            const cc = getMethodLocal(scene, 'useGenericC', 'cc');
            expect(a.getType()).not.toBe(ca.getType());
            expect(ca.getType()).not.toBe(cc.getType());
            expect((cc.getType() as ClassType).getRealGenericTypes()?.[0]).toBe(StringType.getInstance());
        });
    });

    describe('setter registration points', () => {
        it('Local.setType with the same value does not grow the registry', () => {
            const a = getMethodLocal(scene, 'useArrayA', 'a');
            const sizeBefore = tc().size();
            const idBefore = a.getTypeID();
            a.setType(a.getType());
            expect(tc().size()).toBe(sizeBefore);
            expect(a.getTypeID()).toBe(idBefore);
        });

        it('FieldSignature.setType with the same value does not grow the registry', () => {
            const sig = new FieldSignature('f', new ClassSignature('X', 1, undefined), NumberType.getInstance());
            const sizeBefore = tc().size();
            sig.setType(NumberType.getInstance());
            expect(tc().size()).toBe(sizeBefore);
            expect(sig.getType()).toBe(NumberType.getInstance());
        });

        it('MethodSubSignature.setReturnType with the same value does not grow the registry', () => {
            const sub = new MethodSubSignature('m', [], NumberType.getInstance());
            const sizeBefore = tc().size();
            sub.setReturnType(NumberType.getInstance());
            expect(tc().size()).toBe(sizeBefore);
            expect(sub.getReturnType()).toBe(NumberType.getInstance());
        });

        it('Local.setType with a different value evolves the ID', () => {
            const b = getMethodLocal(scene, 'useArrayB', 'b');
            b.setType(StringType.getInstance());
            expect(b.getType()).toBe(StringType.getInstance());
            expect(b.getTypeID()).toBe(StringType.getInstanceID());
        });
    });

    describe('stale degradation', () => {
        it('resolving an unregistered ID degrades to UnknownType without crash', () => {
            const local = new Local('x', NumberType.getInstance());
            expect(local.getType()).toBe(NumberType.getInstance());
            local.setTypeID(99999);
            expect(local.getType()).toBe(UnknownType.getInstance());
        });

        it('stale IDs after dispose degrade to UnknownType', () => {
            const local = new Local('arr', ArrayType.getOrCreate(NumberType.getInstanceID(), 7));
            const idBefore = local.getTypeID();
            SignatureCanonicalizerRegistry.dispose();
            expect(tc().get(idBefore)).toBeUndefined();
            expect(local.getType()).toBe(UnknownType.getInstance());
        });
    });
});
