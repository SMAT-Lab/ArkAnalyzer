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

import { UnknownType } from '../base/Type';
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
 * - temp 表：unclear 类型（类型推导时被替换），ID 为 0, -1, -2, ... 其中 `0` 恒为 DEFAULT（构造注入的实例，UnknownType），可安全用作持有点的初始值与反查失败的降级目标
 *
 * 主要入口：
 * - {@link getOrCreateId}：注册并返回 TypeID（同值幂等）
 * - {@link getExistingId}：只查不建，未注册返回 null
 * - {@link get}：按 TypeID 反查 canonical 实例（含 `get(0)`）
 * - {@link getDefaultID}：DEFAULT 行的 TypeID（持有点初始态/降级目标的 ID 形态入口）
 *
 * 计数（{@link addUse}/{@link resetUseCounts}）为**扫描回填的实际使用计数**：
 * count = 该类型在全部持有者的类型树展开中的出现次数（count 0 ⟺ scene 未实际使用——sweep 的删除判据）。
 * 计数数组惰性存在——仅 {@link resetUseCounts}（集中计数统计入口）按两表当前长度重建并锚定 DEFAULT（count = 1 锚定 + N 真实出现）。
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

    private readonly defaultID: number;

    private tempCounts?: Int32Array;
    private formalCounts?: Int32Array;

    constructor(defaultInstance: T) {
        this.defaultID = this.internDefault(defaultInstance);
    }

    /** Register the DEFAULT row as temp row 0. Called at construction and by {@link clear}. */
    private internDefault(defaultInstance: T): number {
        return this.getOrCreateId(defaultInstance);
    }

    /**
     * DEFAULT 行的 TypeID（temp 首行锚定，恒为 0）。持有点初始态与降级目标的 ID 形态入口——
     * 用于替代散落各处获取 defaultType 的点（字面量 0 / UnknownType.getInstance()）。
     */
    public getDefaultID(): number {
        return this.defaultID;
    }

    /**
     * Get (or create) the TypeID for a type, routed by its `isUnclear()` result:
     * clear → formal positive ID, unclear → temp non-positive ID.
     */
    public getOrCreateId(type: T): number {
        if (type.isUnclear()) {
            const idx = this.tempInner.getId(type);
            // idx 0 (DEFAULT row) must yield +0, not -0.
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

    /**
     * Probe-and-miss registration with flyweight matching (hit path zero allocation).
     * `unclear` routes the target table (caller's isUnclear result); `hashCode` must
     * equal the hash of the value the matcher represents AND of the `make` product
     * (same formula, single source of truth per Type class).
     */
    public getOrCreateIdByKey<M>(
        unclear: boolean,
        hashCode: number,
        matcher: M,
        matches: (stored: T, matcher: M) => boolean,
        make: () => T
    ): number {
        if (unclear) {
            const idx = this.tempInner.getIdByKey(hashCode, matcher, matches, make);
            return idx === 0 ? 0 : -idx;
        }
        return this.formalInner.getIdByKey(hashCode, matcher, matches, make) + 1;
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

    /** 扫描回填的实际使用计数 +1（formal 正 ID / temp 非正 ID 双侧）。 */
    public addUse(typeID: number): void {
        if (typeID > 0) {
            this.formalCounts![typeID - 1]++;
        } else {
            this.tempCounts![-typeID]++;
        }
    }

    /** 集中计数统计入口，并锚定 DEFAULT（tempCounts[0] = 1（保证 DEFAULT 恒不满足 sweep 的 count===0 判据）。 */
    public resetUseCounts(): void {
        this.tempCounts = new Int32Array(this.tempInner.size());
        this.formalCounts = new Int32Array(this.formalInner.size());
        this.tempCounts[0] = 1;
    }

    /** Read the scan-time use count of an entry. */
    public getUseCount(typeID: number): number {
        if (typeID > 0) {
            return this.formalCounts !== undefined ? this.formalCounts[typeID - 1] : 0;
        }
        return this.tempCounts !== undefined ? this.tempCounts[-typeID] : 0;
    }

    /** 计数是否已初始化（resetUseCounts 是否已运行过）——Validator 的锚定校验据此条件化。 */
    public hasUseCounts(): boolean {
        return this.tempCounts !== undefined;
    }

    /**
     * Sweep the temp table: removeAt every entry whose scan-time use count is 0
     * (no holder in the scene references it). Tombstone semantics: the ID is never
     * recycled; get(tombstoneID) returns undefined from now on.
     *
     * The formal table is intentionally NOT swept: dead-ID non-reuse guarantees a
     * same-value candidate never hash-matches a formal row holding dead child IDs,
     * and count==0 guarantees no resolveChild consumer — such rows are unreachable
     * orphans that stay resident until dispose, at a steady ~0.3% (evolution
     * remnants that cannot be eliminated at the source).
     *
     * Safety: DEFAULT (temp idx 0) is anchored by resetUseCounts (count >= 1) and
     * skipped defensively. Clear singletons (1..11) and Builtin stubs live in the
     * formal table and are untouched by design.
     *
     * @returns number of removed rows
     */
    public sweepTemp(): number {
        if (!this.hasUseCounts()) {
            return 0;
        }
        let removed = 0;
        const total = this.tempInner.size();
        for (let idx = 1; idx < total; idx++) {
            if (this.tempCounts![idx] === 0 && this.tempInner.get(idx) !== undefined) {
                this.tempInner.removeAt(idx);
                removed++;
            }
        }
        return removed;
    }

    /**
     * @internal 仅供 registry dispose 前清空（旧对象整体丢弃；新代经 internDefaults 重建恒定 ID 布局，
     * 单例静态缓存跨代幂等命中）。直接调用后复用时，单例静态缓存指向的行已不存在且不自动失效。
     */
    public clear(): void {
        this.formalInner.clear();
        this.tempInner.clear();
        this.tempCounts = undefined;
        this.formalCounts = undefined;
        this.internDefault(new UnknownType() as unknown as T);
    }
}
