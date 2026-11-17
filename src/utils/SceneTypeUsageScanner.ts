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

import { SignatureCanonicalizerRegistry } from '../core/common/SignatureCanonicalizerRegistry';
import { expandHeldTypeIDs } from '../core/base/Type';
import type { ArkBody } from '../core/model/ArkBody';
import type { ArkMethod } from '../core/model/ArkMethod';

/**
 * Type 使用扫描（阶段边界扫描式 mark-sweep 的收集-计数一体实现）。
 *
 * 三个通道全部经注册表枚举，对 scene 做一次全量遍历，结果直接回填 TypeCanonicalizer
 * 计数表（无 Set 中间产物——引用次数天然累计）：
 * - ① 模型通道：classSigCanonicalizer.getModels() 枚举全部 ArkClass（顶层/嵌套/
 *   namespace/匿名/局部/SDK/default/dummyMain 一网打尽），收集模型层持有
 *   （realTypeIDs/genericsTypeIDs）；
 * - ② 签名通道：8 个签名表全行统一循环（formal 五表 + temp 三表——stub 签名的
 *   唯一到达路径），无特判零分支，无 Type 持有的签名行经 getHeldTypeIDs 返回
 *   undefined 自然零贡献；
 * - ③ Value 通道：methodSigCanonicalizer.getModels() 枚举全部 ArkMethod，方法体
 *   内 locals/usedGlobals/stmts 的 Value 经统一的 getHeldTypeIDs() 收集
 *   （Value 层不感知类型嵌套——整树由 Type 层接口展开）；aliasTypeMap 值持
 *   Type 实例，经 getExistingId 值查询收集。
 *
 * 计数语义：count = 该类型在全部持有者的类型树展开中的出现次数；
 * count 0 ⟺ scene 未实际使用（4.4b sweep 的删除判据）。
 */
export function collectTypeUsage(): void {
    const registry = SignatureCanonicalizerRegistry.getInstance();
    const tc = registry.typeCanonicalizer;
    tc.resetUseCounts();
    const addAll = (ids: number[] | undefined): void => {
        if (ids !== undefined) {
            for (const id of ids) {
                tc.addUse(id);
            }
        }
    };
    collectFromSigRows(registry.fileSigCanonicalizer.size(), i => registry.fileSigCanonicalizer.get(i), addAll);
    collectFromSigRows(registry.classSigCanonicalizer.size(), i => registry.classSigCanonicalizer.get(i), addAll);
    collectFromSigRows(registry.namespaceSigCanonicalizer.size(), i => registry.namespaceSigCanonicalizer.get(i), addAll);
    collectFromSigRows(registry.fieldSigCanonicalizer.size(), i => registry.fieldSigCanonicalizer.get(i), addAll);
    collectFromSigRows(registry.methodSigCanonicalizer.size(), i => registry.methodSigCanonicalizer.get(i), addAll);
    collectFromSigRows(registry.tempClassSigCanonicalizer.totalRegistered(), i => registry.tempClassSigCanonicalizer.get(i), addAll);
    collectFromSigRows(registry.tempMethodSigCanonicalizer.totalRegistered(), i => registry.tempMethodSigCanonicalizer.get(i), addAll);
    collectFromSigRows(registry.tempFieldSigCanonicalizer.totalRegistered(), i => registry.tempFieldSigCanonicalizer.get(i), addAll);

    for (const arkClass of registry.classSigCanonicalizer.getModels()) {
        addAll(arkClass.getHeldTypeIDs());
    }

    for (const method of registry.methodSigCanonicalizer.getModels()) {
        collectFromMethod(method, addAll);
    }
}

function collectFromMethod(method: ArkMethod, addAll: (ids: number[] | undefined) => void): void {
    addAll(method.getHeldTypeIDs());
    const body = method.getBody();
    if (!body) {
        return;
    }
    collectFromBody(body, addAll);
}

function collectFromBody(body: ArkBody, addAll: (ids: number[] | undefined) => void): void {
    body.getLocals().forEach(local => addAll(local.getHeldTypeIDs()));
    body.getAliasTypeMapIDs()?.forEach(([aliasTypeID]) => {
        addAll(expandHeldTypeIDs(aliasTypeID));
    });
    body.getUsedGlobals()?.forEach(value => addAll(value.getHeldTypeIDs()));
    const cfg = body.getCfg();
    if (!cfg) {
        return;
    }
    for (const stmt of cfg.getStmts()) {
        for (const value of stmt.getDefAndUses()) {
            addAll(value.getHeldTypeIDs());
        }
    }
}

interface TypeIDHoldingRow {
    getHeldTypeIDs(): number[] | undefined;
}

function collectFromSigRows(rowCount: number, getRow: (index: number) => TypeIDHoldingRow | undefined, addAll: (ids: number[] | undefined) => void): void {
    for (let i = 0; i < rowCount; i++) {
        const row = getRow(i);
        if (row !== undefined) {
            addAll(row.getHeldTypeIDs());
        }
    }
}

/**
 * 消费当前计数表生成一行观测摘要（须在 collectTypeUsage 之后调用）：
 * 两表 used/unused + orphan-formal-held-temp（计数 0 的 formal 行树内引用的、
 * 计数 0 的 temp 子数——被孤儿 formal 牵连的钉活量，4.4b 后随父一起释放）。
 */
export function getTypeUsageSummary(phase: string): string {
    const tc = SignatureCanonicalizerRegistry.getInstance().typeCanonicalizer;
    const formalTotal = tc.formalSize();
    const tempTotal = tc.tempSize();
    let formalUsed = 0;
    for (let id = 1; id <= formalTotal; id++) {
        if (tc.getUseCount(id) > 0) {
            formalUsed++;
        }
    }
    let tempUsed = 0;
    let tempTombstones = 0;
    for (let idx = 0; idx < tempTotal; idx++) {
        const typeID = idx === 0 ? 0 : -idx;
        if (tc.get(typeID) === undefined) {
            tempTombstones++;
            continue;
        }
        if (tc.getUseCount(typeID) > 0) {
            tempUsed++;
        }
    }
    const orphanHeldTemp = new Set<number>();
    for (let id = 1; id <= formalTotal; id++) {
        if (tc.getUseCount(id) > 0) {
            continue;
        }
        const held = tc.get(id)?.getHeldTypeIDs();
        if (held !== undefined) {
            for (const childID of held) {
                if (childID <= 0 && tc.getUseCount(childID) === 0) {
                    orphanHeldTemp.add(childID);
                }
            }
        }
    }
    return `[TypeUsage] ${phase}: formal ${formalTotal} (used ${formalUsed}, unused ${formalTotal - formalUsed}), temp ${tempTotal} (used ${tempUsed}, unused ${tempTotal - tempUsed - tempTombstones}, tombstones ${tempTombstones}), orphan-formal-held-temp ${orphanHeldTemp.size}`;
}
