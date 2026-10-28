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

import type { Type } from '../base/Type';
import { Canonicalizer } from '../../utils/Canonicalizer';
import { Canonicalizable } from './SignatureCanonicalizer';

/**
 * Type 规范化器：为 Type 实例提供值语义去重与稠密 TypeID 分配。
 *
 * 相同值的 Type（按 getHashCode + equals 判等）获得同一个 canonical 实例与同一个 TypeID。
 * TypeID 的符号区分两个存储空间，归属由元素的`isUnclear()` 决定：
 *
 * - formal 表：clear 类型，ID 从 1 起连续编号
 * - temp 表：unclear 类型（类型推导时被替换），ID 为 0, -1, -2, ... 其中 `0` 恒为 DEFAULT（构造注入的默认实例，通常是 UnknownType），可安全用作持有点的初始值与反查失败的降级目标
 *
 * 主要入口：
 * - {@link getOrCreateId}：注册并返回 TypeID（同值幂等）
 * - {@link getExistingId}：只查不建，未注册返回 null
 * - {@link get}：按 TypeID 反查 canonical 实例（含 `get(0)`）
 *
 * temp 条目附带 useCount 引用计数（{@link incUse}/{@link decUse}），供推导轮末回收无引用的 unclear 条目；DEFAULT 条目（ID 0）构造时锚定了一条引用，不会被回收。
 *
 * @template T - Type 元素，须实现 {@link Canonicalizable}
 */
export class TypeCanonicalizer<T extends Type & Canonicalizable> {
    private readonly formalInner: Canonicalizer<T> = new Canonicalizer<T>(
        (t: T) => t.getHashCode(),
        (a: T, b: T) => a.equals(b)
    );

    private readonly tempInner: Canonicalizer<T> = new Canonicalizer<T>(
        (t: T) => t.getHashCode(),
        (a: T, b: T) => a.equals(b)
    );

    private readonly defaultInstance: T;

    private useCounts = new Int32Array(1024);

    constructor(defaultInstance: T) {
        this.defaultInstance = defaultInstance;
        this.internDefault();
    }

    private internDefault(): void {
        const defaultID = this.getOrCreateId(this.defaultInstance);
        // 锚定：default type 是持有点初始态与 stale 反查的降级目标，生命周期必须与表本身一致，以表自身为引用者登记一条使用信息，使其 useCount > 0 恒成立，恒不满足轮末回收条件。
        this.incUse(defaultID);
    }

    /**
     * Get (or create) the TypeID for a type, routed by its `isUnclear()` result:
     * clear → formal positive ID, unclear → temp non-positive ID.
     */
    public getOrCreateId(type: T): number {
        if (type.isUnclear()) {
            const idx = this.tempInner.getId(type);
            this.ensureUseCapacity(idx);
            // idx 0 (DEFAULT row) must yield +0, not -0: Object.is distinguishes them and downstream consumers (tests, maps, JSON) compare with ===.
            return idx === 0 ? 0 : -idx;
        }
        return this.formalInner.getId(type) + 1;
    }

    /**
     * Query the TypeID of a type without registering it.
     * Returns null when unregistered.
     */
    public getExistingId(type: T): number | null {
        if (type.isUnclear()) {
            const idx = this.tempInner.getExistingId(type);
            if (idx === -1) {
                return null;
            }
            return idx === 0 ? 0 : -idx;
        }
        const id = this.formalInner.getExistingId(type);
        return id === -1 ? null : id + 1;
    }

    /** Resolve a TypeID back to its canonical instance. */
    public get(typeID: number): T | undefined {
        if (typeID > 0) {
            return this.formalInner.get(typeID - 1);
        }
        return this.tempInner.get(-typeID);
    }

    /** Total registered entries across both tables. */
    public size(): number {
        return this.formalInner.size() + this.tempInner.size();
    }

    public formalSize(): number {
        return this.formalInner.size();
    }

    public tempSize(): number {
        return this.tempInner.size();
    }

    /** Increment the useCount of a temp entry (ID <= 0). No-op for formal IDs (formal entries are never collected, so they carry no count). */
    public incUse(typeID: number): void {
        if (typeID <= 0) {
            this.useCounts[-typeID]++;
        }
    }

    /** Decrement the useCount of a temp entry (ID <= 0). No-op for formal IDs. */
    public decUse(typeID: number): void {
        if (typeID <= 0) {
            this.useCounts[-typeID]--;
        }
    }

    /** Read the useCount of a temp entry (always 0 for formal IDs). */
    public getUseCount(typeID: number): number {
        return typeID <= 0 ? this.useCounts[-typeID] : 0;
    }

    /** Clear both tables and reset use counts, then restore the DEFAULT anchor. */
    public clear(): void {
        this.formalInner.clear();
        this.tempInner.clear();
        this.useCounts = new Int32Array(1024);
        this.internDefault();
    }

    /**
     * 扩容。唯一调用点是 getOrCreateId 的 temp 分支（分配即扩容）——维护"计数表覆盖全部已分配 temp idx"的不变式，使 incUse/decUse/getUseCount 界内安全。
     * 快速路径一次下标比较；慢路径翻倍扩容（主流几何增长，摊还 O(1)）。
     */
    private ensureUseCapacity(requiredIdx: number): void {
        if (requiredIdx < this.useCounts.length) {
            return;
        }
        const newLength = Math.max(this.useCounts.length * 2, requiredIdx + 1);
        const next = new Int32Array(newLength);
        next.set(this.useCounts);
        this.useCounts = next;
    }
}
