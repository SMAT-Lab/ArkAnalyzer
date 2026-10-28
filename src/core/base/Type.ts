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

import { AliasTypeSignature, ClassSignature, FieldSignature, MethodSignature, NamespaceSignature } from '../model/ArkSignature';
import { ArkExport, ExportType } from '../model/ArkExport';
import { MODIFIER_TYPE_MASK, ModifierType } from '../model/ArkBaseModel';
import {
    ANY_KEYWORD,
    BIGINT_KEYWORD,
    BOOLEAN_KEYWORD,
    NEVER_KEYWORD,
    NULL_KEYWORD,
    NUMBER_KEYWORD,
    PROMISE,
    STRING_KEYWORD,
    UNDEFINED_KEYWORD,
    UNKNOWN_KEYWORD,
    VOID_KEYWORD,
} from '../common/TSConst';
import { Local } from './Local';
import { Constant } from './Constant';
import { SignatureCanonicalizerRegistry } from '../common/SignatureCanonicalizerRegistry';
import { hashCombineOptionalU32, hashCombineU32, hashString32 } from '../../utils/HashUtils';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'Type');

/**
 * @category core/base/type
 */
/**
 * @internal Minimal visited-set for the isUnclearWithVisited recursion. The former
 * per-call `new Set<Type>()` allocated on every isUnclear() - tens of millions of
 * times per build (the preInfer frame alone attributed 3.6GB of it). Recursion depth
 * is a handful of types, so a cursor-reset array segment with linear scan is both
 * allocation-free and faster than hashing; base/top keeps nested isUnclear() calls
 * (should any appear) from disturbing an in-flight segment.
 */
export interface UnclearVisited {
    has(type: Type): boolean;
    add(type: Type): void;
}

export class ArrayUnclearVisited implements UnclearVisited {
    private readonly items: Type[] = [];
    private base = 0;
    private top = 0;

    public enter(): number {
        const prev = this.base;
        this.base = this.top;
        return prev;
    }

    public has(type: Type): boolean {
        for (let i = this.base; i < this.top; i++) {
            if (this.items[i] === type) {
                return true;
            }
        }
        return false;
    }

    public add(type: Type): void {
        this.items[this.top++] = type;
    }

    public leave(prevBase: number): void {
        const nullType = null as unknown as Type;
        for (let i = this.base; i < this.top; i++) {
            this.items[i] = nullType;
        }
        this.top = this.base;
        this.base = prevBase;
    }
}

const unclearVisited = new ArrayUnclearVisited();

function typeArrayHashCode(seed: number, types: Type[]): number {
    let h = hashCombineU32(seed, types.length);
    for (let i = 0; i < types.length; i++) {
        h = hashCombineU32(h, types[i].getHashCode());
    }
    return h;
}

function typeArrayEquals(a: Type[], b: Type[]): boolean {
    if (a === b) {
        return true;
    }
    if (a.length !== b.length) {
        return false;
    }
    for (let i = 0; i < a.length; i++) {
        if (!a[i].equals(b[i])) {
            return false;
        }
    }
    return true;
}

export abstract class Type {
    /** True if this type can contain other types and thus participate in cycles */
    protected canParticipateInCycle(): boolean {
        return false;
    }

    /**
     * Returns a short display name for this type when used as a cycle back-reference.
     * Override in named types (AliasType, ClassType, GenericType, UnclearReferenceType)
     * to return the type name; default returns UNKNOWN_KEYWORD for anonymous types.
     */
    protected getDisplayNameForCycle(): string {
        return UNKNOWN_KEYWORD;
    }

    toString(): string {
        return this.toStringWithVisited(new Set<Type>());
    }

    /**
     * Converts type to string with cycle detection. Use when recursing into child types.
     * Only container types are tracked in visited. We add on enter and remove on leave
     * so that the same type in different branches (e.g. UnionType(A|B) where both use
     * NumberType) is not falsely detected as a cycle.
     * When a cycle is detected, returns the type's display name (e.g. A for AliasType)
     * instead of a generic placeholder.
     * @internal Package-internal use only. Prefer toString() for public API.
     * @param visited Set of container types in the recursion path; omitted or undefined uses a new empty set (same root semantics as {@link toString}).
     */
    public toStringWithVisited(visited: Set<Type> = new Set<Type>()): string {
        if (this.canParticipateInCycle() && visited.has(this)) {
            return this.getDisplayNameForCycle();
        }
        if (this.canParticipateInCycle()) {
            visited.add(this);
        }
        try {
            return this.getTypeString(visited);
        } finally {
            if (this.canParticipateInCycle()) {
                visited.delete(this);
            }
        }
    }

    protected abstract getTypeString(visited?: Set<Type>): string;

    public isUnclear(): boolean {
        const prevBase = unclearVisited.enter();
        try {
            return this.isUnclearWithVisited(unclearVisited);
        } finally {
            unclearVisited.leave(prevBase);
        }
    }

    /** @internal */
    public abstract isUnclearWithVisited(visited: UnclearVisited): boolean;

    /** 构造期缓存的 32 位 hash。默认种子 = 类名；值语义类别（12 类/LiteralType）在构造函数中覆写为身份字段组合。 */
    protected hashCode: number = hashString32(this.constructor.name);

    /**
     * @internal 值语义结构判等，供 TypeCanonicalizer 查表时的 hash 碰撞终审使用（Canonicalizable 契约）。
     * 面向使用者的值判等请用 {@link isSameWith}。
     *
     * 基类承担严格同类守卫（this.constructor === other.constructor——多态语义，运行时解析到实例真实类）。
     * 子类覆写 equals 时使用 super.equals 早退，再做子类自身身份字段比较，新增子类时父类 equals 可做到零改动。
     */
    public equals(other: Type): boolean {
        return this === other || this.constructor === other.constructor;
    }

    /** @internal 32 位 hash（Canonicalizable 契约：判等的两者 hash 必相等），供 TypeCanonicalizer 查表。 */
    public getHashCode(): number {
        return this.hashCode;
    }

    /** 公共值判等：任意两个 Type 实例（canonical/new/cpp 子类）可直接比较。 */
    public isSameWith(other: Type): boolean {
        return this === other || (this.getHashCode() === other.getHashCode() && this.equals(other));
    }
}

/**
 * any type
 * @category core/base/type
 */
export class AnyType extends Type {
    private static readonly INSTANCE = new AnyType();

    public static getInstance(): AnyType {
        return this.INSTANCE;
    }

    private constructor() {
        super();
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return false;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return ANY_KEYWORD;
    }
}

/**
 * unknown type
 * @category core/base/type
 */
export class UnknownType extends Type {
    private static readonly INSTANCE = new UnknownType();

    public static getInstance(): UnknownType {
        return this.INSTANCE;
    }

    private constructor() {
        super();
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return true;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return UNKNOWN_KEYWORD;
    }
}

/**
 * unclear type
 * @category core/base/type
 */
export class UnclearReferenceType extends Type {
    private name: string;
    private realGenericTypes?: Type[];

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.name;
    }

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(name: string, realGenericTypes?: Type[]) {
        super();
        this.name = name;
        this.realGenericTypes = realGenericTypes;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(name: string, realGenericTypes?: Type[]): UnclearReferenceType {
        const candidate = new UnclearReferenceType(name, realGenericTypes);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as UnclearReferenceType;
    }

    public getName(): string {
        return this.name;
    }

    /** 泛型实参（type arguments——非泛型形参声明）；无实参时返回 undefined。与 ClassType/FunctionType 同名同语义。 */
    public getRealGenericTypes(): Type[] | undefined {
        return this.realGenericTypes;
    }

    /** @deprecated 命名歧义（返回的是泛型实参而非形参）；请改用 {@link getRealGenericTypes}。 */
    public getGenericTypes(): Type[] {
        return this.realGenericTypes ?? [];
    }

    /** @internal */
    public getHashCode(): number {
        let h = hashCombineU32(hashString32(this.constructor.name), hashString32(this.name));
        if (this.realGenericTypes !== undefined) {
            h = typeArrayHashCode(h, this.realGenericTypes);
        }
        return h;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof UnclearReferenceType) || !super.equals(other)) {
            return false;
        }
        if (this.name !== other.name) {
            return false;
        }
        const a = this.realGenericTypes;
        const b = other.realGenericTypes;
        if (a === undefined || b === undefined) {
            return a === b;
        }
        return typeArrayEquals(a, b);
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return true;
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        let str = this.name;
        if (this.realGenericTypes && this.realGenericTypes.length > 0) {
            str += '<' + this.realGenericTypes.map(t => t.toStringWithVisited(visited)).join(',') + '>';
        }
        return str;
    }
}

/**
 * primitive type
 * @category core/base/type
 */
export abstract class PrimitiveType extends Type {
    private name: string;

    constructor(name: string) {
        super();
        this.name = name;
    }

    public getName(): string {
        return this.name;
    }

    // Transit implementation: concrete primitives are never unclear;
    // only the inherently unclear leaves (see NullType/UndefinedType notes) override isUnclearWithVisited.
    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return false;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return this.name;
    }
}

export class BooleanType extends PrimitiveType {
    private static readonly INSTANCE = new BooleanType();

    private constructor() {
        super(BOOLEAN_KEYWORD);
    }

    public static getInstance(): BooleanType {
        return this.INSTANCE;
    }
}

export class NumberType extends PrimitiveType {
    private static readonly INSTANCE = new NumberType();

    protected constructor() {
        super(NUMBER_KEYWORD);
    }

    public static getInstance(): NumberType {
        return this.INSTANCE;
    }
}

/**
 * bigint type
 * @category core/base/type
 */
export class BigIntType extends PrimitiveType {
    private static readonly INSTANCE = new BigIntType();

    private constructor() {
        super(BIGINT_KEYWORD);
    }

    public static getInstance(): BigIntType {
        return this.INSTANCE;
    }
}

/**
 * StringType type
 * @category core/base/type
 */
export class StringType extends PrimitiveType {
    private static readonly INSTANCE = new StringType();

    protected constructor() {
        super(STRING_KEYWORD);
    }

    public static getInstance(): StringType {
        return this.INSTANCE;
    }
}

/**
 * Null type in TS/ArkTS, and it also refers to nullptr in Cxx.
 * @category core/base/type
 */
export class NullType extends PrimitiveType {
    private static readonly INSTANCE = new NullType();

    public static getInstance(): NullType {
        return this.INSTANCE;
    }

    private constructor() {
        super(NULL_KEYWORD);
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        // UNIFY-EXP: null as concrete
        return false;
    }
}

/**
 * undefined type
 * @category core/base/type
 */
export class UndefinedType extends PrimitiveType {
    private static readonly INSTANCE = new UndefinedType();

    public static getInstance(): UndefinedType {
        return this.INSTANCE;
    }

    private constructor() {
        super(UNDEFINED_KEYWORD);
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        // UNIFY-EXP: undefined as concrete
        return false;
    }
}

/**
 * literal type
 * @category core/base/type
 */
export class LiteralType extends PrimitiveType {
    public static readonly TRUE = new LiteralType(true);
    public static readonly FALSE = new LiteralType(false);

    private literalName: string | number | boolean;

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(literalName: string | number | boolean) {
        super('literal');
        this.literalName = literalName;
        let h = hashString32(this.constructor.name);
        if (typeof literalName === 'string') {
            h = hashCombineU32(hashCombineU32(h, 0), hashString32(literalName));
        } else if (typeof literalName === 'number') {
            h = hashCombineU32(hashCombineU32(h, 1), literalName);
        } else {
            h = hashCombineU32(hashCombineU32(h, 2), literalName ? 1 : 0);
        }
        this.hashCode = h;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(literalName: string | number | boolean): LiteralType {
        const candidate = new LiteralType(literalName);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as LiteralType;
    }

    public getLiteralName(): string | number | boolean {
        return this.literalName;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof LiteralType) || !super.equals(other)) {
            return false;
        }
        return this.literalName === other.literalName;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return this.literalName.toString();
    }
}

/**
 * union type
 * @category core/base/type
 */
export class UnionType extends Type {
    private types: Type[];
    private currType: Type; // The true type of the value at this time

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(types: Type[], currType: Type = UnknownType.getInstance()) {
        super();
        this.types = [...types];
        this.currType = currType;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(types: Type[], currType: Type = UnknownType.getInstance()): UnionType {
        const candidate = new UnionType(types, currType);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as UnionType;
    }

    public getTypes(): Type[] {
        return this.types;
    }

    public getCurrType(): Type {
        return this.currType;
    }

    public setCurrType(newType: Type): void {
        this.currType = newType;
    }

    /** @internal */
    public getHashCode(): number {
        const memberHashes = this.types.map(t => t.getHashCode()).sort((x, y) => x - y);
        let h = hashString32(this.constructor.name);
        h = hashCombineU32(h, memberHashes.length);
        for (const memberHash of memberHashes) {
            h = hashCombineU32(h, memberHash);
        }
        return hashCombineU32(h, this.currType.getHashCode());
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof UnionType) || !super.equals(other)) {
            return false;
        }
        if (this.types.length !== other.types.length || !this.currType.equals(other.currType)) {
            return false;
        }
        const remaining = [...other.types];
        for (const member of this.types) {
            const idx = remaining.findIndex(t => member.equals(t));
            if (idx === -1) {
                return false;
            }
            remaining.splice(idx, 1);
        }
        return true;
    }

    public isUnclearWithVisited(visited: UnclearVisited): boolean {
        if (visited.has(this)) {
            return false;
        }
        visited.add(this);
        // Unified full semantics: a union is unclear iff any member is unclear.
        const memberTypes = this.getTypes();
        for (let i = 0; i < memberTypes.length; i++) {
            if (memberTypes[i].isUnclearWithVisited(visited)) {
                return true;
            }
        }
        return false;
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        const typesString: string[] = [];
        this.getTypes().forEach(t => {
            if (t instanceof UnionType || t instanceof IntersectionType) {
                typesString.push(`(${t.toStringWithVisited(visited)})`);
            } else {
                typesString.push(t.toStringWithVisited(visited));
            }
        });
        return typesString.join('|');
    }

    // TODO: Need to remove this function because of IntersectionType has been added.
    public flatType(): Type[] {
        const result: Type[] = [];
        this.types.forEach(t => {
            if (t instanceof UnionType) {
                t.flatType().forEach(e => result.push(e));
            } else {
                result.push(t);
            }
        });
        return result;
    }
}

/**
 * intersection type
 * @category core/base/type
 */
export class IntersectionType extends Type {
    private types: Type[];

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(types: Type[]) {
        super();
        this.types = [...types];
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(types: Type[]): IntersectionType {
        const candidate = new IntersectionType(types);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as IntersectionType;
    }

    public getTypes(): Type[] {
        return this.types;
    }

    /** @internal */
    public getHashCode(): number {
        const memberHashes = this.types.map(t => t.getHashCode()).sort((x, y) => x - y);
        let h = hashString32(this.constructor.name);
        h = hashCombineU32(h, memberHashes.length);
        for (const memberHash of memberHashes) {
            h = hashCombineU32(h, memberHash);
        }
        return h;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof IntersectionType) || !super.equals(other)) {
            return false;
        }
        if (this.types.length !== other.types.length) {
            return false;
        }
        const remaining = [...other.types];
        for (const member of this.types) {
            const idx = remaining.findIndex(t => member.equals(t));
            if (idx === -1) {
                return false;
            }
            remaining.splice(idx, 1);
        }
        return true;
    }

    public isUnclearWithVisited(visited: UnclearVisited): boolean {
        if (visited.has(this)) {
            return false;
        }
        visited.add(this);
        // Unified full semantics (see UnionType).
        const memberTypes = this.getTypes();
        for (let i = 0; i < memberTypes.length; i++) {
            if (memberTypes[i].isUnclearWithVisited(visited)) {
                return true;
            }
        }
        return false;
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        const typesString: string[] = [];
        this.getTypes().forEach(t => {
            if (t instanceof UnionType || t instanceof IntersectionType) {
                typesString.push(`(${t.toStringWithVisited(visited)})`);
            } else {
                typesString.push(t.toStringWithVisited(visited));
            }
        });
        return typesString.join('&');
    }
}

/**
 * types for function void return type
 * @category core/base/type
 */
export class VoidType extends Type {
    private static readonly INSTANCE = new VoidType();

    public static getInstance(): VoidType {
        return this.INSTANCE;
    }

    private constructor() {
        super();
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return false;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return VOID_KEYWORD;
    }
}

/**
 * NeverType type
 * @category core/base/type
 */
export class NeverType extends Type {
    private static readonly INSTANCE = new NeverType();

    public static getInstance(): NeverType {
        return this.INSTANCE;
    }

    private constructor() {
        super();
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return false;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return NEVER_KEYWORD;
    }
}

/**
 * function type
 * @category core/base/type
 */
export class FunctionType extends Type {
    private methodSigID: number;
    private realGenericTypes?: Type[];

    private tempSigID?: number;

    private readonly identitySigKey: number;

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(methodSignature: MethodSignature, realGenericTypes?: Type[]) {
        super();
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (methodSignature.isUnclear()) {
            this.methodSigID = -1;
            this.tempSigID = reg.tempMethodSigCanonicalizer.register(methodSignature);
        } else {
            const existingId = reg.methodSigCanonicalizer.getExistingId(methodSignature);
            if (existingId !== -1) {
                this.methodSigID = existingId;
                this.tempSigID = undefined;
            } else {
                logger.error(`FunctionType: clear MethodSignature not interned — routing to temp defensively: ${methodSignature.toString()}`);
                this.methodSigID = -1;
                this.tempSigID = reg.tempMethodSigCanonicalizer.register(methodSignature);
            }
        }
        this.realGenericTypes = realGenericTypes;
        this.identitySigKey = this.tempSigID !== undefined ? -this.tempSigID - 1 : this.methodSigID;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(methodSignature: MethodSignature, realGenericTypes?: Type[]): FunctionType {
        const candidate = new FunctionType(methodSignature, realGenericTypes);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as FunctionType;
    }

    public getMethodSignature(): MethodSignature {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (this.methodSigID >= 0) {
            return reg.methodSigCanonicalizer.get(this.methodSigID)!;
        }
        if (this.tempSigID !== undefined) {
            const sig = reg.tempMethodSigCanonicalizer.get(this.tempSigID);
            if (sig !== undefined) {
                return sig;
            }
            // 惰性物化：已迁移 → 替换记录直达 formal（tempSigID 保留作痕迹）。
            const formalId = reg.tempMethodSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.methodSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
                    this.methodSigID = formalId;
                    return formalSig;
                }
            }
        }
        throw new Error('FunctionType has no signature');
    }

    /** @internal Get the formal MethodSigID. */
    public getMethodSigID(): number {
        return this.methodSigID;
    }

    /** @internal Get the temp sigID for the unresolved-signature registration. */
    public getTempSigID(): number | undefined {
        return this.tempSigID;
    }

    public getRealGenericTypes(): Type[] | undefined {
        return this.realGenericTypes;
    }

    /** @internal */
    public getHashCode(): number {
        let h = hashCombineU32(hashString32(this.constructor.name), this.identitySigKey);
        if (this.realGenericTypes !== undefined) {
            h = typeArrayHashCode(h, this.realGenericTypes);
        }
        return h;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof FunctionType) || !super.equals(other)) {
            return false;
        }
        if (this.identitySigKey !== other.identitySigKey) {
            return false;
        }
        const a = this.realGenericTypes;
        const b = other.realGenericTypes;
        if (a === undefined || b === undefined) {
            return a === b;
        }
        return typeArrayEquals(a, b);
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        // 恒为 false，三层理由：
        // 1. 语义层：FunctionType 表示函数类型本身（结构描述：参数列表+返回类型），不是对函数实体的引用——"引用可解析性"的判定职责由 ClassType 承担。
        //    "该签名对应哪个真实方法"的解析在消费点有专门机制（canonicalizer 值查找 + fallback 遍历），从不依赖本判定。
        // 2. 结构层：ClassType 的检查项（%unk stub 文件、PROMISE 无泛型）各对应一种真实残缺形态（temp 兜底、未定型泛型）；
        //    而 MethodSignature 永远是完整值——即使声明方 unclear，签名作为值（名字+参数+返回类型）仍然完整，构造时总能 intern。函数类型没有"残缺形态"需要暴露。
        // 3. 实证：泛型实参传播版（Fn<Unclear> 判 true）曾被全量回归否决（keyof-typeof 推导链退化），勿再尝试。
        //    函数内容的不确定性（参数/返回/泛型实参）由消费点按需处理，类型层传播已被实证会破坏推导链。
        return false;
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        const sig = this.getMethodSignature().getMethodSubSignature();
        const classStr = this.getMethodSignature().getDeclaringClassSignature().toString();
        const paramStrs = sig
            .getParameterTypes()
            .map(t => (t ? t.toStringWithVisited(visited) : UnknownType.getInstance().toString()))
            .join(', ');
        const methodPart = (sig.isStatic() ? '[static]' : '') + sig.getMethodName() + '(' + paramStrs + ')';
        return classStr + '.' + methodPart;
    }
}

/**
 * types for closures which is a special FunctionType with a lexical env
 * @category core/base/type
 */
export class ClosureType extends FunctionType {
    private lexicalEnv: LexicalEnvType;

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(lexicalEnv: LexicalEnvType, methodSignature: MethodSignature, realGenericTypes?: Type[]) {
        super(methodSignature, realGenericTypes);
        this.lexicalEnv = lexicalEnv;
    }

    /**
     * 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。
     * lexicalEnv 为 ClosureType 的必传身份分量，置于第三参以兼容父类静态签名
     * （TS 要求子类静态方法签名可赋给父类静态方法签名）。
     */
    public static getOrCreate(methodSignature: MethodSignature, realGenericTypes?: Type[], lexicalEnv?: LexicalEnvType): ClosureType {
        if (lexicalEnv === undefined) {
            throw new Error('ClosureType.getOrCreate: lexicalEnv is required');
        }
        const candidate = new ClosureType(lexicalEnv, methodSignature, realGenericTypes);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as ClosureType;
    }

    public getLexicalEnv(): LexicalEnvType {
        return this.lexicalEnv;
    }

    /** @internal */
    public getHashCode(): number {
        return hashCombineU32(super.getHashCode(), this.lexicalEnv.getHashCode());
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof ClosureType) || !super.equals(other)) {
            return false;
        }
        return this.lexicalEnv.equals(other.lexicalEnv);
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        return 'closures: ' + super.getTypeString(visited);
    }
}

/**
 * type of object
 * @category core/base/type
 */
export class ClassType extends Type {
    private classSigID: number;
    private realGenericTypes?: Type[];

    private tempSigID?: number;

    private readonly identitySigKey: number;

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.getClassSignature().toString();
    }

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(classSignature: ClassSignature, realGenericTypes?: Type[]) {
        super();
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (classSignature.isUnclear()) {
            this.classSigID = -1;
            this.tempSigID = reg.tempClassSigCanonicalizer.register(classSignature);
        } else {
            const existingId = reg.classSigCanonicalizer.getExistingId(classSignature);
            if (existingId !== -1) {
                this.classSigID = existingId;
            } else {
                logger.error(`ClassType: clear ClassSignature not interned — routing to temp defensively: ${classSignature.toString()}`);
                this.classSigID = -1;
                this.tempSigID = reg.tempClassSigCanonicalizer.register(classSignature);
            }
        }
        this.realGenericTypes = realGenericTypes;
        this.identitySigKey = this.tempSigID !== undefined ? -this.tempSigID - 1 : this.classSigID;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(classSignature: ClassSignature, realGenericTypes?: Type[]): ClassType {
        const candidate = new ClassType(classSignature, realGenericTypes);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as ClassType;
    }

    public getClassSignature(): ClassSignature {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (this.classSigID >= 0) {
            return reg.classSigCanonicalizer.get(this.classSigID)!;
        }
        if (this.tempSigID !== undefined) {
            const sig = reg.tempClassSigCanonicalizer.get(this.tempSigID);
            if (sig !== undefined) {
                return sig;
            }
            // 惰性物化：已迁移（slot 置空）→ 替换记录直达 formal（"下一处直接使用 formal ID"）；tempSigID 保留作"曾 temp"审计痕迹。
            const formalId = reg.tempClassSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.classSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
                    this.classSigID = formalId;
                    return formalSig;
                }
            }
        }
        throw new Error('ClassType has no signature');
    }

    public setClassSignature(newClassSignature: ClassSignature): void {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (newClassSignature.isUnclear()) {
            this.classSigID = -1;
            this.tempSigID = reg.tempClassSigCanonicalizer.register(newClassSignature);
            return;
        }
        const existingId = reg.classSigCanonicalizer.getExistingId(newClassSignature);
        if (existingId !== -1) {
            if (this.tempSigID !== undefined) {
                reg.tempClassSigCanonicalizer.retireWithReplacement(this.tempSigID, existingId);
            }
            this.classSigID = existingId;
            this.tempSigID = undefined;
        } else {
            logger.error(`ClassType: clear ClassSignature not interned (setClassSignature) — routing to temp defensively: ${newClassSignature.toString()}`);
            this.classSigID = -1;
            this.tempSigID = reg.tempClassSigCanonicalizer.register(newClassSignature);
        }
    }

    /** @internal Get the formal ClassSigID. */
    public getClassSigID(): number {
        return this.classSigID;
    }

    /** @internal Get the temp sigID for the unresolved-signature registration. */
    public getTempSigID(): number | undefined {
        return this.tempSigID;
    }

    public getRealGenericTypes(): Type[] | undefined {
        return this.realGenericTypes;
    }

    public setRealGenericTypes(types: Type[] | undefined): void {
        this.realGenericTypes = types;
    }

    /** @internal */
    public getHashCode(): number {
        let h = hashCombineU32(hashString32(this.constructor.name), this.identitySigKey);
        if (this.realGenericTypes !== undefined) {
            h = typeArrayHashCode(h, this.realGenericTypes);
        }
        return h;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof ClassType) || !super.equals(other)) {
            return false;
        }
        if (this.identitySigKey !== other.identitySigKey) {
            return false;
        }
        const a = this.realGenericTypes;
        const b = other.realGenericTypes;
        if (a === undefined || b === undefined) {
            return a === b;
        }
        return typeArrayEquals(a, b);
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        const classSignature = this.getClassSignature();
        if (classSignature.getDeclaringFileSigID() === 0) {
            return true;
        }
        return classSignature.getClassName() === PROMISE && !this.getRealGenericTypes();
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        let temp = this.getClassSignature().toString();
        if (this.realGenericTypes && this.realGenericTypes.length > 0) {
            temp += `<${this.realGenericTypes.map(t => t.toStringWithVisited(visited)).join(',')}>`;
        }
        return temp;
    }
}

/**
 * Array type
 * @category core/base/type
 * @extends Type
 * @example
 ```typescript
 // baseType is number, dimension is 1, readonlyFlag is true
 let a: readonly number[] = [1, 2, 3];

 // baseType is number, dimension is 1, readonlyFlag is undefined
 let a: number[] = [1, 2, 3];
 ```
 */
export class ArrayType extends Type {
    private baseType: Type;
    private dimension: number;
    private readonlyFlag?: boolean;

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(baseType: Type, dimension: number, readonlyFlag?: boolean) {
        super();
        this.baseType = baseType;
        this.dimension = dimension;
        this.readonlyFlag = readonlyFlag;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(baseType: Type, dimension: number, readonlyFlag?: boolean): ArrayType {
        const candidate = new ArrayType(baseType, dimension, readonlyFlag);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as ArrayType;
    }

    /**
     * Returns the base type of this array, such as `Any`, `Unknown`, `TypeParameter`, etc.
     * @returns The base type of array.
     */
    public getBaseType(): Type {
        return this.baseType;
    }

    public setBaseType(newType: Type): void {
        this.baseType = newType;
    }

    public getDimension(): number {
        return this.dimension;
    }

    public setReadonlyFlag(readonlyFlag: boolean): void {
        this.readonlyFlag = readonlyFlag;
    }

    public getReadonlyFlag(): boolean | undefined {
        return this.readonlyFlag;
    }

    /** @internal */
    public getHashCode(): number {
        let h = hashCombineU32(hashString32(this.constructor.name), this.baseType.getHashCode());
        h = hashCombineU32(h, this.dimension);
        if (this.readonlyFlag === true) {
            h = hashCombineU32(h, 1);
        }
        return h;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof ArrayType) || !super.equals(other)) {
            return false;
        }
        if (this.dimension !== other.dimension) {
            return false;
        }
        const aReadonly = this.readonlyFlag === true;
        const bReadonly = other.readonlyFlag === true;
        if (aReadonly !== bReadonly) {
            return false;
        }
        return this.baseType.equals(other.baseType);
    }

    public isUnclearWithVisited(visited: UnclearVisited): boolean {
        if (visited.has(this)) {
            return false;
        }
        visited.add(this);
        // Unified full semantics: the array is unclear iff its base type is unclear.
        return this.getBaseType().isUnclearWithVisited(visited);
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        const strs: string[] = [];
        if (this.getReadonlyFlag()) {
            strs.push('readonly ');
        }
        if (this.baseType) {
            if (this.baseType instanceof UnionType || this.baseType instanceof IntersectionType) {
                strs.push('(' + this.baseType.toStringWithVisited(visited) + ')');
            } else {
                strs.push(this.baseType.toStringWithVisited(visited));
            }
        }
        for (let i = 0; i < this.dimension; i++) {
            strs.push('[]');
        }
        return strs.join('');
    }
}

/**
 * Tuple type
 * @category core/base/type
 * @extends Type
 * @example
 ```typescript
 // types are number and string, dimension is 1, readonlyFlag is true
 let a: readonly number[] = [1, 2, 3];

 // baseType is number, dimension is 1, readonlyFlag is undefined
 let a: number[] = [1, 2, 3];
 ```
 */
export class TupleType extends Type {
    private types: Type[];
    private readonlyFlag?: boolean;

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(types: Type[], readonlyFlag?: boolean) {
        super();
        this.types = [...types];
        this.readonlyFlag = readonlyFlag;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(types: Type[], readonlyFlag?: boolean): TupleType {
        const candidate = new TupleType(types, readonlyFlag);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as TupleType;
    }

    public getTypes(): Type[] {
        return this.types;
    }

    public setReadonlyFlag(readonlyFlag: boolean): void {
        this.readonlyFlag = readonlyFlag;
    }

    public getReadonlyFlag(): boolean | undefined {
        return this.readonlyFlag;
    }

    /** @internal */
    public getHashCode(): number {
        let h = typeArrayHashCode(hashString32(this.constructor.name), this.types);
        if (this.readonlyFlag === true) {
            h = hashCombineU32(h, 1);
        }
        return h;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof TupleType) || !super.equals(other)) {
            return false;
        }
        const aReadonly = this.readonlyFlag === true;
        const bReadonly = other.readonlyFlag === true;
        if (aReadonly !== bReadonly) {
            return false;
        }
        return typeArrayEquals(this.types, other.types);
    }

    public isUnclearWithVisited(visited: UnclearVisited): boolean {
        if (visited.has(this)) {
            return false;
        }
        visited.add(this);
        // Unified full semantics (see UnionType).
        const memberTypes = this.getTypes();
        for (let i = 0; i < memberTypes.length; i++) {
            if (memberTypes[i].isUnclearWithVisited(visited)) {
                return true;
            }
        }
        return false;
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        const typesStr = this.types.map(t => t.toStringWithVisited(visited)).join(', ');
        if (this.getReadonlyFlag()) {
            return 'readonly [' + typesStr + ']';
        }
        return '[' + typesStr + ']';
    }
}

/**
 * alias type
 * @category core/base/type
 * @extends Type
 * @example
 ```typescript
 // alias type A is defined without any genericTypes (undefined) or realGenericTypes (undefined)
 type A = number;

 // alias type B is defined with genericTypes but not instance with realGenericTypes (undefined)
 type B<T> = T[];

 // alias type could also be defined with another instance generic type such as aliaType, FunctionType and ClassType
 // genericTypes and realGenericTypes of C are both undefined
 // originalType of C is an instance of B with genericTypes [T] and realGenericTypes [numberType]
 type C = B<number>;
 ```
 */
export class AliasType extends Type implements ArkExport {
    private originalType: Type;
    private name: string;
    private signature: AliasTypeSignature;
    protected modifiers?: number;
    private genericTypes?: GenericType[];
    private realGenericTypes?: Type[];

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.name;
    }

    constructor(name: string, originalType: Type, signature: AliasTypeSignature, genericTypes?: GenericType[]) {
        super();
        this.name = name;
        this.originalType = originalType;
        this.signature = signature;
        this.genericTypes = genericTypes;
    }

    public getName(): string {
        return this.name;
    }

    public setOriginalType(type: Type): void {
        this.originalType = type;
    }

    public getOriginalType(): Type {
        return this.originalType;
    }

    public isUnclearWithVisited(visited: UnclearVisited): boolean {
        if (visited.has(this)) {
            return false;
        }
        visited.add(this);
        // The alias propagates the unclear semantics of its original type.
        return this.getOriginalType().isUnclearWithVisited(visited);
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        let res = this.getSignature().toString(visited);
        const realGeneric = this.getRealGenericTypes();
        const generic = this.getGenericTypes();
        if (realGeneric && realGeneric.length > 0) {
            res += `<${realGeneric.map(t => t.toStringWithVisited(visited)).join(',')}>`;
        } else if (generic && generic.length > 0) {
            res += `<${generic.map(gt => gt.toStringWithVisited(visited)).join(',')}>`;
        }
        return res;
    }

    public getExportType(): ExportType {
        return ExportType.TYPE;
    }

    public getModifiers(): number {
        if (!this.modifiers) {
            return 0;
        }
        return this.modifiers;
    }

    public containsModifier(modifierType: ModifierType): boolean {
        if (!this.modifiers) {
            return false;
        }

        return (this.modifiers & modifierType) === modifierType;
    }

    public setModifiers(modifiers: number): void {
        if (modifiers !== 0) {
            this.modifiers = modifiers;
        }
    }

    public addModifier(modifier: ModifierType | number): void {
        this.modifiers = this.getModifiers() | modifier;
    }

    public removeModifier(modifier: ModifierType): void {
        if (!this.modifiers) {
            return;
        }
        this.modifiers &= MODIFIER_TYPE_MASK ^ modifier;
    }

    public getSignature(): AliasTypeSignature {
        return this.signature;
    }

    public setGenericTypes(genericTypes: GenericType[]): void {
        this.genericTypes = genericTypes;
    }

    public getGenericTypes(): GenericType[] | undefined {
        return this.genericTypes;
    }

    public setRealGenericTypes(realGenericTypes: Type[]): void {
        this.realGenericTypes = realGenericTypes;
    }

    public getRealGenericTypes(): Type[] | undefined {
        return this.realGenericTypes;
    }
}

export class GenericType extends Type {
    private name: string;
    private defaultType?: Type;
    private constraint?: Type;
    private index: number = 0;

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.name;
    }

    constructor(name: string, defaultType?: Type, constraint?: Type, index: number = 0) {
        super();
        this.name = name;
        this.defaultType = defaultType;
        this.constraint = constraint;
        this.index = index;
    }

    public getName(): string {
        return this.name;
    }

    /** @internal */
    public getHashCode(): number {
        let h = hashCombineU32(hashString32(this.constructor.name), hashString32(this.name));
        h = hashCombineOptionalU32(h, this.defaultType?.getHashCode());
        h = hashCombineOptionalU32(h, this.constraint?.getHashCode());
        return hashCombineU32(h, this.index);
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof GenericType) || !super.equals(other)) {
            return false;
        }
        if (this.name !== other.name) {
            return false;
        }
        if (this.index !== other.index) {
            return false;
        }
        const defaultA = this.defaultType;
        const defaultB = other.defaultType;
        if (defaultA === undefined || defaultB === undefined) {
            if (defaultA !== defaultB) {
                return false;
            }
        } else if (!defaultA.equals(defaultB)) {
            return false;
        }
        const constraintA = this.constraint;
        const constraintB = other.constraint;
        if (constraintA === undefined || constraintB === undefined) {
            if (constraintA !== constraintB) {
                return false;
            }
        } else if (!constraintA.equals(constraintB)) {
            return false;
        }
        return true;
    }

    public getDefaultType(): Type | undefined {
        return this.defaultType;
    }

    /** @deprecated 身份字段不可后置变异（防 canonical hash 脱节）——构造参数传入。 */
    public setDefaultType(type: Type): void {
        this.defaultType = type;
    }

    public getConstraint(): Type | undefined {
        return this.constraint;
    }

    /** @deprecated 身份字段不可后置变异（防 canonical hash 脱节）——构造参数传入。 */
    public setConstraint(type: Type): void {
        this.constraint = type;
    }

    /** @deprecated index 是身份字段（声明内槽位），不可后置变更——构造参数传入；后置变异导致身份漂移。 */
    public setIndex(index: number): void {
        this.index = index;
    }

    public getIndex(): number {
        return this.index ?? 0;
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return true;
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        let str = this.name;
        if (this.constraint) {
            str += ' extends ' + this.constraint.toStringWithVisited(visited);
        }
        if (this.defaultType) {
            str += ' = ' + this.defaultType.toStringWithVisited(visited);
        }
        return str;
    }
}

export abstract class AnnotationType extends Type {
    private originType: string;

    protected constructor(originType: string) {
        super();
        this.originType = originType;
    }

    public getOriginType(): string {
        return this.originType;
    }

    // Transit implementation: annotation types are concrete leaf types
    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return false;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return this.originType;
    }
}

export class AnnotationNamespaceType extends AnnotationType {
    private namespaceSignature: NamespaceSignature = NamespaceSignature.DEFAULT;

    public static getInstance(signature: NamespaceSignature): AnnotationNamespaceType {
        const type = new AnnotationNamespaceType(signature.getNamespaceName());
        type.setNamespaceSignature(signature);
        return type;
    }

    public getNamespaceSignature(): NamespaceSignature {
        return this.namespaceSignature;
    }

    public setNamespaceSignature(signature: NamespaceSignature): void {
        this.namespaceSignature = signature;
    }

    constructor(originType: string) {
        super(originType);
    }

    public getOriginType(): string {
        return super.getOriginType();
    }
}

export class AnnotationTypeQueryType extends AnnotationType {
    constructor(originType: string) {
        super(originType);
    }
}

export class LexicalEnvType extends Type {
    private nestedMethodSigID: number;
    private closures: Local[];

    private tempSigID?: number;

    private readonly identitySigKey: number;

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(nestedMethod: MethodSignature, closures?: Local[]) {
        super();
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (nestedMethod.isUnclear()) {
            this.nestedMethodSigID = -1;
            this.tempSigID = reg.tempMethodSigCanonicalizer.register(nestedMethod);
        } else {
            const existingId = reg.methodSigCanonicalizer.getExistingId(nestedMethod);
            if (existingId !== -1) {
                this.nestedMethodSigID = existingId;
                this.tempSigID = undefined;
            } else {
                logger.error(`LexicalEnvType: clear MethodSignature not interned — routing to temp defensively: ${nestedMethod.toString()}`);
                this.nestedMethodSigID = -1;
                this.tempSigID = reg.tempMethodSigCanonicalizer.register(nestedMethod);
            }
        }
        this.closures = closures ?? [];
        this.identitySigKey = this.tempSigID !== undefined ? -this.tempSigID - 1 : this.nestedMethodSigID;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(nestedMethod: MethodSignature, closures?: Local[]): LexicalEnvType {
        const candidate = new LexicalEnvType(nestedMethod, closures);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as LexicalEnvType;
    }

    public getNestedMethod(): MethodSignature {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (this.nestedMethodSigID >= 0) {
            return reg.methodSigCanonicalizer.get(this.nestedMethodSigID)!;
        }
        if (this.tempSigID !== undefined) {
            const sig = reg.tempMethodSigCanonicalizer.get(this.tempSigID);
            if (sig !== undefined) {
                return sig;
            }
            // 惰性物化：已迁移 → 替换记录直达 formal（tempSigID 保留作痕迹）。
            const formalId = reg.tempMethodSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.methodSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
                    this.nestedMethodSigID = formalId;
                    return formalSig;
                }
            }
        }
        throw new Error('LexicalEnvType has no signature');
    }

    /** @internal Get the formal MethodSigID. */
    public getMethodSigID(): number {
        return this.nestedMethodSigID;
    }

    /** @internal Get the temp sigID for the unresolved-signature registration. */
    public getTempSigID(): number | undefined {
        return this.tempSigID;
    }

    public getClosures(): Local[] {
        return this.closures;
    }

    public addClosure(closure: Local): void {
        this.closures.push(closure);
    }

    /** @internal */
    public getHashCode(): number {
        return hashCombineU32(hashString32(this.constructor.name), this.identitySigKey);
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof LexicalEnvType) || !super.equals(other)) {
            return false;
        }
        return this.identitySigKey === other.identitySigKey;
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return false;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return `[${this.getClosures().join(', ')}]`;
    }
}

export class EnumValueType extends Type {
    private fieldSigID: number;
    private constant?: Constant;

    private tempSigID?: number;

    private readonly identitySigKey: number;

    /**
     * @deprecated 请改用 {@link getOrCreate}——工厂返回 canonical 单实例（同值同实例同 TypeID）；本构造产物非 canonical（不占表行），仅兼容期保留。
     */
    constructor(signature: FieldSignature, constant?: Constant) {
        super();
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (signature.isUnclear()) {
            this.fieldSigID = -1;
            this.tempSigID = reg.tempFieldSigCanonicalizer.register(signature);
        } else {
            const existingId = reg.fieldSigCanonicalizer.getExistingId(signature);
            if (existingId !== -1) {
                this.fieldSigID = existingId;
                this.tempSigID = undefined;
            } else {
                logger.error(`EnumValueType: clear FieldSignature not interned — routing to temp defensively: ${signature.toString()}`);
                this.fieldSigID = -1;
                this.tempSigID = reg.tempFieldSigCanonicalizer.register(signature);
            }
        }
        this.constant = constant;
        this.identitySigKey = this.tempSigID !== undefined ? -this.tempSigID - 1 : this.fieldSigID;
    }

    /** 构造并注册为 canonical 单实例（同值幂等，返回表内 canonical 实例）。 */
    public static getOrCreate(signature: FieldSignature, constant?: Constant): EnumValueType {
        const candidate = new EnumValueType(signature, constant);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const id = tc.getOrCreateId(candidate);
        return tc.get(id)! as EnumValueType;
    }

    public getFieldSignature(): FieldSignature {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (this.fieldSigID >= 0) {
            return reg.fieldSigCanonicalizer.get(this.fieldSigID)!;
        }
        if (this.tempSigID !== undefined) {
            const sig = reg.tempFieldSigCanonicalizer.get(this.tempSigID);
            if (sig !== undefined) {
                return sig;
            }
            // 惰性物化：已迁移 → 替换记录直达 formal（tempSigID 保留作痕迹）。
            const formalId = reg.tempFieldSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.fieldSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
                    this.fieldSigID = formalId;
                    return formalSig;
                }
            }
        }
        throw new Error('EnumValueType has no signature');
    }

    /** @internal Get the formal FieldSigID. */
    public getFieldSigID(): number {
        return this.fieldSigID;
    }

    /** @internal Get the temp sigID for the unresolved-signature registration. */
    public getTempSigID(): number | undefined {
        return this.tempSigID;
    }

    public getConstant(): Constant | undefined {
        return this.constant;
    }

    /** @internal */
    public getHashCode(): number {
        return hashCombineU32(hashString32(this.constructor.name), this.identitySigKey);
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof EnumValueType) || !super.equals(other)) {
            return false;
        }
        return this.identitySigKey === other.identitySigKey;
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return false;
    }

    protected getTypeString(_visited?: Set<Type>): string {
        return this.getFieldSignature().toString();
    }
}
