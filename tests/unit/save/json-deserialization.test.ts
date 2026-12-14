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
import '../../../src';
import { ArrayType, NumberType, StringType, UnclearReferenceType, UnionType, UnknownType } from '../../../src/core/base/Type';
import { JsonDeserializeError, deserializeMethodBody, deserializeType } from '../../../src/save/json/JsonDeserialization';
import { serializeMethodBody, serializeType } from '../../../src/save/json/JsonSerialization';
import { ArkBody } from '../../../src/core/model/ArkBody';
import { ArkAssignStmt, ArkReturnVoidStmt } from '../../../src/core/base/Stmt';
import { Constant } from '../../../src/core/base/Constant';
import { Local } from '../../../src/core/base/Local';
import { BasicBlock } from '../../../src/core/graph/BasicBlock';
import { Cfg } from '../../../src/core/graph/Cfg';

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

    it('round-trips a body with locals, assignments and a void return', () => {
        const x = new Local('x', NumberType.getInstance());
        const y = new Local('y', NumberType.getInstance());
        const block = new BasicBlock(0);
        block.addStmt(new ArkAssignStmt(x, new Constant('1', NumberType.getInstance())));
        block.addStmt(new ArkAssignStmt(y, x));
        block.addStmt(new ArkReturnVoidStmt());
        const cfg = new Cfg();
        cfg.addBlock(block);
        cfg.setStartingStmt(block.getStmts()[0]);
        const body = new ArkBody(new Set([x, y]), cfg);

        const first = serializeMethodBody(body);
        const restored = deserializeMethodBody(first);
        const second = serializeMethodBody(restored);
        expect(second).toEqual(first);
        expect(restored.getLocals().size).toBe(2);
        expect(restored.getCfg().getBlocks().size).toBe(1);
    });

    it('rejects unsupported type kinds', () => {
        expect(() => deserializeType({ _: 'ClassType', kind: 'ClassType', text: 'Foo' } as never)).toThrow(JsonDeserializeError);
    });
});
