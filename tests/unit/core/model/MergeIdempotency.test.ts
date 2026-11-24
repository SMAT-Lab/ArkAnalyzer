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

import { beforeAll, describe, expect, it } from 'vitest';
import path from 'path';
import { buildScene } from '../../common';
import { ArkClass, ArkFile, Scene } from '../../../../src';
import { SdkUtils } from '../../../../src/core/common/SdkUtils';
import { ArkErrorCode } from '../../../../src/core/common/ArkError';
import { buildArkFileSignaturesFromFile } from '../../../../src/core/model/builder/ArkFileBuilder';

function declareSignatureCount(cls: ArkClass, methodName: string): number {
    return cls.getMethodWithName(methodName)?.getDeclareSignatures()?.length ?? 0;
}

function declarePositionCount(cls: ArkClass, methodName: string): number {
    return cls.getMethodWithName(methodName)?.getDeclareOriginFullPositions()?.length ?? 0;
}

function expectMethodValid(cls: ArkClass, methodName: string): void {
    expect(cls.getMethodWithName(methodName)!.validate().errCode).toBe(ArkErrorCode.OK);
}

describe('model merge idempotency', () => {
    let file: ArkFile;

    beforeAll(() => {
        const scene: Scene = buildScene(path.join(__dirname, '../../../resources/model/merge'), false);
        file = scene.getFiles().find(item => item.getName() === 'MergeIdempotency.ts')!;
    });

    it('copy members from a class to itself is a no-op', () => {
        const cls = file.getClassWithName('TopSource')!;
        const signaturesBefore = declareSignatureCount(cls, 'foo');

        SdkUtils.copyMembers(cls, cls);
        SdkUtils.copyMembers(cls, cls);

        expect(declareSignatureCount(cls, 'foo')).toBe(signaturesBefore);
        expect(declarePositionCount(cls, 'foo')).toBe(signaturesBefore);
        expectMethodValid(cls, 'foo');
    });

    it('repeated copy members between two classes does not duplicate signatures', () => {
        const source = file.getClassWithName('TopSource')!;
        const target = file.getClassWithName('TopTarget')!;

        SdkUtils.copyMembers(source, target);
        SdkUtils.copyMembers(source, target);

        expect(declareSignatureCount(target, 'foo')).toBe(1);
        expect(declarePositionCount(target, 'foo')).toBe(1);
        expectMethodValid(target, 'foo');
    });

    it('merging a same-name signature from another class keeps both declarations', () => {
        const source = file.getClassWithName('TopSameA')!;
        const target = file.getClassWithName('TopSameB')!;

        SdkUtils.copyMembers(source, target);

        expect(declareSignatureCount(target, 'same')).toBe(2);
        expect(declarePositionCount(target, 'same')).toBe(2);
        expectMethodValid(target, 'same');
    });

    it('merging a different overload keeps signatures and positions aligned', () => {
        const source = file.getClassWithName('OverSource')!;
        const target = file.getClassWithName('OverTarget')!;

        SdkUtils.copyMembers(source, target);

        expect(declareSignatureCount(target, 'over')).toBe(2);
        expect(declarePositionCount(target, 'over')).toBe(2);
        expectMethodValid(target, 'over');
    });

    it('re-adding the same namespace or class is a no-op', () => {
        const namespace = file.getNamespaceWithName('MergeNs')!;
        const inner = namespace.getClassWithName('Inner')!;
        const nested = namespace.getNamespaceWithName('NestedNs')!;
        const deep = nested.getClassWithName('Deep')!;
        const innerBefore = declareSignatureCount(inner, 'innerFoo');
        const deepBefore = declareSignatureCount(deep, 'deepFoo');

        file.addNamespace(namespace);
        namespace.addNamespace(namespace);
        namespace.addNamespace(nested);
        namespace.addArkClass(inner);

        expect(declareSignatureCount(inner, 'innerFoo')).toBe(innerBefore);
        expect(declareSignatureCount(deep, 'deepFoo')).toBe(deepBefore);
        expectMethodValid(inner, 'innerFoo');
        expectMethodValid(deep, 'deepFoo');
    });

    it('re-adding the same top-level class is a no-op', () => {
        const cls = file.getClassWithName('TopSource')!;
        const signaturesBefore = declareSignatureCount(cls, 'foo');

        file.addArkClass(cls);

        expect(declareSignatureCount(cls, 'foo')).toBe(signaturesBefore);
        expectMethodValid(cls, 'foo');
    });

    it('rebuilding signatures for the same class does not duplicate signatures', () => {
        const cls = file.getClassWithName('RebuildSame')!;

        buildArkFileSignaturesFromFile(file);

        expect(declareSignatureCount(cls, 'rebuild')).toBe(1);
        expect(declarePositionCount(cls, 'rebuild')).toBe(1);
        expectMethodValid(cls, 'rebuild');
    });
});
