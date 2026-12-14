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

import {
    AnyType,
    ArrayType,
    BigIntType,
    BooleanType,
    getExistingID,
    internChild,
    NeverType,
    NullType,
    NumberType,
    resolveChild,
    StringType,
    Type,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    VoidType,
} from '../../core/base/Type';
import { TypeDto } from './JsonDto';

export class JsonDeserializeError extends Error {
    constructor(message: string) {
        super(message);
        this.name = 'JsonDeserializeError';
    }
}

function internType(type: Type): number {
    return getExistingID(type) ?? internChild(type);
}

export function deserializeType(dto: TypeDto): Type {
    switch (dto._) {
        case 'AnyType':
            return AnyType.getInstance();
        case 'UnknownType':
            return UnknownType.getInstance();
        case 'VoidType':
            return VoidType.getInstance();
        case 'NeverType':
            return NeverType.getInstance();
        case 'BooleanType':
            return BooleanType.getInstance();
        case 'NumberType':
            return NumberType.getInstance();
        case 'BigIntType':
            return BigIntType.getInstance();
        case 'StringType':
            return StringType.getInstance();
        case 'NullType':
            return NullType.getInstance();
        case 'UndefinedType':
            return UndefinedType.getInstance();
        case 'ArrayType': {
            const baseTypeId = internType(deserializeType(dto.elementType));
            return resolveChild(ArrayType.getOrCreate(baseTypeId, dto.dimensions));
        }
        case 'UnionType': {
            const typeIds = dto.types.map(member => internType(deserializeType(member)));
            return resolveChild(UnionType.getOrCreate(typeIds));
        }
        case 'UnclearReferenceType': {
            const genericIds = dto.typeParameters?.map(member => internType(deserializeType(member)));
            return resolveChild(UnclearReferenceType.getOrCreate(dto.name, genericIds));
        }
        default:
            throw new JsonDeserializeError(`unsupported type dto ${dto._ ?? dto.kind}`);
    }
}
