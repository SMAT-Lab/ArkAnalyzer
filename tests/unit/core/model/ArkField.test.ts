/*
 * Copyright (c) 2024 Huawei Device Co., Ltd.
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

import { assert, describe, expect, it } from 'vitest';
import { ArkField } from '../../../../src/core/model/ArkField';
import { Decorator } from '../../../../src/core/base/Decorator';
import { ModifierType } from '../../../../src/core/model/ArkBaseModel';
import { FullPosition, LineColPosition } from '../../../../src/core/base/Position';
import { buildScene } from '../../common';
import path from 'path';
import { CompactSet } from '../../../../src/utils/HighPerfUtils/CompactSet';

describe('ArkField Test', () => {
    it('test getDecorators', async () => {
        let field = new ArkField();
        field.addDecorator(new Decorator('State'));
        field.addDecorator(new Decorator('Link'));
        field.addModifier(ModifierType.STATIC);
        field.addModifier(ModifierType.PUBLIC);
        field.removeModifier(ModifierType.PUBLIC);
        field.removeDecorator('Link');
        expect(field.getModifiers()).eq(ModifierType.STATIC);
        expect(field.getDecorators().length).eq(1);
        expect((field as unknown as Record<string, unknown>).decorators).toBeInstanceOf(CompactSet);
        expect(field.getDecorators()[0]?.getKind()).eq('State');
    });

    it('adopts a CompactSet without copying', () => {
        const field = new ArkField();
        const compact = new CompactSet<Decorator>();
        compact.add(new Decorator('State'));

        field.setDecorators(compact);
        expect((field as unknown as Record<string, unknown>).decorators).toBe(compact);
        expect(field.getDecorators()[0]?.getKind()).eq('State');
    });

    it('keeps native Set input as a copying compatibility path', () => {
        const field = new ArkField();
        const source = new Set<Decorator>([new Decorator('State')]);

        field.setDecorators(source);
        expect((field as unknown as Record<string, unknown>).decorators).not.toBe(source);
        expect(field.getDecorators()[0]?.getKind()).eq('State');
    });
});

describe('ArkField Source Code and Position Test', () => {
    const scene = buildScene(path.join(__dirname, '../../../resources/model/method'));
    const arkFile = scene.getFiles().find(file => file.getName() === 'method.ts');
    const globalTestClass = arkFile?.getClassWithName('GlobalTest');

    it('test getOriginFullPosition for f field', async () => {
        const field = globalTestClass?.getFieldWithName('f');
        assert.isDefined(field);

        const position = field!.getOriginFullPosition();
        assert.isDefined(position);
        expect(position!.getFirstLine()).eq(213);
        expect(position!.getFirstCol()).eq(5);
        expect(position!.getLastLine()).eq(215);
        expect(position!.getLastCol()).eq(7);
    });

    it('test getCode for f field', async () => {
        const field = globalTestClass?.getFieldWithName('f');
        assert.isDefined(field);

        const expectedCode = `f = (): void => {
        console.log(GLOBAL_NUM);
    };`;
        expect(field!.getCode().replace(/\r\n/g, '\n')).eq(expectedCode);
    });

    it('test getOriginFullPosition for goo field', async () => {
        const field = globalTestClass?.getStaticFieldWithName('a');
        assert.isNull(field);
    });
});

describe('ArkField packed origin position', () => {
    it('returns DEFAULT when no position is set', () => {
        const field = new ArkField();
        expect(field.getOriginFullPosition()).toBe(FullPosition.DEFAULT);
        expect(field.getOriginPosition()).toBe(LineColPosition.DEFAULT);
        expect(field.getStartPositionPacked()).toBeUndefined();
        expect(field.getEndPositionPacked()).toBeUndefined();
    });

    it('round-trips setOriginFullPosition', () => {
        const field = new ArkField();
        const expected = new FullPosition(3, 4, 5, 6);
        field.setOriginFullPosition(expected);
        const position = field.getOriginFullPosition();
        expect(position.getFirstLine()).toBe(3);
        expect(position.getFirstCol()).toBe(4);
        expect(position.getLastLine()).toBe(5);
        expect(position.getLastCol()).toBe(6);
        expect(field.getStartPositionPacked()).toBe(expected.getFirstPacked());
        expect(field.getEndPositionPacked()).toBe(expected.getLastPacked());
    });

    it('setOriginPosition points first and last at the same coordinate', () => {
        const field = new ArkField();
        field.setOriginPosition(new LineColPosition(7, 8));
        const position = field.getOriginFullPosition();
        expect(position.getFirstLine()).toBe(7);
        expect(position.getFirstCol()).toBe(8);
        expect(position.getLastLine()).toBe(7);
        expect(position.getLastCol()).toBe(8);
        expect(field.getOriginPosition().getLineNo()).toBe(7);
        expect(field.getOriginPosition().getColNo()).toBe(8);
    });
});
