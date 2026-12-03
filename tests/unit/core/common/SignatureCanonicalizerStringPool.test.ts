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

import { beforeEach, describe, expect, it } from 'vitest';
import { Scene } from '../../../../src/Scene';
import { Local } from '../../../../src/core/base/Local';
import { GlobalRef } from '../../../../src/core/base/Ref';
import { UnknownType } from '../../../../src/core/base/Type';
import {
    ClassSignature,
    FieldSignature,
    FileSignature,
    LocalSignature,
    MethodSignature,
    MethodSubSignature,
    NamespaceSignature,
} from '../../../../src/core/model/ArkSignature';
import { ArrayBindingPatternParameter, MethodParameter, ObjectBindingPatternParameter } from '../../../../src/core/model/builder/ArkMethodBuilder';
import { ImportInfo } from '../../../../src/core/model/ArkImport';
import { ExportInfo } from '../../../../src/core/model/ArkExport';
import { ArkClass } from '../../../../src/core/model/ArkClass';
import { SignatureCanonicalizerRegistry } from '../../../../src/core/common/SignatureCanonicalizerRegistry';

describe('SignatureCanonicalizer StringPool Test', () => {
    beforeEach(() => {
        new Scene();
        SignatureCanonicalizerRegistry.getInstance();
    });

    it('interns the same content into a single pool entry', () => {
        const before = SignatureCanonicalizerRegistry.getStringPoolSize();
        const first = SignatureCanonicalizerRegistry.internString('repeated');
        const second = SignatureCanonicalizerRegistry.internString('repeated');
        expect(second).toBe(first);
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(before + 1);
    });

    it('keeps distinct content as distinct entries', () => {
        const before = SignatureCanonicalizerRegistry.getStringPoolSize();
        SignatureCanonicalizerRegistry.internString('alpha');
        SignatureCanonicalizerRegistry.internString('beta');
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(before + 2);
    });

    it('flattens concatenated strings without changing content', () => {
        const flat = SignatureCanonicalizerRegistry.internString('foo' + 'bar');
        expect(flat).toBe('foobar');
        expect(SignatureCanonicalizerRegistry.internString('foobar')).toBe(flat);
    });

    it('dispose clears the pool together with the registry', () => {
        SignatureCanonicalizerRegistry.internString('temporary');
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBeGreaterThan(0);
        SignatureCanonicalizerRegistry.dispose();
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(0);
    });

    it('Local constructor and setName route through the pool', () => {
        const local = new Local('localName');
        expect(local.getName()).toBe('localName');
        const afterConstructor = SignatureCanonicalizerRegistry.getStringPoolSize();
        local.setName('localName');
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(afterConstructor);
        local.setName('otherName');
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(afterConstructor + 1);
    });

    it('GlobalRef, MethodParameter and binding patterns route through the pool', () => {
        const before = SignatureCanonicalizerRegistry.getStringPoolSize();
        new GlobalRef('globalName');
        new GlobalRef('globalName');
        const parameter = new MethodParameter();
        parameter.setName('parameterName');
        parameter.setName('parameterName');
        const objectElement = new ObjectBindingPatternParameter();
        objectElement.setName('elementName');
        objectElement.setPropertyName('propertyName');
        const arrayElement = new ArrayBindingPatternParameter();
        arrayElement.setName('arrayName');
        arrayElement.setPropertyName('arrayProperty');
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(before + 6);
    });

    it('ImportInfo, ExportInfo and heritage names route through the pool', () => {
        const before = SignatureCanonicalizerRegistry.getStringPoolSize();
        const importInfo = new ImportInfo();
        importInfo.setImportClauseName('sharedName');
        importInfo.setImportFrom('importFromPath');
        importInfo.setNameBeforeAs('sharedBefore');
        expect(importInfo.getFrom()).toBe('importFromPath');

        const exportInfo = new ExportInfo.Builder()
            .exportClauseName('sharedName')
            .nameBeforeAs('sharedBefore')
            .exportFrom('exportFromPath')
            .build();
        expect(exportInfo.getExportClauseName()).toBe('sharedName');
        expect(exportInfo.getNameBeforeAs()).toBe('sharedBefore');
        expect(exportInfo.getFrom()).toBe('exportFromPath');

        const cls = new ArkClass();
        cls.addHeritageClassName('sharedName');
        cls.addHeritageClassName('BaseClass');
        cls.addHeritageClassNameWithInfo('Iface', { baseClass: null, isVirtual: false, access: 'public' });
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(before + 4);
    });

    it('signatures intern their name fields in constructors and setters', () => {
        const methodSig = MethodSignature.DEFAULT;
        const before = SignatureCanonicalizerRegistry.getStringPoolSize();
        new FileSignature('project', 'file.ts');
        new NamespaceSignature('namespace', 0);
        const classSig = new ClassSignature('className', 0);
        classSig.setClassName('renamedClass');
        new FieldSignature('fieldName', 0, UnknownType.getInstanceID());
        new MethodSubSignature('methodName', [], UnknownType.getInstanceID());
        new LocalSignature('localName', methodSig);
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(before + 8);
        const after = SignatureCanonicalizerRegistry.getStringPoolSize();
        new FileSignature('project', 'file.ts');
        new FieldSignature('fieldName', 0, UnknownType.getInstanceID());
        new MethodSubSignature('methodName', [], UnknownType.getInstanceID());
        new LocalSignature('localName', methodSig);
        expect(SignatureCanonicalizerRegistry.getStringPoolSize()).toBe(after);
    });
});
