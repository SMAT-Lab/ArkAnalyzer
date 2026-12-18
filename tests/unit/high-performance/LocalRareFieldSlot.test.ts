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
import { Local } from '../../../src';
import { NumberConstant } from '../../../src/core/base/Constant';

function hasOwn(target: object, key: string): boolean {
    return Object.prototype.hasOwnProperty.call(target, key);
}

describe('Local rare fields do not occupy constructor slots (non-functional perf)', () => {
    it('originalValue and constFlag are absent until assigned', () => {
        const local = new Local('rare');
        expect(hasOwn(local, 'originalValue')).toBe(false);
        expect(hasOwn(local, 'constFlag')).toBe(false);
        expect(local.getOriginalValue()).toBeNull();
        expect(local.getConstFlag()).toBe(false);

        const value = new NumberConstant('1');
        local.setOriginalValue(value);
        expect(hasOwn(local, 'originalValue')).toBe(true);
        expect(local.getOriginalValue()).toBe(value);

        local.setConstFlag(true);
        expect(hasOwn(local, 'constFlag')).toBe(true);
        expect(local.getConstFlag()).toBe(true);
    });
});
