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
import { ArrayType, NumberType, StringType, UnclearReferenceType, UnionType, UnknownType } from '../../../src/core/base/Type';
import { JsonDeserializeError, deserializeType } from '../../../src/save/json/JsonDeserialization';
import { serializeType } from '../../../src/save/json/JsonSerialization';

function roundTrip(type: import('../../../src/core/base/Type').Type): unknown {
    return serializeType(deserializeType(serializeType(type)));
}

describe('JSON type deserialization', () => {
    it('round-trips primitives, arrays, unions and unclear references', () => {
        expect(roundTrip(NumberType.getInstance())).toEqual(serializeType(NumberType.getInstance()));
        expect(roundTrip(UnknownType.getInstance())).toEqual(serializeType(UnknownType.getInstance()));

        const arrayType = new ArrayType(NumberType.getInstance(), 1);
        expect(roundTrip(arrayType)).toEqual(serializeType(arrayType));

        const unionType = new UnionType([NumberType.getInstance(), StringType.getInstance()]);
        expect(roundTrip(unionType)).toEqual(serializeType(unionType));

        const unclearType = new UnclearReferenceType('Foo', [NumberType.getInstance()]);
        expect(roundTrip(unclearType)).toEqual(serializeType(unclearType));
    });

    it('rejects unsupported type kinds', () => {
        expect(() => deserializeType({ _: 'ClassType', kind: 'ClassType', text: 'Foo' } as never)).toThrow(JsonDeserializeError);
    });
});
