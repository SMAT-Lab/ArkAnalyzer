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
import type { Local } from './Local';
import { Constant } from './Constant';
import { SignatureCanonicalizerRegistry } from '../common/SignatureCanonicalizerRegistry';
import { hashCombineOptionalU32, hashCombineU32, hashString32 } from '../../utils/HashUtils';
import { TypeUtils } from '../../utils/TypeUtils';
import { TEMP_TYPE_BASE } from '../common/Const';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'Type');

/**
 * @internal 容器成员排序键：恢复旧编码的排序语义——temp 成员按注册逆序排前（key 为负），formal 成员按注册序排后（key 为正）。
 * sort 与 computeHash/equals 共用同一排序结果，canonical 不变式保持。
 */
function containerSortKey(typeID: number): number {
    return typeID < TEMP_TYPE_BASE ? typeID : -(typeID - TEMP_TYPE_BASE);
}

/**
 * @internal 容器成员排序比较器（Union/Intersection 升序规范化用）。
 */
function containerSortCompare(a: number, b: number): number {
    return containerSortKey(a) - containerSortKey(b);
}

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

export function internChild(type: Type): number {
    return SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(type);
}

export function getExistingID(type: Type): number | null {
    return SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getExistingId(type);
}

function internChildren(types: Type[] | undefined): number[] | undefined {
    if (types === undefined) {
        return undefined;
    }
    const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
    return types.map(t => tc.getOrCreateId(t));
}

export function resolveChild(typeID: number): Type {
    const resolved = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.get(typeID);
    if (resolved === undefined) {
        return UnknownType.getInstance();
    }
    return resolved;
}

function resolveChildren(typeIDs: number[] | undefined): Type[] | undefined {
    if (typeIDs === undefined) {
        return undefined;
    }
    return typeIDs.map(id => resolveChild(id));
}

/** @internal 单个 TypeID 连同其全部树内子孙（含自身）的零分配遍历——递归由 Type 层 forEachHeldTypeID 多态覆写承担（树内严格 DAG 保证终止）。 */
export function forEachHeldTypeID(typeID: number, fn: (id: number) => void): void {
    fn(typeID);
    resolveChild(typeID).forEachHeldTypeID(fn);
}

export function typeIDArrayEquals(a: number[] | undefined, b: number[] | undefined): boolean {
    if (a === b) {
        return true;
    }
    if (a === undefined || b === undefined) {
        return false;
    }
    if (a.length !== b.length) {
        return false;
    }
    for (let i = 0; i < a.length; i++) {
        if (a[i] !== b[i]) {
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

    /** @internal 全部树内子孙 TypeID 的零分配遍历（不含自身——实例不持有自身 ID；调用方经 forEachHeldTypeID 补根）。基类默认无子。 */
    public forEachHeldTypeID(fn: (id: number) => void): void {}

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
}

/**
 * any type
 * @category core/base/type
 */
export class AnyType extends Type {
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super();
    }

    public static getInstance(): AnyType {
        return resolveChild(AnyType.ensureID()) as AnyType;
    }

    public static getInstanceID(): number {
        return AnyType.ensureID();
    }

    private static ensureID(): number {
        if (AnyType.id === undefined) {
            AnyType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new AnyType());
        }
        return AnyType.id;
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
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super();
    }

    public static getInstance(): UnknownType {
        return resolveChild(UnknownType.ensureID()) as UnknownType;
    }

    public static getInstanceID(): number {
        return UnknownType.ensureID();
    }

    private static ensureID(): number {
        if (UnknownType.id === undefined) {
            UnknownType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new UnknownType());
        }
        return UnknownType.id;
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
    private realGenericTypeIDs?: number[];

    /** @internal probe 比较载体（flyweight——模块级单例复用，命中路径零分配）。 */
    private static readonly probe = { name: '', ids: undefined as number[] | undefined };

    private static readonly SEED = hashString32('UnclearReferenceType');

    /** @internal make 暂存（flyweight）——静态工厂的参数载体，仅 probe miss 消费。 */
    private static readonly stage = { name: '', ids: undefined as number[] | undefined };

    /**
     * @deprecated Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；实参已持 TypeID 的调用方请用 number[] 重载或 {@link getOrCreate}。
     */
    constructor(name: string, realGenericTypes?: Type[]);
    constructor(name: string, realGenericTypeIDs?: number[]);
    constructor(name: string, realGenericArgs?: Type[] | number[]) {
        super();
        this.name = name;
        if (typeof realGenericArgs?.[0] === 'number') {
            this.realGenericTypeIDs = [...(realGenericArgs as number[])];
        } else {
            this.realGenericTypeIDs = internChildren(realGenericArgs as Type[] | undefined);
        }
        this.hashCode = UnclearReferenceType.computeHash(this.hashCode, this.name, this.realGenericTypeIDs);
    }

    /** @internal 身份 hash 公式（构造器与 probe 的单一来源）。 */
    private static computeHash(seed: number, name: string, realGenericTypeIDs?: number[]): number {
        let h = hashCombineU32(seed, hashString32(name));
        if (realGenericTypeIDs !== undefined) {
            h = hashCombineU32(h, realGenericTypeIDs.length);
            for (const id of realGenericTypeIDs) {
                h = hashCombineU32(h, id);
            }
        }
        return h;
    }

    /** @internal 身份字段比较唯一来源：equals 与 probeMatches 共用。 */
    private static identityMatches(name: string, ids: number[] | undefined, otherName: string, otherIDs: number[] | undefined): boolean {
        return name === otherName && typeIDArrayEquals(ids, otherIDs);
    }

    /** @internal probe matches——委托 identityMatches（与 equals 同字段集）。 */
    private static probeMatches(stored: Type, probe: { name: string; ids?: number[] }): boolean {
        return stored instanceof UnclearReferenceType && UnclearReferenceType.identityMatches(stored.name, stored.realGenericTypeIDs, probe.name, probe.ids);
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof UnclearReferenceType &&
            super.equals(other) &&
            UnclearReferenceType.identityMatches(this.name, this.realGenericTypeIDs, other.name, other.realGenericTypeIDs)
        );
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID。命中路径零分配（flyweight probe）。 */
    public static getOrCreate(name: string, realGenericTypeIDs?: number[]): number {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        UnclearReferenceType.probe.name = name;
        UnclearReferenceType.probe.ids = realGenericTypeIDs;
        UnclearReferenceType.stage.name = name;
        UnclearReferenceType.stage.ids = realGenericTypeIDs;
        return tc.getOrCreateIdByKey(
            true,
            UnclearReferenceType.computeHash(UnclearReferenceType.SEED, name, realGenericTypeIDs),
            UnclearReferenceType.probe,
            UnclearReferenceType.probeMatches,
            UnclearReferenceType.makeStaged
        );
    }

    /** @internal 静态工厂（非闭包）——每次 getOrCreate 零闭包分配。 */
    private static makeStaged(): UnclearReferenceType {
        return new UnclearReferenceType(UnclearReferenceType.stage.name, UnclearReferenceType.stage.ids);
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        if (this.realGenericTypeIDs === undefined) {
            return;
        }
        for (const id of this.realGenericTypeIDs) {
            forEachHeldTypeID(id, fn);
        }
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.name;
    }

    public getName(): string {
        return this.name;
    }

    /** 泛型实参（type arguments——非泛型形参声明）；无实参时返回 undefined。与 ClassType/FunctionType 同名同语义。 */
    public getRealGenericTypes(): Type[] | undefined {
        return resolveChildren(this.realGenericTypeIDs);
    }

    public getRealGenericTypeIDs(): number[] | undefined {
        if (this.realGenericTypeIDs) {
            return [...this.realGenericTypeIDs];
        }
        return undefined;
    }

    /** @deprecated 命名歧义（返回的是泛型实参而非形参）；请改用 {@link getRealGenericTypes}。 */
    public getGenericTypes(): Type[] {
        return this.getRealGenericTypes() ?? [];
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return true;
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        const realGenericTypes = this.getRealGenericTypes();
        let str = this.name;
        if (realGenericTypes && realGenericTypes.length > 0) {
            str += '<' + realGenericTypes.map(t => t.toStringWithVisited(visited)).join(',') + '>';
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
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super(BOOLEAN_KEYWORD);
    }

    public static getInstance(): BooleanType {
        return resolveChild(BooleanType.ensureID()) as BooleanType;
    }

    public static getInstanceID(): number {
        return BooleanType.ensureID();
    }

    private static ensureID(): number {
        if (BooleanType.id === undefined) {
            BooleanType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new BooleanType());
        }
        return BooleanType.id;
    }
}

export class NumberType extends PrimitiveType {
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super(NUMBER_KEYWORD);
    }

    public static getInstance(): NumberType {
        return resolveChild(NumberType.ensureID()) as NumberType;
    }

    public static getInstanceID(): number {
        return NumberType.ensureID();
    }

    private static ensureID(): number {
        if (NumberType.id === undefined) {
            NumberType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new NumberType());
        }
        return NumberType.id;
    }
}

/**
 * bigint type
 * @category core/base/type
 */
export class BigIntType extends PrimitiveType {
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super(BIGINT_KEYWORD);
    }

    public static getInstance(): BigIntType {
        return resolveChild(BigIntType.ensureID()) as BigIntType;
    }

    public static getInstanceID(): number {
        return BigIntType.ensureID();
    }

    private static ensureID(): number {
        if (BigIntType.id === undefined) {
            BigIntType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new BigIntType());
        }
        return BigIntType.id;
    }
}

/**
 * StringType type
 * @category core/base/type
 */
export class StringType extends PrimitiveType {
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super(STRING_KEYWORD);
    }

    public static getInstance(): StringType {
        return resolveChild(StringType.ensureID()) as StringType;
    }

    public static getInstanceID(): number {
        return StringType.ensureID();
    }

    private static ensureID(): number {
        if (StringType.id === undefined) {
            StringType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new StringType());
        }
        return StringType.id;
    }
}

/**
 * Null type in TS/ArkTS, and it also refers to nullptr in Cxx.
 * @category core/base/type
 */
export class NullType extends PrimitiveType {
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super(NULL_KEYWORD);
    }

    public static getInstance(): NullType {
        return resolveChild(NullType.ensureID()) as NullType;
    }

    public static getInstanceID(): number {
        return NullType.ensureID();
    }

    private static ensureID(): number {
        if (NullType.id === undefined) {
            NullType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new NullType());
        }
        return NullType.id;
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
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super(UNDEFINED_KEYWORD);
    }

    public static getInstance(): UndefinedType {
        return resolveChild(UndefinedType.ensureID()) as UndefinedType;
    }

    public static getInstanceID(): number {
        return UndefinedType.ensureID();
    }

    private static ensureID(): number {
        if (UndefinedType.id === undefined) {
            UndefinedType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new UndefinedType());
        }
        return UndefinedType.id;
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
    private static trueID?: number;
    private static falseID?: number;

    /** 单实例经 registry 值语义去重保证（internDefaults 预注册为固定 ID）。 */
    public static get TRUE(): LiteralType {
        return resolveChild(LiteralType.ensureTrueID()) as LiteralType;
    }

    public static get TRUEID(): number {
        return LiteralType.ensureTrueID();
    }

    /** 单实例经 registry 值语义去重保证（internDefaults 预注册为固定 ID）。 */
    public static get FALSE(): LiteralType {
        return resolveChild(LiteralType.ensureFalseID()) as LiteralType;
    }

    public static get FALSEID(): number {
        return LiteralType.ensureFalseID();
    }

    private static ensureTrueID(): number {
        if (LiteralType.trueID === undefined) {
            LiteralType.trueID = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new LiteralType(true));
        }
        return LiteralType.trueID;
    }

    private static ensureFalseID(): number {
        if (LiteralType.falseID === undefined) {
            LiteralType.falseID = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new LiteralType(false));
        }
        return LiteralType.falseID;
    }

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

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(literalName: string | number | boolean): number {
        const candidate = new LiteralType(literalName);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        return tc.getOrCreateId(candidate);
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
    private typeIDs: number[];
    private currTypeID: number = UnknownType.getInstanceID();

    /** @internal probe 比较载体（flyweight——模块级单例复用，命中路径零分配）。 */
    private static readonly probe = { ids: [] as number[], curr: 0 };

    private static readonly SEED = hashString32('UnionType');

    /** @internal make 暂存（flyweight）——静态工厂的参数载体，仅 probe miss 消费。 */
    private static readonly stage = { ids: [] as number[], curr: 0 };

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        for (const id of this.typeIDs) {
            forEachHeldTypeID(id, fn);
        }
        forEachHeldTypeID(this.currTypeID, fn);
    }

    /**
     * @deprecated Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；成员已持 TypeID 的调用方请用 number[] 重载或 {@link getOrCreate}。
     */
    constructor(types: Type[], currType?: Type);
    constructor(typeIDs: number[], currTypeID?: number);
    constructor(types: Type[] | number[], currType?: Type | number) {
        super();
        const isIDForm = typeof (types as number[])[0] === 'number';
        if (isIDForm) {
            this.typeIDs = [...(types as number[])].sort(containerSortCompare);
        } else {
            this.typeIDs = (types as Type[]).map(t => internChild(t)).sort(containerSortCompare);
        }
        if (currType === undefined) {
            this.currTypeID = UnknownType.getInstanceID();
        } else if (isIDForm) {
            this.currTypeID = currType as number;
        } else {
            this.currTypeID = internChild(currType as Type);
        }
        this.hashCode = UnionType.computeHash(this.hashCode, this.typeIDs, this.currTypeID);
    }

    /** @internal 身份 hash 公式（构造器单一来源；入参须为排序后的成员）。 */
    private static computeHash(seed: number, sortedTypeIDs: number[], currTypeID: number): number {
        let h = hashCombineU32(seed, sortedTypeIDs.length);
        for (const id of sortedTypeIDs) {
            h = hashCombineU32(h, id);
        }
        return hashCombineU32(h, currTypeID);
    }

    /** @internal 身份字段比较唯一来源：equals 与 probeMatches 共用。 */
    private static identityMatches(currTypeID: number, ids: number[], otherCurrTypeID: number, otherIDs: number[]): boolean {
        return currTypeID === otherCurrTypeID && typeIDArrayEquals(ids, otherIDs);
    }

    /** @internal probe matches——委托 identityMatches（与 equals 同字段集）。 */
    private static probeMatches(stored: Type, probe: { ids: number[]; curr: number }): boolean {
        return stored instanceof UnionType && UnionType.identityMatches(stored.currTypeID, stored.typeIDs, probe.curr, probe.ids);
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof UnionType &&
            super.equals(other) &&
            UnionType.identityMatches(this.currTypeID, this.typeIDs, other.currTypeID, other.typeIDs)
        );
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID。命中路径零分配（flyweight probe——3.1 后判定与归属同源）。 */
    public static getOrCreate(typeIDs: number[], currTypeID: number = UnknownType.getInstanceID()): number {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const sorted = [...typeIDs].sort(containerSortCompare);
        UnionType.probe.ids = sorted;
        UnionType.probe.curr = currTypeID;
        UnionType.stage.ids = sorted;
        UnionType.stage.curr = currTypeID;
        const unclear = sorted.some(id => TypeUtils.isUnclear(id));
        return tc.getOrCreateIdByKey(
            unclear,
            UnionType.computeHash(UnionType.SEED, sorted, currTypeID),
            UnionType.probe,
            UnionType.probeMatches,
            UnionType.makeStaged
        );
    }

    /** @internal 静态工厂（非闭包）——每次 getOrCreate 零闭包分配。 */
    private static makeStaged(): UnionType {
        return new UnionType(UnionType.stage.ids, UnionType.stage.curr);
    }

    public getTypes(): Type[] {
        return this.typeIDs.map(id => resolveChild(id));
    }

    public getTypeIDs(): number[] {
        return [...this.typeIDs];
    }

    public getCurrType(): Type {
        return resolveChild(this.currTypeID);
    }

    public getCurrTypeID(): number {
        return this.currTypeID;
    }

    /** @deprecated */
    public setCurrType(newType: Type): void {
        this.currTypeID = internChild(newType);
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return this.typeIDs.some(id => TypeUtils.isUnclear(id));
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
        this.getTypes().forEach(t => {
            if (t instanceof UnionType) {
                t.flatType().forEach(e => result.push(e));
            } else {
                result.push(t);
            }
        });
        return result;
    }

    /** @internal flatType 的 ID 形态——嵌套 union 成员递归展开为扁平 TypeID 数组（非 union 成员零反查，消费方免 intern 桥接）。 */
    public flatTypeIDs(): number[] {
        const result: number[] = [];
        for (const memberID of this.typeIDs) {
            const member = resolveChild(memberID);
            if (member instanceof UnionType) {
                result.push(...member.flatTypeIDs());
            } else {
                result.push(memberID);
            }
        }
        return result;
    }
}

/**
 * intersection type
 * @category core/base/type
 */
export class IntersectionType extends Type {
    private typeIDs: number[];

    /** @internal probe 比较载体（flyweight——模块级单例复用，命中路径零分配）。 */
    private static readonly probe = { ids: [] as number[] };

    private static readonly SEED = hashString32('IntersectionType');

    /** @internal make 暂存（flyweight）——静态工厂的参数载体，仅 probe miss 消费。 */
    private static readonly stage = { ids: [] as number[] };

    /**
     * @deprecated Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；成员已持 TypeID 的调用方请用 number[] 重载或 {@link getOrCreate}。
     */
    constructor(types: Type[]);
    constructor(typeIDs: number[]);
    constructor(types: Type[] | number[]) {
        super();
        if (typeof (types as number[])[0] === 'number') {
            this.typeIDs = [...(types as number[])].sort(containerSortCompare);
        } else {
            this.typeIDs = (types as Type[]).map(t => internChild(t)).sort(containerSortCompare);
        }
        this.hashCode = IntersectionType.computeHash(this.hashCode, this.typeIDs);
    }

    /** @internal 身份 hash 公式（构造器单一来源；入参须为排序后的成员）。 */
    private static computeHash(seed: number, sortedTypeIDs: number[]): number {
        let h = hashCombineU32(seed, sortedTypeIDs.length);
        for (const id of sortedTypeIDs) {
            h = hashCombineU32(h, id);
        }
        return h;
    }

    /** @internal 身份字段比较唯一来源：equals 与 probeMatches 共用。 */
    private static identityMatches(ids: number[], otherIDs: number[]): boolean {
        return typeIDArrayEquals(ids, otherIDs);
    }

    /** @internal probe matches——委托 identityMatches（与 equals 同字段集，排序成员）。 */
    private static probeMatches(stored: Type, probe: { ids: number[] }): boolean {
        return stored instanceof IntersectionType && IntersectionType.identityMatches(stored.typeIDs, probe.ids);
    }

    /** @internal */
    public equals(other: Type): boolean {
        return other instanceof IntersectionType && super.equals(other) && IntersectionType.identityMatches(this.typeIDs, other.typeIDs);
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。成员按 TypeID 升序规范化存储。命中路径零分配（flyweight probe——3.1 后判定与归属同源）。 */
    public static getOrCreate(typeIDs: number[]): number {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const sorted = [...typeIDs].sort(containerSortCompare);
        IntersectionType.probe.ids = sorted;
        IntersectionType.stage.ids = sorted;
        const unclear = sorted.some(id => TypeUtils.isUnclear(id));
        return tc.getOrCreateIdByKey(
            unclear,
            IntersectionType.computeHash(IntersectionType.SEED, sorted),
            IntersectionType.probe,
            IntersectionType.probeMatches,
            IntersectionType.makeStaged
        );
    }

    /** @internal 静态工厂（非闭包）——每次 getOrCreate 零闭包分配。 */
    private static makeStaged(): IntersectionType {
        return new IntersectionType(IntersectionType.stage.ids);
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        for (const id of this.typeIDs) {
            forEachHeldTypeID(id, fn);
        }
    }

    public getTypes(): Type[] {
        return this.typeIDs.map(id => resolveChild(id));
    }

    public getTypeIDs(): number[] {
        return [...this.typeIDs];
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return this.typeIDs.some(id => TypeUtils.isUnclear(id));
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
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super();
    }

    public static getInstance(): VoidType {
        return resolveChild(VoidType.ensureID()) as VoidType;
    }

    public static getInstanceID(): number {
        return VoidType.ensureID();
    }

    private static ensureID(): number {
        if (VoidType.id === undefined) {
            VoidType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new VoidType());
        }
        return VoidType.id;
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
    private static id?: number;

    /** @internal 构造产物非 canonical——单实例经 {@link getInstanceID} 由 registry 值语义去重保证。 */
    constructor() {
        super();
    }

    public static getInstance(): NeverType {
        return resolveChild(NeverType.ensureID()) as NeverType;
    }

    public static getInstanceID(): number {
        return NeverType.ensureID();
    }

    private static ensureID(): number {
        if (NeverType.id === undefined) {
            NeverType.id = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer.getOrCreateId(new NeverType());
        }
        return NeverType.id;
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
    private realGenericTypeIDs?: number[];

    private tempSigID?: number;

    private readonly identitySigKey: number;

    /** @internal probe 比较载体（flyweight）。 */
    private static readonly probe = { sigKey: 0, ids: undefined as number[] | undefined };

    private static readonly SEED = hashString32('FunctionType');

    /** @internal make 暂存（flyweight）——静态工厂的参数载体，仅 probe miss 消费。 */
    private static readonly stage = { sig: undefined as MethodSignature | undefined, ids: undefined as number[] | undefined, sigKey: 0, unclear: false };

    /** @internal preRoute 复用哨兵（flyweight）——恒值结果静态复用，命中结果可变复用（单线程，随取随用）。 */
    private static readonly ROUTE_MISS = { sigKey: -1, unclear: false, probeable: false };
    private static readonly routeHit = { sigKey: -1, unclear: false, probeable: true };
    private static readonly routeTempHit = { sigKey: -1, unclear: true, probeable: true };

    /**
     * @deprecated Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；实参已持 TypeID 的调用方请用 number[] 重载或 {@link getOrCreate}。
     */
    constructor(methodSignature: MethodSignature, realGenericTypes?: Type[]);
    constructor(methodSignature: MethodSignature, realGenericTypeIDs?: number[]);
    /** @internal probe miss 直通——签名路由结果预解析（probe 已算好，避免重复注册）。 */
    constructor(methodSignature: MethodSignature, realGenericArgs: Type[] | number[] | undefined, preRoutedKey: number, preRoutedUnclear: boolean);
    constructor(methodSignature: MethodSignature, realGenericArgs?: Type[] | number[], preRoutedKey?: number, preRoutedUnclear?: boolean) {
        super();
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (preRoutedKey !== undefined) {
            this.identitySigKey = preRoutedKey;
            if (preRoutedUnclear) {
                this.methodSigID = -1;
                this.tempSigID = -preRoutedKey - 1;
            } else {
                this.methodSigID = preRoutedKey;
                this.tempSigID = undefined;
            }
        } else if (methodSignature.isUnclear()) {
            this.methodSigID = -1;
            this.tempSigID = reg.tempMethodSigCanonicalizer.register(methodSignature);
            this.identitySigKey = -this.tempSigID - 1;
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
            this.identitySigKey = this.tempSigID !== undefined ? -this.tempSigID - 1 : this.methodSigID;
        }
        if (typeof realGenericArgs?.[0] === 'number') {
            this.realGenericTypeIDs = [...(realGenericArgs as number[])];
        } else {
            this.realGenericTypeIDs = internChildren(realGenericArgs as Type[] | undefined);
        }
        this.hashCode = FunctionType.computeHash(this.hashCode, this.identitySigKey, this.realGenericTypeIDs);
    }

    /** @internal 身份 hash 公式（构造器与 probe 的单一来源）。 */
    private static computeHash(seed: number, identitySigKey: number, realGenericTypeIDs?: number[]): number {
        let h = hashCombineU32(seed, identitySigKey);
        if (realGenericTypeIDs !== undefined) {
            h = hashCombineU32(h, realGenericTypeIDs.length);
            for (const id of realGenericTypeIDs) {
                h = hashCombineU32(h, id);
            }
        }
        return h;
    }

    /** @internal 身份字段比较唯一来源：equals 与 probeMatches 共用。 */
    private static identityMatches(sigKey: number, ids: number[] | undefined, otherSigKey: number, otherIDs: number[] | undefined): boolean {
        return sigKey === otherSigKey && typeIDArrayEquals(ids, otherIDs);
    }

    /** @internal probe matches——委托 identityMatches（与 equals 同字段集）。 */
    private static probeMatches(stored: Type, probe: { sigKey: number; ids?: number[] }): boolean {
        return stored instanceof FunctionType && FunctionType.identityMatches(stored.identitySigKey, stored.realGenericTypeIDs, probe.sigKey, probe.ids);
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof FunctionType &&
            super.equals(other) &&
            FunctionType.identityMatches(this.identitySigKey, this.realGenericTypeIDs, other.identitySigKey, other.realGenericTypeIDs)
        );
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。命中路径零分配（flyweight probe）；仅 clear 签名 formal 表 miss 的防御路由回 candidate。 */
    public static getOrCreate(methodSignature: MethodSignature, realGenericTypeIDs?: number[]): number {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const route = FunctionType.preRoute(methodSignature);
        if (!route.probeable) {
            const candidate = new FunctionType(methodSignature, realGenericTypeIDs);
            return tc.getOrCreateId(candidate);
        }
        FunctionType.probe.sigKey = route.sigKey;
        FunctionType.probe.ids = realGenericTypeIDs;
        FunctionType.stage.sig = methodSignature;
        FunctionType.stage.ids = realGenericTypeIDs;
        FunctionType.stage.sigKey = route.sigKey;
        FunctionType.stage.unclear = route.unclear;
        return tc.getOrCreateIdByKey(
            false,
            FunctionType.computeHash(FunctionType.SEED, route.sigKey, realGenericTypeIDs),
            FunctionType.probe,
            FunctionType.probeMatches,
            FunctionType.makeStaged
        );
    }

    /** @internal 静态工厂（非闭包）——每次 getOrCreate 零闭包分配；直通重载消费 preRoute 结果（unclear 分支反解 tempSigID，零注册）。 */
    private static makeStaged(): FunctionType {
        return new FunctionType(FunctionType.stage.sig!, FunctionType.stage.ids, FunctionType.stage.sigKey, FunctionType.stage.unclear);
    }

    /**
     * @internal 签名预路由（probe 与构造器共用）。temp 侧经预注册取得身份 key（-tempSigID-1，
     * register 幂等——同实例复用同一 ID，与 candidate 构造器的注册行为等价），temp 侧同样可 probe；
     * 仅 clear 签名 formal 表 miss（防御路由意外态）回 candidate。FunctionType 的 isUnclear 恒
     * false（结构类型无残缺形态），unclear 签名的行仍落 formal 表（身份 key 为负）。
     */
    private static preRoute(methodSignature: MethodSignature): { sigKey: number; unclear: boolean; probeable: boolean } {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (methodSignature.isUnclear()) {
            const tempSigID = reg.tempMethodSigCanonicalizer.register(methodSignature);
            FunctionType.routeTempHit.sigKey = -tempSigID - 1;
            return FunctionType.routeTempHit;
        }
        const existingId = reg.methodSigCanonicalizer.getExistingId(methodSignature);
        if (existingId !== -1) {
            FunctionType.routeHit.sigKey = existingId;
            return FunctionType.routeHit;
        }
        return FunctionType.ROUTE_MISS;
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        if (this.realGenericTypeIDs === undefined) {
            return;
        }
        for (const id of this.realGenericTypeIDs) {
            forEachHeldTypeID(id, fn);
        }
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
            // 纯读：已迁移 → 替换记录直达 formal，不缓存不改字段。
            const formalId = reg.tempMethodSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.methodSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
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
        return resolveChildren(this.realGenericTypeIDs);
    }

    public getRealGenericTypeIDs(): number[] | undefined {
        return this.realGenericTypeIDs ? [...this.realGenericTypeIDs] : undefined;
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
    private lexicalEnvID: number;

    /**
     * @deprecated LexicalEnvType/Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；已持 TypeID 的调用方请用 number 重载或 {@link getOrCreate}。
     */
    constructor(lexicalEnv: LexicalEnvType, methodSignature: MethodSignature, realGenericTypes?: Type[]);
    constructor(lexicalEnvID: number, methodSignature: MethodSignature, realGenericTypeIDs?: number[]);
    constructor(lexicalEnvOrID: LexicalEnvType | number, methodSignature: MethodSignature, realGenericArgs?: Type[] | number[]) {
        super(methodSignature, realGenericArgs as Type[] | undefined);
        this.lexicalEnvID = typeof lexicalEnvOrID === 'number' ? lexicalEnvOrID : internChild(lexicalEnvOrID);
        this.hashCode = hashCombineU32(this.hashCode, this.lexicalEnvID);
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        super.forEachHeldTypeID(fn);
        forEachHeldTypeID(this.lexicalEnvID, fn);
    }

    /**
     * 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。
     * lexicalEnvID 为 ClosureType 的必传身份分量，置于第三参以兼容父类静态签名
     * （TS 要求子类静态方法签名可赋给父类静态方法签名）。
     */
    public static getOrCreate(methodSignature: MethodSignature, realGenericTypeIDs?: number[], lexicalEnvID?: number): number {
        if (lexicalEnvID === undefined) {
            throw new Error('ClosureType.getOrCreate: lexicalEnvID is required');
        }
        const candidate = new ClosureType(lexicalEnvID, methodSignature, realGenericTypeIDs);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        return tc.getOrCreateId(candidate);
    }

    public getLexicalEnv(): LexicalEnvType {
        return resolveChild(this.lexicalEnvID) as LexicalEnvType;
    }

    /** @internal */
    public equals(other: Type): boolean {
        if (!(other instanceof ClosureType) || !super.equals(other)) {
            return false;
        }
        return this.lexicalEnvID === other.lexicalEnvID;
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
    private realGenericTypeIDs?: number[];

    private tempSigID?: number;

    private readonly identitySigKey: number;

    /** @internal probe 比较载体（flyweight）。 */
    private static readonly probe = { sigKey: 0, ids: undefined as number[] | undefined };

    private static readonly SEED = hashString32('ClassType');

    /** @internal make 暂存（flyweight）——静态工厂的参数载体，仅 probe miss 消费。 */
    private static readonly stage = { sig: undefined as ClassSignature | undefined, ids: undefined as number[] | undefined, sigKey: 0, unclear: false };

    /** @internal preRoute 复用哨兵（flyweight）——恒值结果静态复用，命中结果可变复用（单线程，随取随用）。 */
    private static readonly ROUTE_MISS = { sigKey: -1, unclear: false, probeable: false };
    private static readonly routeHit = { sigKey: -1, unclear: false, probeable: true };
    private static readonly routeTempHit = { sigKey: -1, unclear: true, probeable: true };

    /**
     * @deprecated Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；实参已持 TypeID 的调用方请用 number[] 重载或 {@link getOrCreate}。
     */
    constructor(classSignature: ClassSignature, realGenericTypes?: Type[]);
    constructor(classSignature: ClassSignature, realGenericTypeIDs?: number[]);
    constructor(classSignature: ClassSignature, realGenericArgs?: Type[] | number[]);
    /** @internal probe miss 直通——签名路由结果预解析（probe 已算好，避免重复注册）。 */
    constructor(classSignature: ClassSignature, realGenericArgs: Type[] | number[] | undefined, preRoutedKey: number, preRoutedUnclear: boolean);
    constructor(classSignature: ClassSignature, realGenericArgs?: Type[] | number[], preRoutedKey?: number, preRoutedUnclear?: boolean) {
        super();
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (preRoutedKey !== undefined) {
            this.identitySigKey = preRoutedKey;
            if (preRoutedUnclear) {
                this.classSigID = -1;
                this.tempSigID = -preRoutedKey - 1;
            } else {
                this.classSigID = preRoutedKey;
                this.tempSigID = undefined;
            }
        } else if (classSignature.isUnclear()) {
            this.classSigID = -1;
            this.tempSigID = reg.tempClassSigCanonicalizer.register(classSignature);
            this.identitySigKey = -this.tempSigID - 1;
        } else {
            const existingId = reg.classSigCanonicalizer.getExistingId(classSignature);
            if (existingId !== -1) {
                this.classSigID = existingId;
            } else {
                logger.error(`ClassType: clear ClassSignature not interned — routing to temp defensively: ${classSignature.toString()}`);
                this.classSigID = -1;
                this.tempSigID = reg.tempClassSigCanonicalizer.register(classSignature);
            }
            this.identitySigKey = this.tempSigID !== undefined ? -this.tempSigID - 1 : this.classSigID;
        }
        if (typeof realGenericArgs?.[0] === 'number') {
            this.realGenericTypeIDs = [...(realGenericArgs as number[])];
        } else {
            this.realGenericTypeIDs = internChildren(realGenericArgs as Type[] | undefined);
        }
        this.hashCode = ClassType.computeHash(this.hashCode, this.identitySigKey, this.realGenericTypeIDs);
    }

    /** @internal 身份 hash 公式（构造器与 probe 的单一来源）。 */
    private static computeHash(seed: number, identitySigKey: number, realGenericTypeIDs?: number[]): number {
        let h = hashCombineU32(seed, identitySigKey);
        if (realGenericTypeIDs !== undefined) {
            h = hashCombineU32(h, realGenericTypeIDs.length);
            for (const id of realGenericTypeIDs) {
                h = hashCombineU32(h, id);
            }
        }
        return h;
    }

    /** @internal 身份字段比较唯一来源：equals 与 probeMatches 共用。 */
    private static identityMatches(sigKey: number, ids: number[] | undefined, otherSigKey: number, otherIDs: number[] | undefined): boolean {
        return sigKey === otherSigKey && typeIDArrayEquals(ids, otherIDs);
    }

    /** @internal probe matches——委托 identityMatches（与 equals 同字段集）。 */
    private static probeMatches(stored: Type, probe: { sigKey: number; ids?: number[] }): boolean {
        return stored instanceof ClassType && ClassType.identityMatches(stored.identitySigKey, stored.realGenericTypeIDs, probe.sigKey, probe.ids);
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof ClassType &&
            super.equals(other) &&
            ClassType.identityMatches(this.identitySigKey, this.realGenericTypeIDs, other.identitySigKey, other.realGenericTypeIDs)
        );
    }

    /**
     * 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。
     * 命中路径零分配（flyweight probe）；仅 clear 签名 formal 表 miss 的防御路由回 candidate。
     * bare-Promise 按 isUnclear 契约路由 temp 表（身份 key 仍为 formal 签名 ID，与既有行为一致）。
     */
    public static getOrCreate(classSignature: ClassSignature, realGenericTypeIDs?: number[]): number {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const route = ClassType.preRoute(classSignature);
        const barePromise = classSignature.getClassName() === PROMISE && realGenericTypeIDs === undefined;
        if (!route.probeable) {
            const candidate = new ClassType(classSignature, realGenericTypeIDs);
            return tc.getOrCreateId(candidate);
        }
        ClassType.probe.sigKey = route.sigKey;
        ClassType.probe.ids = realGenericTypeIDs;
        ClassType.stage.sig = classSignature;
        ClassType.stage.ids = realGenericTypeIDs;
        ClassType.stage.sigKey = route.sigKey;
        ClassType.stage.unclear = route.unclear;
        return tc.getOrCreateIdByKey(
            route.unclear || barePromise,
            ClassType.computeHash(ClassType.SEED, route.sigKey, realGenericTypeIDs),
            ClassType.probe,
            ClassType.probeMatches,
            ClassType.makeStaged
        );
    }

    /** @internal 静态工厂（非闭包）——每次 getOrCreate 零闭包分配；直通重载消费 preRoute 结果（unclear 分支反解 tempSigID，零注册）。 */
    private static makeStaged(): ClassType {
        return new ClassType(ClassType.stage.sig!, ClassType.stage.ids, ClassType.stage.sigKey, ClassType.stage.unclear);
    }

    /**
     * @internal 签名预路由（probe 与构造器共用）：返回 [identitySigKey, unclear]。
     * temp 侧经预注册取得身份 key（-tempSigID-1，register 幂等——同实例复用同一 ID，
     * 与 candidate 构造器的注册行为等价），temp 侧同样可 probe；
     * 仅 clear 签名 formal 表 miss（防御路由意外态）回 candidate。
     */
    private static preRoute(classSignature: ClassSignature): { sigKey: number; unclear: boolean; probeable: boolean } {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (classSignature.isUnclear()) {
            const tempSigID = reg.tempClassSigCanonicalizer.register(classSignature);
            ClassType.routeTempHit.sigKey = -tempSigID - 1;
            return ClassType.routeTempHit;
        }
        const existingId = reg.classSigCanonicalizer.getExistingId(classSignature);
        if (existingId !== -1) {
            ClassType.routeHit.sigKey = existingId;
            return ClassType.routeHit;
        }
        return ClassType.ROUTE_MISS;
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.getClassSignature().toString();
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        if (this.realGenericTypeIDs === undefined) {
            return;
        }
        for (const id of this.realGenericTypeIDs) {
            forEachHeldTypeID(id, fn);
        }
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
            // 纯读：已迁移（slot 置空）→ 替换记录直达 formal，不缓存不改字段。
            // 升级由推导器经工厂构造新值 + 写回持有者完成（不可变化演进），旧行保持原样待回收。
            const formalId = reg.tempClassSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.classSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
                    return formalSig;
                }
            }
        }
        throw new Error('ClassType has no signature');
    }

    /**
     * @deprecated 表内 canonical 行的身份字段不可后置变异（TY4/单轨不变式）。演进经
     * {@link ClassType.getOrCreate} 构造新值 + 写回持有者（{@link TypeInference.upgradeRetiredType} /
     * {@link TypeInference.refreshHolderType}）完成。
     */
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

    /** @internal Get the formal ClassSigID；temp-held 行（含已迁移）返回 -1 或经替换记录读出 formal 归宿（读侧视图，不物化字段）。 */
    public getClassSigID(): number {
        if (this.classSigID >= 0) {
            return this.classSigID;
        }
        if (this.tempSigID !== undefined) {
            return SignatureCanonicalizerRegistry.getInstance().tempClassSigCanonicalizer.getReplacement(this.tempSigID);
        }
        return -1;
    }

    /** @internal Get the temp sigID for the unresolved-signature registration. */
    public getTempSigID(): number | undefined {
        return this.tempSigID;
    }

    public getRealGenericTypes(): Type[] | undefined {
        return resolveChildren(this.realGenericTypeIDs);
    }

    public getRealGenericTypeIDs(): number[] | undefined {
        return this.realGenericTypeIDs !== undefined ? [...this.realGenericTypeIDs] : undefined;
    }

    /** @deprecated 身份字段不可后置变异——构造参数传入。 */
    public setRealGenericTypes(types: Type[] | undefined): void {
        this.realGenericTypeIDs = internChildren(types);
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        if (this.tempSigID !== undefined || this.classSigID === 0) {
            return true;
        }
        const sig = SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.get(this.classSigID);
        return sig !== undefined && sig.getClassName() === PROMISE && !this.getRealGenericTypes();
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        let temp = this.getClassSignature().toString();
        const realGenericTypes = this.getRealGenericTypes();
        if (realGenericTypes && realGenericTypes.length > 0) {
            temp += `<${realGenericTypes.map(t => t.toStringWithVisited(visited)).join(',')}>`;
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
    private baseTypeID: number;
    private dimension: number;
    private readonlyFlag?: boolean;

    /** @internal probe 比较载体（flyweight——模块级单例复用，命中路径零分配）。 */
    private static readonly probe = { base: 0, dimension: 0, readonly: false };

    private static readonly SEED = hashString32('ArrayType');

    /** @internal make 暂存（flyweight）——静态工厂的参数载体，仅 probe miss 消费。 */
    private static readonly stage = { base: 0, dimension: 0, readonly: undefined as boolean | undefined };

    /**
     * @deprecated Type 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；实参已持 TypeID 的调用方请用 number 重载或 {@link getOrCreate}。
     */
    constructor(baseType: Type, dimension: number, readonlyFlag?: boolean);
    constructor(baseTypeID: number, dimension: number, readonlyFlag?: boolean);
    constructor(baseTypeOrID: Type | number, dimension: number, readonlyFlag?: boolean) {
        super();
        this.baseTypeID = typeof baseTypeOrID === 'number' ? baseTypeOrID : internChild(baseTypeOrID);
        this.dimension = dimension;
        this.readonlyFlag = readonlyFlag;
        this.hashCode = ArrayType.computeHash(this.hashCode, this.baseTypeID, this.dimension, this.readonlyFlag);
    }

    /** @internal 身份 hash 公式（构造器单一来源）。 */
    private static computeHash(seed: number, baseTypeID: number, dimension: number, readonlyFlag?: boolean): number {
        let h = hashCombineU32(seed, baseTypeID);
        h = hashCombineU32(h, dimension);
        if (readonlyFlag === true) {
            h = hashCombineU32(h, 1);
        }
        return h;
    }

    /** @internal 身份字段比较唯一来源：equals 与 probeMatches 共用。 */
    private static identityMatches(
        baseTypeID: number,
        dimension: number,
        readonly: boolean,
        otherBaseTypeID: number,
        otherDimension: number,
        otherReadonly: boolean
    ): boolean {
        return baseTypeID === otherBaseTypeID && dimension === otherDimension && readonly === otherReadonly;
    }

    /** @internal probe matches——委托 identityMatches（与 equals 同字段集）。 */
    private static probeMatches(stored: Type, probe: { base: number; dimension: number; readonly: boolean }): boolean {
        return (
            stored instanceof ArrayType &&
            ArrayType.identityMatches(stored.baseTypeID, stored.dimension, stored.readonlyFlag === true, probe.base, probe.dimension, probe.readonly)
        );
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof ArrayType &&
            super.equals(other) &&
            ArrayType.identityMatches(
                this.baseTypeID,
                this.dimension,
                this.readonlyFlag === true,
                other.baseTypeID,
                other.dimension,
                other.readonlyFlag === true
            )
        );
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID。命中路径零分配（flyweight probe——3.1 后判定与归属同源）。 */
    public static getOrCreate(baseTypeID: number, dimension: number, readonlyFlag?: boolean): number {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        ArrayType.probe.base = baseTypeID;
        ArrayType.probe.dimension = dimension;
        ArrayType.probe.readonly = readonlyFlag === true;
        ArrayType.stage.base = baseTypeID;
        ArrayType.stage.dimension = dimension;
        ArrayType.stage.readonly = readonlyFlag;
        return tc.getOrCreateIdByKey(
            TypeUtils.isUnclear(baseTypeID),
            ArrayType.computeHash(ArrayType.SEED, baseTypeID, dimension, readonlyFlag),
            ArrayType.probe,
            ArrayType.probeMatches,
            ArrayType.makeStaged
        );
    }

    /** @internal 静态工厂（非闭包）——每次 getOrCreate 零闭包分配。 */
    private static makeStaged(): ArrayType {
        return new ArrayType(ArrayType.stage.base, ArrayType.stage.dimension, ArrayType.stage.readonly);
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        forEachHeldTypeID(this.baseTypeID, fn);
    }

    /**
     * Returns the base type of this array, such as `Any`, `Unknown`, `TypeParameter`, etc.
     * @returns The base type of array.
     */
    public getBaseType(): Type {
        return resolveChild(this.baseTypeID);
    }

    public getBaseTypeID(): number {
        return this.baseTypeID;
    }

    /** @deprecated 身份字段不可后置变异——构造参数传入（原 cpp 推导链活跃调用已迁移为构造新实例）。 */
    public setBaseType(newType: Type): void {
        this.baseTypeID = internChild(newType);
    }

    public getDimension(): number {
        return this.dimension;
    }

    /** @deprecated */
    public setReadonlyFlag(readonlyFlag: boolean): void {
        this.readonlyFlag = readonlyFlag;
    }

    public getReadonlyFlag(): boolean | undefined {
        return this.readonlyFlag;
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return TypeUtils.isUnclear(this.baseTypeID);
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>): string {
        const baseType = this.getBaseType();
        const strs: string[] = [];
        if (this.getReadonlyFlag()) {
            strs.push('readonly ');
        }
        if (baseType) {
            if (baseType instanceof UnionType || baseType instanceof IntersectionType) {
                strs.push('(' + baseType.toStringWithVisited(visited) + ')');
            } else {
                strs.push(baseType.toStringWithVisited(visited));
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
    private typeIDs: number[];
    private readonlyFlag?: boolean;

    /** @internal probe 比较载体（flyweight——模块级单例复用，命中路径零分配）。 */
    private static readonly probe = { ids: [] as number[], readonly: false };

    private static readonly SEED = hashString32('TupleType');

    /** @internal make 暂存（flyweight）——静态工厂的参数载体，仅 probe miss 消费。 */
    private static readonly stage = { ids: [] as number[], readonly: undefined as boolean | undefined };

    /**
     * @deprecated Type[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；成员已持 TypeID 的调用方请用 number[] 重载或 {@link getOrCreate}。
     */
    constructor(types: Type[], readonlyFlag?: boolean);
    constructor(typeIDs: number[], readonlyFlag?: boolean);
    constructor(types: Type[] | number[], readonlyFlag?: boolean) {
        super();
        if (typeof (types as number[])[0] === 'number') {
            this.typeIDs = [...(types as number[])];
        } else {
            this.typeIDs = (types as Type[]).map(t => internChild(t));
        }
        this.readonlyFlag = readonlyFlag;
        this.hashCode = TupleType.computeHash(this.hashCode, this.typeIDs, this.readonlyFlag);
    }

    /** @internal 身份 hash 公式（构造器单一来源）。 */
    private static computeHash(seed: number, typeIDs: number[], readonlyFlag?: boolean): number {
        let h = hashCombineU32(seed, typeIDs.length);
        for (const id of typeIDs) {
            h = hashCombineU32(h, id);
        }
        if (readonlyFlag === true) {
            h = hashCombineU32(h, 1);
        }
        return h;
    }

    /** @internal 身份字段比较唯一来源：equals 与 probeMatches 共用。 */
    private static identityMatches(ids: number[], readonly: boolean, otherIDs: number[], otherReadonly: boolean): boolean {
        return readonly === otherReadonly && typeIDArrayEquals(ids, otherIDs);
    }

    /** @internal probe matches——委托 identityMatches（与 equals 同字段集，保序成员 + readonly）。 */
    private static probeMatches(stored: Type, probe: { ids: number[]; readonly: boolean }): boolean {
        return stored instanceof TupleType && TupleType.identityMatches(stored.typeIDs, stored.readonlyFlag === true, probe.ids, probe.readonly);
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof TupleType &&
            super.equals(other) &&
            TupleType.identityMatches(this.typeIDs, this.readonlyFlag === true, other.typeIDs, other.readonlyFlag === true)
        );
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID。元组成员保序存储（位置语义）。命中路径零分配（flyweight probe——3.1 后判定与归属同源）。 */
    public static getOrCreate(typeIDs: number[], readonlyFlag?: boolean): number {
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        const ids = [...typeIDs];
        TupleType.probe.ids = ids;
        TupleType.probe.readonly = readonlyFlag === true;
        TupleType.stage.ids = ids;
        TupleType.stage.readonly = readonlyFlag;
        const unclear = ids.some(id => TypeUtils.isUnclear(id));
        return tc.getOrCreateIdByKey(
            unclear,
            TupleType.computeHash(TupleType.SEED, ids, readonlyFlag),
            TupleType.probe,
            TupleType.probeMatches,
            TupleType.makeStaged
        );
    }

    /** @internal 静态工厂（非闭包）——每次 getOrCreate 零闭包分配。 */
    private static makeStaged(): TupleType {
        return new TupleType(TupleType.stage.ids, TupleType.stage.readonly);
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        for (const id of this.typeIDs) {
            forEachHeldTypeID(id, fn);
        }
    }

    public getTypes(): Type[] {
        return this.typeIDs.map(id => resolveChild(id));
    }

    public getTypeIDs(): number[] {
        return [...this.typeIDs];
    }

    /** @deprecated */
    public setReadonlyFlag(readonlyFlag: boolean): void {
        this.readonlyFlag = readonlyFlag;
    }

    public getReadonlyFlag(): boolean | undefined {
        return this.readonlyFlag;
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return this.typeIDs.some(id => TypeUtils.isUnclear(id));
    }

    protected getTypeString(visited: Set<Type> = new Set<Type>()): string {
        const typesStr = this.getTypes().map(t => t.toStringWithVisited(visited)).join(', ');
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
    private originalTypeID: number;
    private name: string;
    private signature: AliasTypeSignature;
    protected modifiers?: number;
    private genericTypeIDs?: number[];
    private realGenericTypeIDs?: number[];

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        fn(this.originalTypeID);
        for (const id of this.genericTypeIDs ?? []) {
            forEachHeldTypeID(id, fn);
        }
        for (const id of this.realGenericTypeIDs ?? []) {
            forEachHeldTypeID(id, fn);
        }
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.name;
    }

    /**
     * @deprecated Type/GenericType[] 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；已持 TypeID 的调用方请用 ID 重载或 {@link getOrCreate}。
     */
    constructor(name: string, originalType: Type, signature: AliasTypeSignature, genericTypes?: GenericType[]);
    constructor(name: string, originalTypeID: number, signature: AliasTypeSignature, genericTypeIDs?: number[], realGenericTypeIDs?: number[]);
    constructor(
        name: string,
        originalTypeOrID: Type | number,
        signature: AliasTypeSignature,
        genericTypeArgs?: GenericType[] | number[],
        realGenericTypeIDs?: number[]
    ) {
        super();
        this.name = name;
        this.signature = signature;
        if (typeof originalTypeOrID === 'number') {
            this.originalTypeID = originalTypeOrID;
            this.genericTypeIDs = genericTypeArgs !== undefined ? [...(genericTypeArgs as number[])] : undefined;
            this.realGenericTypeIDs = realGenericTypeIDs !== undefined ? [...realGenericTypeIDs] : undefined;
        } else {
            this.originalTypeID = internChild(originalTypeOrID);
            this.genericTypeIDs = (genericTypeArgs as GenericType[] | undefined)?.map(t => internChild(t));
        }
        this.recomputeIdentity();
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(
        name: string,
        originalTypeID: number,
        signature: AliasTypeSignature,
        genericTypeIDs?: number[],
        realGenericTypeIDs?: number[]
    ): number {
        const candidate = new AliasType(name, originalTypeID, signature, genericTypeIDs, realGenericTypeIDs);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        return tc.getOrCreateId(candidate);
    }

    /** 值语义身份：name + 签名投影 + 声明体 ID + 实参 ID 组合（覆盖基类默认种子）。 */
    private recomputeIdentity(): void {
        let h = hashCombineU32(hashCombineU32(this.hashCode, hashString32(this.name)), this.signature.getHashCode());
        h = hashCombineU32(h, this.originalTypeID);
        if (this.realGenericTypeIDs !== undefined) {
            h = hashCombineU32(h, this.realGenericTypeIDs.length);
            for (const id of this.realGenericTypeIDs) {
                h = hashCombineU32(h, id);
            }
        }
        this.hashCode = h;
    }

    public getName(): string {
        return this.name;
    }

    /** @deprecated 身份字段不可后置变异——演进经工厂构造新值（{@link getOrCreate}）+ 持有点写回（原 ID > 0 的 formal 新行）。 */
    public setOriginalType(type: Type): void {
        this.originalTypeID = internChild(type);
    }

    /**
     * 从声明处获取最新 Type：按实例自带的声明签名定位声明方法，查其 body 的 aliasTypeMap
     * 取同名最新实例（演进已写回声明处 map）。持有者手中的旧快照（演进前的 temp 行实例）
     * 经此取到演进后的 canonical 实例；声明处无更新（或定位失败）时返回 this 自身。
     * 仅在消费点显式调用，不修改 this——各推导路径独立取值，与泛型/union 的上下文相关演进正交。
     */
    public getLatestFromDeclaration(): AliasType {
        const declMethod = SignatureCanonicalizerRegistry.getInstance().getMethodBySig(this.getSignature().getDeclaringMethodSignature());
        return declMethod?.getBody()?.getAliasTypeByName(this.getName()) ?? this;
    }

    public getOriginalType(): Type {
        if (TypeUtils.isUnclear(this.originalTypeID)) {
            const latest = this.getLatestFromDeclaration();
            if (latest !== this) {
                return latest.getOriginalType();
            }
        }
        return resolveChild(this.originalTypeID);
    }

    /** @internal */
    public getOriginalTypeID(): number {
        return this.originalTypeID;
    }

    public isUnclearWithVisited(_visited: UnclearVisited): boolean {
        return TypeUtils.isUnclear(this.originalTypeID);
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

    /** @deprecated 身份字段不可后置变异——构造参数传入。 */
    public setGenericTypes(genericTypes: GenericType[]): void {
        this.genericTypeIDs = genericTypes.map(t => internChild(t));
        this.recomputeIdentity();
    }

    public getGenericTypes(): GenericType[] | undefined {
        return this.genericTypeIDs?.map(id => resolveChild(id) as GenericType);
    }

    public getGenericTypeIDs(): number[] | undefined {
        return this.genericTypeIDs !== undefined ? [...this.genericTypeIDs] : undefined;
    }

    public getGenericTypeIDWithName(name: string): number | undefined {
        if (this.genericTypeIDs === undefined) {
            return undefined;
        }
        for (const id of this.genericTypeIDs) {
            const gTypeName = (resolveChild(id) as GenericType).getName();
            if (gTypeName === name) {
                return id;
            }
        }
        return undefined;
    }

    /** @deprecated 身份字段不可后置变异——构造参数传入。 */
    public setRealGenericTypes(realGenericTypes: Type[]): void {
        this.realGenericTypeIDs = realGenericTypes.map(t => internChild(t));
        this.recomputeIdentity();
    }

    public getRealGenericTypes(): Type[] | undefined {
        return this.realGenericTypeIDs?.map(id => resolveChild(id));
    }

    /** @internal */
    public getRealGenericTypeIDs(): number[] | undefined {
        return this.realGenericTypeIDs !== undefined ? [...this.realGenericTypeIDs] : undefined;
    }

    /** @internal */
    public equals(other: Type): boolean {
        return (
            other instanceof AliasType &&
            super.equals(other) &&
            this.name === other.name &&
            this.signature.getHashCode() === other.signature.getHashCode() &&
            this.originalTypeID === other.originalTypeID &&
            typeIDArrayEquals(this.realGenericTypeIDs, other.realGenericTypeIDs)
        );
    }
}

export class GenericType extends Type {
    private name: string;
    private defaultTypeID?: number;
    private constraintID?: number;
    private index: number = 0;

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        if (this.defaultTypeID !== undefined) {
            forEachHeldTypeID(this.defaultTypeID, fn);
        }
        if (this.constraintID !== undefined) {
            forEachHeldTypeID(this.constraintID, fn);
        }
    }

    protected canParticipateInCycle(): boolean {
        return true;
    }

    protected getDisplayNameForCycle(): string {
        return this.name;
    }

    /**
     * @deprecated Type 入参形式仅兼容期保留——构造产物非 canonical（不占表行）；已持 TypeID 的调用方请用 number 重载或 {@link getOrCreate}。
     */
    constructor(name: string, defaultType?: Type, constraint?: Type, index?: number);
    constructor(name: string, defaultTypeID?: number, constraintID?: number, index?: number);
    constructor(name: string, defaultTypeOrID?: Type | number, constraintOrID?: Type | number, index?: number) {
        super();
        this.name = name;
        this.defaultTypeID = typeof defaultTypeOrID === 'number' ? defaultTypeOrID : defaultTypeOrID !== undefined ? internChild(defaultTypeOrID) : undefined;
        this.constraintID = typeof constraintOrID === 'number' ? constraintOrID : constraintOrID !== undefined ? internChild(constraintOrID) : undefined;
        this.index = index ?? 0;
        let h = hashCombineU32(this.hashCode, hashString32(this.name));
        h = hashCombineOptionalU32(h, this.defaultTypeID);
        h = hashCombineOptionalU32(h, this.constraintID);
        this.hashCode = hashCombineU32(h, this.index);
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(name: string, defaultTypeID?: number, constraintID?: number, index: number = 0): number {
        const candidate = new GenericType(name, defaultTypeID, constraintID, index);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        return tc.getOrCreateId(candidate);
    }

    public getName(): string {
        return this.name;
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
        if (this.defaultTypeID !== other.defaultTypeID) {
            return false;
        }
        return this.constraintID === other.constraintID;
    }

    public getDefaultType(): Type | undefined {
        return this.defaultTypeID !== undefined ? resolveChild(this.defaultTypeID) : undefined;
    }

    /** @internal */
    public getDefaultTypeID(): number | undefined {
        return this.defaultTypeID;
    }

    /** @deprecated 身份字段不可后置变异（防 canonical hash 脱节）——演进经工厂构造新值（{@link getOrCreate}）+ 持有点写回。 */
    public setDefaultType(type: Type): void {
        this.defaultTypeID = type !== undefined ? internChild(type) : undefined;
    }

    public getConstraint(): Type | undefined {
        return this.constraintID !== undefined ? resolveChild(this.constraintID) : undefined;
    }

    /** @internal */
    public getConstraintID(): number | undefined {
        return this.constraintID;
    }

    /** @deprecated 身份字段不可后置变异（防 canonical hash 脱节）——构造参数传入。 */
    public setConstraint(type: Type): void {
        this.constraintID = type !== undefined ? internChild(type) : undefined;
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
        const constraint = this.getConstraint();
        if (constraint) {
            str += ' extends ' + constraint.toStringWithVisited(visited);
        }
        const defaultType = this.getDefaultType();
        if (defaultType) {
            str += ' = ' + defaultType.toStringWithVisited(visited);
        }
        return str;
    }
}

export abstract class AnnotationType extends Type {
    private originType: string;

    private static instanceSeq = 0;
    private readonly instanceID: number = ++AnnotationType.instanceSeq;

    protected constructor(originType: string) {
        super();
        this.originType = originType;
        this.hashCode = hashCombineU32(this.hashCode, this.instanceID);
    }

    public getOriginType(): string {
        return this.originType;
    }

    public equals(other: Type): boolean {
        return this === other;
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
    private readonly namespaceSignature: NamespaceSignature;

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(namespaceSignature: NamespaceSignature): number {
        const candidate = new AnnotationNamespaceType(namespaceSignature.getNamespaceName(), namespaceSignature);
        return internChild(candidate);
    }

    public getNamespaceSignature(): NamespaceSignature {
        return this.namespaceSignature;
    }

    constructor(originType: string, namespaceSignature: NamespaceSignature) {
        super(originType);
        this.namespaceSignature = namespaceSignature;
        this.hashCode = hashCombineU32(hashString32('AnnotationNamespaceType'), namespaceSignature.getHashCode());
    }

    public equals(other: Type): boolean {
        if (!(other instanceof AnnotationNamespaceType)) {
            return false;
        }
        return this.namespaceSignature.equals(other.namespaceSignature);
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
    private closures: Local[] | Local;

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
        if (closures === undefined || closures.length === 0) {
            this.closures = [];
        } else if (closures.length === 1) {
            this.closures = closures[0];
        } else {
            this.closures = closures;
        }
        this.identitySigKey = this.tempSigID !== undefined ? -this.tempSigID - 1 : this.nestedMethodSigID;
        this.hashCode = hashCombineU32(this.hashCode, this.identitySigKey);
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(nestedMethod: MethodSignature, closures?: Local[]): number {
        const candidate = new LexicalEnvType(nestedMethod, closures);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        return tc.getOrCreateId(candidate);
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
            // 纯读：已迁移 → 替换记录直达 formal，不缓存不改字段。
            const formalId = reg.tempMethodSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.methodSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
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
        const closures = this.closures;
        return Array.isArray(closures) ? closures : [closures];
    }

    public addClosure(closure: Local): void {
        const closures = this.closures;
        if (Array.isArray(closures)) {
            closures.push(closure);
            return;
        }
        this.closures = [closures, closure];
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
        this.hashCode = hashCombineU32(this.hashCode, this.identitySigKey);
    }

    /** 构造并注册为 canonical 单实例（同值幂等），返回其 TypeID；canonical 实例经 resolveChild(id) 反查。 */
    public static getOrCreate(signature: FieldSignature, constant?: Constant): number {
        const candidate = new EnumValueType(signature, constant);
        const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
        return tc.getOrCreateId(candidate);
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
            // 纯读：已迁移 → 替换记录直达 formal，不缓存不改字段。
            const formalId = reg.tempFieldSigCanonicalizer.getReplacement(this.tempSigID);
            if (formalId !== -1) {
                const formalSig = reg.fieldSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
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
