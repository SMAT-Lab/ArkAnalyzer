/*
 * Copyright (c) 2024-2025 Huawei Device Co., Ltd.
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

import { Value } from './Value';
import { ArkMethod } from '../model/ArkMethod';
import { IntersectionType, Type, UnclearVisited, UnionType, UnknownType, forEachHeldTypeID, internChild, resolveChild, typeIDArrayEquals } from './Type';
import { IRInference } from '../common/IRInference';
import { ArkBaseModel } from '../model/ArkBaseModel';
import { ModelUtils } from '../common/ModelUtils';
import { ArkClass } from '../model/ArkClass';
import { Local } from './Local';
import { TypeInference } from '../common/TypeInference';
import { hashCombineU32, hashString32 } from '../../utils/HashUtils';

/**
 * abstract type expr represents the type operations of types or values.
 * AbstractTypeExpr is different from AbstractExpr.
 * @category core/base/typeExpr
 * @extends Type
 * @example
 *  ```typescript
 *  let a = number;
 *  type A = typeof a;
 *  let b: keyof typeof a;
 *  ```
 */
export abstract class AbstractTypeExpr extends Type {
    constructor() {
        super();
    }

    abstract getUses(acc?: Value[]): Value[];

    abstract getType(): Type;

    abstract getTypeID(): number;

    public equals(other: Type): boolean {
        return this === other;
    }

    /**
     * 推导该类型表达式的类型，返回演进后的 Type（无演进时返回 this 自身）。
     * 演进经构造新值 + 持有点写回（非变异——身份字段不可后置变异）。
     */
    public inferType(arkMethod: ArkMethod): number {
        return this.getTypeID();
    }
}

/**
 * typeQuery type expr represents the get type of value with typeof.
 * @category core/base/typeExpr
 * @extends AbstractTypeExpr
 * @example
 ```typescript
 // opValue is a and type A is number
 let a = number;
 type A = typeof a;
 ```
 */

export class TypeQueryExpr extends AbstractTypeExpr {
    private opValue: Value | ArkBaseModel;
    private declaringKey: number;
    private genericTypeIDs?: number[];
    /** opValue 的类别化数值投影（构造期缓存，equals/hash 的身份分量；构造器经 recomputeIdentity 确定赋值）。 */
    private identityProjection!: number;

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        if (this.genericTypeIDs === undefined) {
            return;
        }
        for (const id of this.genericTypeIDs) {
            forEachHeldTypeID(id, fn);
        }
    }

    /**
     * @deprecated Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；成员已持 TypeID 的调用方请用 number[] 重载或 {@link getOrCreate}。
     */
    constructor(opValue: Value | ArkBaseModel, declaringKey: number, genericTypes?: Type[]);
    constructor(opValue: Value | ArkBaseModel, declaringKey: number, genericTypeIDs?: number[]);
    constructor(opValue: Value | ArkBaseModel, declaringKey: number, genericTypeArgs?: Type[] | number[]) {
        super();
        this.opValue = opValue;
        this.declaringKey = declaringKey;
        if (typeof genericTypeArgs?.[0] === 'number') {
            this.genericTypeIDs = [...(genericTypeArgs as number[])];
        } else {
            this.genericTypeIDs = (genericTypeArgs as Type[] | undefined)?.map(t => internChild(t));
        }
        this.recomputeIdentity();
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(opValue: Value | ArkBaseModel, declaringKey: number, genericTypeIDs?: number[]): number {
        const candidate = new TypeQueryExpr(opValue, declaringKey, genericTypeIDs);
        return internChild(candidate);
    }

    /**
     * 身份投影（1: Local / 2: 其他 Value 类型 / 3： model）：
     * 1：Local → declaringKey（构建上下文签名 hash）+ name；
     * 2：ArkClass/ArkMethod → 签名 hash；
     * 3：其他 Value → toString 哈希
     *（TypeQueryNode.exprName 语法上仅允许 EntityName——opValue 实际类别收敛为 Local/ArkInstanceFieldRef/model，toString 投影的误合并面趋零）。
     */
    private computeProjection(): number {
        if (this.opValue instanceof Local) {
            return hashCombineU32(hashCombineU32(1, this.declaringKey), hashString32(this.opValue.getName()));
        }
        if (this.opValue instanceof ArkClass) {
            return hashCombineU32(3, this.opValue.getSignature().getHashCode());
        }
        if (this.opValue instanceof ArkMethod) {
            return hashCombineU32(3, this.opValue.getSignature().getHashCode());
        }
        return hashCombineU32(2, hashString32(this.opValue.toString()));
    }

    /** 值语义身份：类别投影 + 泛型实参 ID 组合（覆盖基类默认种子）。 */
    private recomputeIdentity(): void {
        this.identityProjection = this.computeProjection();
        let h = hashCombineU32(this.hashCode, this.identityProjection);
        if (this.genericTypeIDs !== undefined) {
            h = hashCombineU32(h, this.genericTypeIDs.length);
            for (const id of this.genericTypeIDs) {
                h = hashCombineU32(h, id);
            }
        }
        this.hashCode = h;
    }

    /**
     * @deprecated 身份字段不可后置变异——演进经工厂构造新值（{@link getOrCreate}）+ 持有点写回；
     * 过渡期调用未迁移前内部同步重算投影与缓存 hash。
     */
    public setOpValue(opValue: Value | ArkBaseModel): void {
        this.opValue = opValue;
        this.recomputeIdentity();
    }

    public getOpValue(): Value | ArkBaseModel {
        return this.opValue;
    }

    /** @internal 构建上下文签名 hash（declaringKey 的透出，演进构造新实例时传回工厂）。 */
    public getDeclaringKey(): number {
        return this.declaringKey;
    }

    /** @deprecated 身份字段不可后置变异——构造参数传入。 */
    public setGenerateTypes(types: Type[]): void {
        this.genericTypeIDs = types.map(t => internChild(t));
        this.recomputeIdentity();
    }

    public getGenerateTypes(): Type[] | undefined {
        return this.genericTypeIDs?.map(id => resolveChild(id));
    }

    public getGenericTypeIDs(): number[] | undefined {
        return this.genericTypeIDs !== undefined ? [...this.genericTypeIDs] : undefined;
    }

    public isUnclearWithVisited(visited: UnclearVisited): boolean {
        if (visited.has(this)) {
            return false;
        }
        visited.add(this);
        if (this.getType().isUnclearWithVisited(visited)) {
            return true;
        }
        if (this.genericTypeIDs === undefined) {
            return false;
        }
        for (const id of this.genericTypeIDs) {
            if (id > 0 ? false : resolveChild(id).isUnclearWithVisited(visited)) {
                return true;
            }
        }
        return false;
    }

    /** @deprecated 身份字段不可后置变异——构造参数传入。 */
    public addGenericType(gType: Type): void {
        this.genericTypeIDs = [...(this.genericTypeIDs ?? []), internChild(gType)];
        this.recomputeIdentity();
    }

    public getUses(acc: Value[] = []): Value[] {
        const opValue = this.getOpValue();
        if (opValue instanceof ArkBaseModel) {
            return acc;
        }
        acc.push(opValue);
        opValue.getUses(acc);
        return acc;
    }

    public getType(): Type {
        return resolveChild(this.getTypeID());
    }

    public getTypeID(): number {
        const opValue = this.getOpValue();
        if (opValue instanceof ArkBaseModel) {
            return ModelUtils.parseArkBaseModel2Type(opValue) ?? UnknownType.getInstanceID();
        }
        return this.genericTypeIDs ? internChild(TypeInference.replaceTypeWithReal(opValue.getType(), this.getGenerateTypes())) : opValue.getTypeID();
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof TypeQueryExpr &&
            this.identityProjection === other.identityProjection &&
            typeIDArrayEquals(this.genericTypeIDs, other.genericTypeIDs)
        );
    }

    public getTypeString(): string {
        const opValue = this.getOpValue();
        const gTypes = this.getGenerateTypes();
        const genericStr = gTypes && gTypes.length > 0 ? `<${gTypes.join(',')}>` : '';
        if (opValue instanceof ArkClass || opValue instanceof ArkMethod) {
            return `typeof ${opValue.getSignature().toString()}${genericStr}`;
        } else if (opValue instanceof Local) {
            const type = TypeInference.replaceTypeWithReal(opValue.getType(), gTypes);
            return `typeof ${type.toString()}`;
        }
        return `typeof ${opValue.toString()}${genericStr}`;
    }

    public inferType(arkMethod: ArkMethod): number {
        return IRInference.inferTypeQueryExpr(this, arkMethod);
    }
}

/**
 * keyof type expr represents the type operator with keyof.
 * It should be an internal expr.
 * the final type should be transferred to union type, unless it cannot find out all types within the union type.
 * @category core/base/typeExpr
 * @extends AbstractTypeExpr
 * @example
 ```typescript
 // opType is {a: 1, b: 2} and type of A is KeyofTypeExpr, which can be transferred to union type {'a', 'b'}
 type A = keyof {a: 1, b: 2};

 // opType is number and type of B is KeyofTypeExpr, which can be transferred to union type "toString" | "toFixed" | "toExponential" | ...
 type B = keyof number;
 ```
 */
export class KeyofTypeExpr extends AbstractTypeExpr {
    private opTypeID: number;

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        forEachHeldTypeID(this.opTypeID, fn);
    }

    /**
     * @deprecated Type 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；已持 TypeID 的调用方请用 number 重载或 {@link getOrCreate}。
     */
    constructor(opType: Type);
    constructor(opTypeID: number);
    constructor(opTypeOrID: Type | number) {
        super();
        this.opTypeID = typeof opTypeOrID === 'number' ? opTypeOrID : internChild(opTypeOrID);
        this.recomputeHashCode();
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(opTypeID: number): number {
        const candidate = new KeyofTypeExpr(opTypeID);
        return internChild(candidate);
    }

    public getOpType(): Type {
        return resolveChild(this.opTypeID);
    }

    public getOpTypeID(): number {
        return this.opTypeID;
    }

    /**
     * @deprecated 身份字段不可后置变异——演进经工厂构造新值（{@link getOrCreate}）+ 持有点写回；
     * 过渡期（core/cpp 推导链调用未迁移前）内部同步重算缓存 hash，保证 hash-字段一致。
     */
    public setOpType(opType: Type): void {
        this.opTypeID = internChild(opType);
        this.recomputeHashCode();
    }

    /** 值语义身份（覆盖基类实例身份）：同 opTypeID 的 Keyof 判等。 */
    private recomputeHashCode(): void {
        this.hashCode = hashCombineU32(hashString32('KeyofTypeExpr'), this.opTypeID);
    }

    /** @internal */
    public equals(other: Type): boolean {
        return other instanceof KeyofTypeExpr && this.opTypeID === other.opTypeID;
    }

    public isUnclearWithVisited(visited: UnclearVisited): boolean {
        if (visited.has(this)) {
            return false;
        }
        visited.add(this);
        return this.opTypeID > 0 ? false : resolveChild(this.opTypeID).isUnclearWithVisited(visited);
    }

    public getUses(acc: Value[] = []): Value[] {
        const opType = this.getOpType();
        if (opType instanceof TypeQueryExpr) {
            opType.getUses(acc);
        }
        return acc;
    }

    public getType(): Type {
        return this;
    }

    public getTypeID(): number {
        return internChild(this.getType());
    }

    public getTypeString(): string {
        const opType = this.getOpType();
        if (opType instanceof UnionType || opType instanceof IntersectionType) {
            return `keyof (${opType.toString()})`;
        }
        return `keyof ${opType.toString()}`;
    }

    public inferType(arkMethod: ArkMethod): number {
        const newTypeID = IRInference.inferKeyofTypeExpr(this, arkMethod);
        if (newTypeID === null) {
            return this.getTypeID();
        }
        return newTypeID;
    }
}
