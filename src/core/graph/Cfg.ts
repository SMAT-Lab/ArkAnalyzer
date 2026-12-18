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

import { DefUseChain } from '../base/DefUseChain';
import { Local } from '../base/Local';
import { Stmt } from '../base/Stmt';
import { ArkError, ArkErrorCode } from '../common/ArkError';
import { ArkMethod } from '../model/ArkMethod';
import { BasicBlock } from './BasicBlock';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';
import { ArkStaticInvokeExpr } from '../base/Expr';
import { EMPTY_STMTS, Value } from '../base/Value';
import { ValueAsserts } from '../../utils/ValueAsserts';
import { AbstractFieldRef, GlobalRef } from '../base/Ref';
import { CompactMap } from '../../utils/HighPerfUtils/CompactMap';
import { CompactSet } from '../../utils/HighPerfUtils/CompactSet';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'BasicBlock');
const defUseStmtUsesScratch: Value[] = [null as unknown as Value];
const defUseChainUsesScratch: Value[] = [null as unknown as Value];
// Frozen shared empty: production CFGs normally never build def-use chains.
const EMPTY_DEF_USE_CHAINS: DefUseChain[] = Object.freeze([]) as unknown as DefUseChain[];

/**
 * @category core/graph
 */
export class Cfg {
    private blocks?: CompactSet<BasicBlock> | BasicBlock;
    private startingStmt!: Stmt;

    private defUseChains?: DefUseChain[];
    private declaringMethod!: ArkMethod;

    constructor() {
        this.blocks = undefined;
    }

    /**
     * @deprecated Use `stmt.block` for the owning block, or iterate `getBlocks()` for the whole view.
     * This now rebuilds the map on every call and keeps no resident cache.
     */
    public getStmtToBlock(): Map<Stmt, BasicBlock> {
        const stmtToBlock = new Map<Stmt, BasicBlock>();
        this.forEachBlock(block => {
            const stmts = block.getStmts();
            for (let i = 0; i < stmts.length; i++) {
                stmtToBlock.set(stmts[i], block);
            }
        });
        return stmtToBlock;
    }

    public getStmts(): Stmt[] {
        const blocks = this.blocks;
        if (blocks === undefined) {
            return EMPTY_STMTS;
        }
        const stmts: Stmt[] = [];
        // 性能敏感：不要改成 forEachBlock 回调。getStmts 在构建/推理期被每个方法频繁调用，
        // 回调方式实测使 buildScene 从 ~63s 退化到 133s+。
        if (blocks instanceof BasicBlock) {
            const blockStmts = blocks.getStmts();
            for (let i = 0; i < blockStmts.length; i++) {
                stmts.push(blockStmts[i]);
            }
            return stmts;
        }
        for (const block of blocks) {
            const blockStmts = block.getStmts();
            for (let i = 0; i < blockStmts.length; i++) {
                stmts.push(blockStmts[i]);
            }
        }
        return stmts;
    }

    /**
     * Inserts toInsert in the basic block in CFG after point.
     * @param toInsert
     * @param point
     * @returns The number of successfully inserted statements
     */
    public insertAfter(toInsert: Stmt | Stmt[], point: Stmt): number {
        const block = point.block;
        if (!block) {
            return 0;
        }

        return block.insertAfter(toInsert, point);
    }

    /**
     * Inserts toInsert in the basic block in CFG befor point.
     * @param toInsert
     * @param point
     * @returns The number of successfully inserted statements
     */
    public insertBefore(toInsert: Stmt | Stmt[], point: Stmt): number {
        const block = point.block;
        if (!block) {
            return 0;
        }

        return block.insertBefore(toInsert, point);
    }

    /**
     * Removes the given stmt from the basic block in CFG.
     * @param stmt
     * @returns
     */
    public remove(stmt: Stmt): void {
        const block = stmt.block;
        if (!block) {
            return;
        }
        block.remove(stmt);
    }

    /**
     * @deprecated Statements are stamped with their owning block by {@link BasicBlock} mutations;
     * this method only refreshes that stamp and invalidates the derived view.
     */
    public updateStmt2BlockMap(block: BasicBlock, changed?: Stmt | Stmt[]): void {
        if (!changed) {
            for (const stmt of block.getStmts()) {
                stmt.block = block;
            }
        } else if (changed instanceof Stmt) {
            changed.block = block;
        } else {
            for (const insert of changed) {
                insert.block = block;
            }
        }
    }

    /**
     * @internal Registers a block that is already bound to this CFG.
     */
    public registerBlock(block: BasicBlock): void {
        this.blocks = this.withAddedBlock(this.blocks, block);
    }

    /**
     * @deprecated Pass the owning CFG to the {@link BasicBlock} constructor; blocks are registered automatically.
     */
    public addBlock(block: BasicBlock): void {
        this.blocks = this.withAddedBlock(this.blocks, block);
        block.setCfg(this);

        for (const stmt of block.getStmts()) {
            stmt.block = block;
        }
    }

    /**
     * Binds the given blocks to this Cfg. Statement ownership (`stmt.block`) is maintained by the
     * {@link BasicBlock} mutation methods and is not re-stamped here.
     * @param blocks
     * @param _resetStmtToBlock Deprecated and ignored.
     */
    public setBlocks(blocks: Set<BasicBlock>, _resetStmtToBlock: boolean = true): void {
        this.blocks = this.normalizeBlockSet(blocks);
        this.forEachBlock(block => {
            if (block.getCfg() !== this) {
                block.setCfg(this);
            }
        });
    }

    /** 返回把 block 加入存储后的新值（undefined → 单值、单值 → CompactSet、CompactSet → add）。不会直接写入 blocks 字段，调用方必须赋回才生效。 */
    private withAddedBlock(
        store: BasicBlock | CompactSet<BasicBlock> | undefined,
        block: BasicBlock
    ): BasicBlock | CompactSet<BasicBlock> {
        if (store === undefined) {
            return block;
        }
        if (store instanceof BasicBlock) {
            if (store === block) {
                return store;
            }
            const compact = new CompactSet<BasicBlock>();
            compact.add(store);
            compact.add(block);
            return compact;
        }
        store.add(block);
        return store;
    }

    /** 将 Set 收敛为最省存储形态：0 个 → undefined、1 个 → 单值、多个 → CompactSet。 */
    private normalizeBlockSet(blocks: Set<BasicBlock>): BasicBlock | CompactSet<BasicBlock> | undefined {
        if (blocks.size === 0) {
            return undefined;
        }
        if (blocks.size === 1) {
            return blocks.values().next().value as BasicBlock;
        }
        return CompactSet.fromSet(blocks);
    }

    /** 将 blocks 的紧凑存储（undefined / 单值 / CompactSet）物化为原生 Set 返回；undefined 返回新的空 Set，单值返回只含该 block 的 Set。 */
    private toBlockSet(store: BasicBlock | CompactSet<BasicBlock> | undefined): Set<BasicBlock> {
        if (store === undefined) {
            return new Set();
        }
        return store instanceof BasicBlock ? new Set([store]) : new Set(store);
    }

    public getBlockSize(): number {
        const blocks = this.blocks;
        if (blocks === undefined) {
            return 0;
        }
        return blocks instanceof BasicBlock ? 1 : blocks.size;
    }

    public hasBlock(block: BasicBlock): boolean {
        const blocks = this.blocks;
        if (blocks === undefined) {
            return false;
        }
        return blocks instanceof BasicBlock ? blocks === block : blocks.has(block);
    }

    public forEachBlock(callback: (block: BasicBlock) => boolean | void): void {
        const blocks = this.blocks;
        if (blocks === undefined) {
            return;
        }
        if (blocks instanceof BasicBlock) {
            callback(blocks);
            return;
        }
        for (const block of blocks) {
            if (callback(block) === false) {
                return;
            }
        }
    }

    /**
     * Get all basic blocks with topological order.
     * @returns The set of all basic blocks.
     * @deprecated Prefer {@link forEachBlock} or {@link getBlockSize} to avoid materializing a Set.
     */
    public getBlocks(): Set<BasicBlock> {
        return this.toBlockSet(this.blocks);
    }

    public getStartingBlock(): BasicBlock | undefined {
        const startingBlock = this.startingStmt.block;
        ValueAsserts.assertDefined(startingBlock, 'starting block getting with starting stmt is undefined');
        return startingBlock;
    }

    public getStartingStmt(): Stmt {
        return this.startingStmt;
    }

    public setStartingStmt(newStartingStmt: Stmt): void {
        this.startingStmt = newStartingStmt;
    }

    public getDeclaringMethod(): ArkMethod {
        return this.declaringMethod;
    }

    public setDeclaringMethod(method: ArkMethod): void {
        this.declaringMethod = method;
    }

    public getDefUseChains(): DefUseChain[] {
        return this.defUseChains ?? EMPTY_DEF_USE_CHAINS;
    }

    /** @internal Reclaims redundant memory occupied by this CFG once it is fully built. */
    public compactOccupiedMemory(): void {
        this.forEachBlock(block => block.compactOccupiedMemory());
    }

    // TODO: 整理成类似jimple的输出
    public toString(): string {
        return 'cfg';
    }

    // 若提供globals列表，则需要将locals中实际为global的部分排除，否则会在该method中将为global赋值的语句识别成global的赋值语句，出现错误
    public buildDefUseStmt(locals: Set<Local>, globals?: Map<string, GlobalRef> | CompactMap<string, GlobalRef>): void {
        const uses = defUseStmtUsesScratch;
        for (const stmt of this.getStmts()) {
            while (uses.length > 1) {
                uses.pop();
            }
            stmt.getUses(uses);
            for (let i = 1; i < uses.length; i++) {
                this.buildUseStmt(uses[i], locals, stmt);
            }
            const defValue = stmt.getDef();
            if (!(defValue instanceof Local)) {
                continue;
            }
            if (globals !== undefined && globals.has(defValue.getName())) {
                // local实际为global，其实际定义语句在最外层default方法中，此处不存在定义语句
                continue;
            }
            if (defValue.getDeclaringStmt() === null) {
                defValue.setDeclaringStmt(stmt);
            }
        }
    }

    private buildUseStmt(value: Value, locals: Set<Local>, stmt: Stmt): void {
        if (value instanceof Local) {
            value.addUsedStmt(stmt);
        } else if (value instanceof ArkStaticInvokeExpr) {
            for (let local of locals) {
                if (local.getName() === value.getMethodSignature().getMethodSubSignature().getMethodName()) {
                    local.addUsedStmt(stmt);
                    return;
                }
            }
        } else if (value instanceof AbstractFieldRef) {
            // here is used for adding this stmt to array/tuple index local, such as a = arr[i]
            for (const local of locals) {
                if (local.getName() === value.getFieldName()) {
                    local.addUsedStmt(stmt);
                    return;
                }
            }
        }
    }

    private handleDefUseForValue(value: Value, block: BasicBlock, stmt: Stmt, stmtIndex: number): void {
        const name = value.toString();
        const defStmts: Stmt[] = [];
        // 判断本block之前有无对应def
        for (let i = stmtIndex - 1; i >= 0; i--) {
            const beforeStmt = block.getStmts()[i];
            if (beforeStmt.getDef() && beforeStmt.getDef()?.toString() === name) {
                defStmts.push(beforeStmt);
                break;
            }
        }
        // 本block有对应def直接结束,否则找所有的前序block
        if (defStmts.length !== 0) {
            (this.defUseChains ??= []).push(new DefUseChain(value, defStmts[0], stmt));
            return;
        }
        const needWalkBlocks: BasicBlock[] = [...block.getPredecessors()];
        const walkedBlocks = new Set();
        while (needWalkBlocks.length > 0) {
            const predecessor = needWalkBlocks.pop();
            if (!predecessor) {
                return;
            }
            const predecessorStmts = predecessor.getStmts();
            let predecessorHasDef = false;
            for (let i = predecessorStmts.length - 1; i >= 0; i--) {
                const beforeStmt = predecessorStmts[i];
                if (beforeStmt.getDef() && beforeStmt.getDef()?.toString() === name) {
                    defStmts.push(beforeStmt);
                    predecessorHasDef = true;
                    break;
                }
            }
            walkedBlocks.add(predecessor);
            if (predecessorHasDef) {
                continue;
            }
            for (const morePredecessor of predecessor.getPredecessors()) {
                if (!walkedBlocks.has(morePredecessor) && !needWalkBlocks.includes(morePredecessor)) {
                    needWalkBlocks.unshift(morePredecessor);
                }
            }
        }
        for (const def of defStmts) {
            (this.defUseChains ??= []).push(new DefUseChain(value, def, stmt));
        }
    }

    public buildDefUseChain(): void {
        const uses = defUseChainUsesScratch;
        this.forEachBlock(block => {
            for (let stmtIndex = 0; stmtIndex < block.getStmts().length; stmtIndex++) {
                const stmt = block.getStmts()[stmtIndex];
                while (uses.length > 1) {
                    uses.pop();
                }
                stmt.getUses(uses);
                for (let i = 1; i < uses.length; i++) {
                    this.handleDefUseForValue(uses[i], block, stmt, stmtIndex);
                }
            }
        });
    }

    public getUnreachableBlocks(): Set<BasicBlock> {
        let unreachable = new Set<BasicBlock>();
        let startBB = this.getStartingBlock();
        if (!startBB) {
            return unreachable;
        }
        let postOrder = this.dfsPostOrder(startBB);
        this.forEachBlock(bb => {
            if (!postOrder.has(bb)) {
                unreachable.add(bb);
            }
        });
        return unreachable;
    }

    public validate(): ArkError {
        let startBB = this.getStartingBlock();
        if (!startBB) {
            let errMsg = `Not found starting block}`;
            logger.error(errMsg);
            return {
                errCode: ArkErrorCode.CFG_NOT_FOUND_START_BLOCK,
                errMsg: errMsg,
            };
        }

        let unreachable = this.getUnreachableBlocks();
        if (unreachable.size !== 0) {
            let errMsg = `Unreachable blocks: ${Array.from(unreachable)
                .map(value => value.toString())
                .join('\n')}`;
            logger.error(errMsg);
            return {
                errCode: ArkErrorCode.CFG_HAS_UNREACHABLE_BLOCK,
                errMsg: errMsg,
            };
        }

        return { errCode: ArkErrorCode.OK };
    }

    private dfsPostOrder(node: BasicBlock, visitor: Set<BasicBlock> = new Set(), postOrder: Set<BasicBlock> = new Set()): Set<BasicBlock> {
        visitor.add(node);
        for (const succ of node.getSuccessors()) {
            if (visitor.has(succ)) {
                continue;
            }
            this.dfsPostOrder(succ, visitor, postOrder);
        }
        postOrder.add(node);
        return postOrder;
    }
}
