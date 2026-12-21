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
import { Scene } from '../../../src/Scene';
import { ArkFile, Language } from '../../../src/core/model/ArkFile';
import { ArkClass } from '../../../src/core/model/ArkClass';
import { ModifierType } from '../../../src/core/model/ArkBaseModel';
import { ArkMethod } from '../../../src/core/model/ArkMethod';
import { FileSignature, ClassSignature, MethodSignature, MethodSubSignature } from '../../../src/core/model/ArkSignature';
import { UnknownType } from '../../../src/core/base/Type';
import { MethodParameter } from '../../../src/core/model/builder/ArkMethodBuilder';
import { CompactMap } from '../../../src/utils/HighPerfUtils/CompactMap';

function setupClass(scene: Scene, className: string, language: Language = Language.TYPESCRIPT): ArkClass {
    const arkFile = new ArkFile(language);
    arkFile.setScene(scene);
    const fileSig = new FileSignature('proj', `src/${className}.ts`);
    arkFile.setFileSignature(fileSig);
    const arkClass = new ArkClass(arkFile.getFileSigID());
    arkClass.setSignature(new ClassSignature(className, fileSig, null));
    return arkClass;
}

function makeSig(arkClass: ArkClass, name: string, paramCount: number = 0, isStatic: boolean = false): MethodSignature {
    const params: MethodParameter[] = [];
    for (let i = 0; i < paramCount; i++) {
        const p = new MethodParameter();
        p.setName(`p${i}`);
        p.setType(UnknownType.getInstance());
        params.push(p);
    }
    return new MethodSignature(arkClass.getClassSigID(), new MethodSubSignature(name, params, UnknownType.getInstance(), isStatic));
}

function indexIDs(index: Map<string, number[] | number> | undefined, name: string): number[] | undefined {
    const value = index?.get(name);
    if (value === undefined) {
        return undefined;
    }
    return Array.isArray(value) ? value : [value];
}

describe('methodNameIndex single-entry union storage', () => {
    it('single method name entry is stored directly as a number', () => {
        const scene = new Scene();
        const arkClass = setupClass(scene, 'IndexSingleHost');
        const method = new ArkMethod(arkClass.getClassSigID(), makeSig(arkClass, 'single'));
        arkClass.addMethod(method);

        const index = (arkClass as unknown as Record<string, unknown>).methodNameIndex as Map<string, number[] | number>;
        expect(index instanceof CompactMap).toBe(true);
        expect(index.get('single')).toBe(method.getMethodSigID());
        expect(indexIDs(arkClass.getMethodNameIndex(), 'single')).toEqual([method.getMethodSigID()]);
    });

    it('overloaded method name entries upgrade to an array', () => {
        const scene = new Scene();
        const arkClass = setupClass(scene, 'IndexOverloadHost', Language.CXX);
        const first = new ArkMethod(arkClass.getClassSigID(), makeSig(arkClass, 'overloaded'));
        const second = new ArkMethod(arkClass.getClassSigID(), makeSig(arkClass, 'overloaded', 1));
        arkClass.addMethod(first);
        arkClass.addMethod(second);

        const index = (arkClass as unknown as Record<string, unknown>).methodNameIndex as Map<string, number[] | number>;
        const value = index.get('overloaded');
        expect(Array.isArray(value)).toBe(true);
        expect(indexIDs(arkClass.getMethodNameIndex(), 'overloaded')).toEqual([first.getMethodSigID(), second.getMethodSigID()]);
    });

    it('single static method name entry is stored directly as a number', () => {
        const scene = new Scene();
        const arkClass = setupClass(scene, 'IndexStaticHost');
        const method = new ArkMethod(arkClass.getClassSigID(), makeSig(arkClass, 'staticSingle', 0, true));
        method.addModifier(ModifierType.STATIC);
        arkClass.addMethod(method);

        const index = (arkClass as unknown as Record<string, unknown>).staticMethodNameIndex as Map<string, number[] | number>;
        expect(index instanceof CompactMap).toBe(true);
        expect(index.get('staticSingle')).toBe(method.getMethodSigID());
        expect(indexIDs(arkClass.getStaticMethodNameIndex(), 'staticSingle')).toEqual([method.getMethodSigID()]);
    });
});
