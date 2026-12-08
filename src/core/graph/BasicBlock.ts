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


import { ArkIfStmt, ArkReturnStmt, ArkReturnVoidStmt, Stmt } from '../base/Stmt';
import { Cfg } from './Cfg';
import { ArkError, ArkErrorCode } from '../common/ArkError';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';
import { ValueAsserts } from '../../utils/ValueAsserts';
const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'BasicBlock');

/**
 * Shared frozen empty predecessor/successor list. Blocks without edges point at this instance
 * instead of allocating two empty arrays each. Frozen: mutation attempts throw.
 */
const EMPTY_BLOCKS: BasicBlock[] = Object.freeze([]) as unknown as BasicBlock[];

/**
 * @category core/graph
 * A `BasicBlock` is composed of:
 * - ID: a **number** that uniquely identify the basic block, initialized as -1.
 * - Statements: an **array** of statements in the basic block.
 * - Predecessors:  an **array** of basic blocks in front of the current basic block. More accurately, these basic
 *     blocks can reach the current block through edges.
 * - Successors: an **array** of basic blocks after the current basic block. More accurately, the current block can
 *     reach these basic blocks through edges.
 */
export class BasicBlock {
    private id: number = -1;
    private cfg: Cfg;
    private stmts: Stmt[] = [];
    private predecessorBlocks?: BasicBlock | BasicBlock[];
    private successorBlocks?: BasicBlock | BasicBlock[];
    private exceptionalSuccessorBlocks?: BasicBlock[];
    private exceptionalPredecessorBlocks?: BasicBlock[];

    /** @deprecated Use `new BasicBlock(id, cfg)` so the block is bound to its CFG. */
    constructor(id?: number);
    constructor(id: number, cfg: Cfg);
    constructor(id?: number, cfg?: Cfg) {
        this.id = id ?? -1;
        this.cfg = cfg as unknown as Cfg;
        if (cfg) {
            cfg.registerBlock(this);
        }
    }

    public getId(): number {
        return this.id;
    }

    public setId(id: number): void {
        this.id = id;
    }

    public getCfg(): Cfg {
        return this.cfg;
    }

    public setCfg(cfg: Cfg): void {
        this.cfg = cfg;
    }

    /**
     * Returns an array of the statements in a basic block.
     * @returns An array of statements in a basic block.
     */
    public getStmts(): Stmt[] {
        return this.stmts;
    }

    private adoptStmts(stmts: Stmt[]): void {
        if (stmts.length === 1) {
            const previous = stmts[0].block;
            if (previous) {
                previous.remove(stmts[0]);
            }
            stmts[0].block = this;
            return;
        }
        const targets = new Set(stmts);
        const previousBlocks = new Set<BasicBlock>();
        for (const stmt of stmts) {
            if (stmt.block) {
                previousBlocks.add(stmt.block);
            }
        }
        for (const block of previousBlocks) {
            block.stmts = block.stmts.filter(stmt => !targets.has(stmt));
        }
        for (const stmt of stmts) {
            stmt.block = this;
        }
    }

    public addStmt(stmt: Stmt): void {
        const current = stmt.block;
        if (current === this) {
            if (this.stmts.indexOf(stmt) === -1) {
                this.stmts.push(stmt);
            }
            return;
        }
        // stmt with old block should be replaced to this block.
        if (current) {
            current.remove(stmt);
        }
        stmt.block = this;
        this.stmts.push(stmt);
    }

    /**
     * Adds the given stmt at the beginning of the basic block.
     * @param stmt
     */
    public addHead(stmt: Stmt | Stmt[]): void {
        const stmts = stmt instanceof Stmt ? [stmt] : stmt;
        this.adoptStmts(stmts);
        this.stmts.unshift(...stmts);
    }

    /**
     * Adds the given stmt at the end of the basic block.
     * @param stmt
     */
    public addTail(stmt: Stmt | Stmt[]): void {
        const stmts = stmt instanceof Stmt ? [stmt] : stmt;
        this.adoptStmts(stmts);
        for (const s of stmts) {
            this.stmts.push(s);
        }
    }

    /**
     * Inserts toInsert in the basic block after point.
     * @param toInsert
     * @param point
     * @returns The number of successfully inserted statements
     */
    public insertAfter(toInsert: Stmt | Stmt[], point: Stmt): number {
        const stmts = toInsert instanceof Stmt ? [toInsert] : toInsert;
        this.adoptStmts(stmts);
        const index = this.stmts.indexOf(point);
        if (index < 0) {
            return 0;
        }
        return this.insertPos(index + 1, toInsert);
    }

    /**
     * Inserts toInsert in the basic block befor point.
     * @param toInsert
     * @param point
     * @returns The number of successfully inserted statements
     */
    public insertBefore(toInsert: Stmt | Stmt[], point: Stmt): number {
        const stmts = toInsert instanceof Stmt ? [toInsert] : toInsert;
        this.adoptStmts(stmts);
        const index = this.stmts.indexOf(point);
        if (index < 0) {
            return 0;
        }
        return this.insertPos(index, toInsert);
    }

    /**
     * Removes the given stmt from this basic block.
     * @param stmt
     * @returns
     */
    public remove(stmt: Stmt): void {
        let index = this.stmts.indexOf(stmt);
        if (index < 0) {
            return;
        }
        this.stmts.splice(index, 1);
    }

    /**
     * Removes the first stmt from this basic block.
     */
    public removeHead(): void {
        this.stmts.splice(0, 1);
    }

    /**
     * Removes the last stmt from this basic block.
     */
    public removeTail(): void {
        this.stmts.splice(this.stmts.length - 1, 1);
    }

    public getHead(): Stmt | null {
        const stmts = this.getStmts();
        ValueAsserts.assertNotEmptyArray(stmts, 'stmts in this basic block should not be empty');
        if (stmts.length === 0) {
            return null;
        }
        return stmts[0];
    }

    public getTail(): Stmt | null {
        const stmts = this.getStmts();
        ValueAsserts.assertNotEmptyArray(stmts, 'stmts in this basic block should not be empty');
        let size = stmts.length;
        if (size === 0) {
            return null;
        }
        return stmts[size - 1];
    }

    /**
     * Returns successors of the current basic block, whose types are also basic blocks (i.e.{@link BasicBlock}).
     * @returns Successors of the current basic block.
     * @example
     * 1. get block successors.

    ```typescript
    const body = arkMethod.getBody();
    const blocks = [...body.getCfg().getBlocks()]
    for (let i = 0; i < blocks.length; i++) {
    const block = blocks[i]
        ...
        for (const next of block.getSuccessors()) {
        ...
        }
    } 
    ```
     */
    public getSuccessors(): BasicBlock[] {
        return this.toBlocks(this.successorBlocks, EMPTY_BLOCKS);
    }

    /**
     * Returns predecessors of the current basic block, whose types are also basic blocks.
     * @returns An array of basic blocks.
     */
    public getPredecessors(): BasicBlock[] {
        return this.toBlocks(this.predecessorBlocks, EMPTY_BLOCKS);
    }

    public addPredecessorBlock(block: BasicBlock): void {
        this.predecessorBlocks = this.withAppendedBlock(this.predecessorBlocks, block);
    }

    public addPredecessorBlocks(blocks: BasicBlock[]): void {
        for (let i = 0; i < blocks.length; i++) {
            this.predecessorBlocks = this.withAppendedBlock(this.predecessorBlocks, blocks[i]);
        }
    }

    public setPredecessorBlock(idx: number, block: BasicBlock): boolean {
        const next = this.withBlockAt(this.predecessorBlocks, idx, block);
        if (next === null) {
            return false;
        }
        this.predecessorBlocks = next;
        return true;
    }

    public setSuccessorBlock(idx: number, block: BasicBlock): boolean {
        const next = this.withBlockAt(this.successorBlocks, idx, block);
        if (next === null) {
            return false;
        }
        this.successorBlocks = next;
        return true;
    }

    /**
     * @deprecated Use {@link addHead} instead.
     */
    public addStmtToFirst(stmt: Stmt): void {
        this.addHead(stmt);
    }

    // Temp just for SSA
    public addSuccessorBlock(block: BasicBlock): void {
        this.successorBlocks = this.withAppendedBlock(this.successorBlocks, block);
    }

    /** 将 block 插入后继列表的最前面（单值会升级为数组），直接写回 successorBlocks 字段。*/
    public prependSuccessorBlock(block: BasicBlock): void {
        const current = this.successorBlocks;
        if (current === undefined) {
            this.successorBlocks = block;
        } else if (Array.isArray(current)) {
            current.unshift(block);
        } else {
            this.successorBlocks = [block, current];
        }
    }

    public replacePredecessors(deleteCount: number, blocks: BasicBlock[]): void {
        const current = this.predecessorBlocks;
        if (current === undefined) {
            this.predecessorBlocks = blocks.length === 0 ? undefined : this.normalizeBlockStore(blocks.slice());
            return;
        }
        const list = Array.isArray(current) ? current : [current];
        list.splice(0, deleteCount, ...blocks);
        this.predecessorBlocks = this.normalizeBlockStore(list);
    }

    public removePredecessorBlock(block: BasicBlock): boolean {
        const next = this.withoutBlock(this.predecessorBlocks, block);
        if (next === null) {
            return false;
        }
        this.predecessorBlocks = next;
        return true;
    }

    public removePredecessorBlockAt(index: number): boolean {
        const next = this.withoutBlockAt(this.predecessorBlocks, index);
        if (next === null) {
            return false;
        }
        this.predecessorBlocks = next;
        return true;
    }

    public removeSuccessorBlock(block: BasicBlock): boolean {
        const next = this.withoutBlock(this.successorBlocks, block);
        if (next === null) {
            return false;
        }
        this.successorBlocks = next;
        return true;
    }

    public clearSuccessors(): void {
        this.successorBlocks = undefined;
    }

    /** 将 pred/succ 的紧凑存储（undefined / 单值 / 数组）物化为数组返回；无数据时返回调用方传入的共享空数组，避免每次新建。*/
    private toBlocks(store: BasicBlock | BasicBlock[] | undefined, sharedEmpty: BasicBlock[]): BasicBlock[] {
        if (store === undefined) {
            return sharedEmpty;
        }
        return Array.isArray(store) ? store : [store];
    }

    /** 返回追加了 block 之后的新存储值（undefined → 单值、单值 → 数组、数组 → 追加）。不会直接写入 pred/succ 字段，调用方必须把返回值赋回对应字段才生效。*/
    private withAppendedBlock(store: BasicBlock | BasicBlock[] | undefined, block: BasicBlock): BasicBlock | BasicBlock[] {
        if (store === undefined) {
            return block;
        }
        if (Array.isArray(store)) {
            store.push(block);
            return store;
        }
        return [store, block];
    }

    private withBlockAt(store: BasicBlock | BasicBlock[] | undefined, index: number, block: BasicBlock): BasicBlock | BasicBlock[] | undefined | null {
        if (store === undefined) {
            return null;
        }
        if (Array.isArray(store)) {
            if (index < 0 || index >= store.length) {
                return null;
            }
            store[index] = block;
            return store;
        }
        if (index !== 0) {
            return null;
        }
        return block;
    }

    private withoutBlock(store: BasicBlock | BasicBlock[] | undefined, block: BasicBlock): BasicBlock | BasicBlock[] | undefined | null {
        if (store === undefined) {
            return null;
        }
        if (!Array.isArray(store)) {
            return store === block ? undefined : null;
        }
        const index = store.indexOf(block);
        if (index < 0) {
            return null;
        }
        store.splice(index, 1);
        return this.normalizeBlockStore(store);
    }

    private withoutBlockAt(store: BasicBlock | BasicBlock[] | undefined, index: number): BasicBlock | BasicBlock[] | undefined | null {
        if (store === undefined) {
            return null;
        }
        if (!Array.isArray(store)) {
            return index === 0 ? undefined : null;
        }
        if (index < 0 || index >= store.length) {
            return null;
        }
        store.splice(index, 1);
        return this.normalizeBlockStore(store);
    }

    private normalizeBlockStore(blocks: BasicBlock[]): BasicBlock | BasicBlock[] | undefined {
        if (blocks.length === 0) {
            return undefined;
        }
        if (blocks.length === 1) {
            return blocks[0];
        }
        return blocks;
    }

    private compactBlockStore(store: BasicBlock | BasicBlock[] | undefined): BasicBlock | BasicBlock[] | undefined {
        if (!Array.isArray(store)) {
            return store;
        }
        if (store.length === 0) {
            return undefined;
        }
        if (store.length === 1) {
            return store[0];
        }
        return store.slice();
    }

    public toString(): string {
        let strs: string[] = [];
        for (const stmt of this.stmts) {
            strs.push(stmt.toString() + '\n');
        }
        return strs.join('');
    }

    public validate(): ArkError {
        let branchStmts: Stmt[] = [];
        for (const stmt of this.stmts) {
            if (stmt instanceof ArkIfStmt || stmt instanceof ArkReturnStmt || stmt instanceof ArkReturnVoidStmt) {
                branchStmts.push(stmt);
            }
        }

        if (branchStmts.length > 1) {
            let errMsg = `More than one branch or return stmts in the block: ${branchStmts.map(value => value.toString()).join('\n')}`;
            logger.error(errMsg);
            return {
                errCode: ArkErrorCode.BB_MORE_THAN_ONE_BRANCH_RET_STMT,
                errMsg: errMsg,
            };
        }

        if (branchStmts.length === 1 && branchStmts[0] !== this.stmts[this.stmts.length - 1]) {
            let errMsg = `${branchStmts[0].toString()} not at the end of block.`;
            logger.error(errMsg);
            return {
                errCode: ArkErrorCode.BB_BRANCH_RET_STMT_NOT_AT_END,
                errMsg: errMsg,
            };
        }

        return { errCode: ArkErrorCode.OK };
    }

    private insertPos(index: number, toInsert: Stmt | Stmt[]): number {
        if (toInsert instanceof Stmt) {
            this.stmts.splice(index, 0, toInsert);
            return 1;
        }
        this.stmts.splice(index, 0, ...toInsert);
        return toInsert.length;
    }

    public getExceptionalSuccessorBlocks(): BasicBlock[] | undefined {
        return this.exceptionalSuccessorBlocks;
    }

    public getExceptionalPredecessorBlocks(): BasicBlock[] | undefined {
        return this.exceptionalPredecessorBlocks;
    }

    public addExceptionalPredecessorBlock(block: BasicBlock): void {
        if (!this.exceptionalPredecessorBlocks) {
            this.exceptionalPredecessorBlocks = [];
        }
        this.exceptionalPredecessorBlocks.push(block);
    }
    public addExceptionalSuccessorBlock(block: BasicBlock): void {
        if (!this.exceptionalSuccessorBlocks) {
            this.exceptionalSuccessorBlocks = [];
        }
        this.exceptionalSuccessorBlocks.push(block);
    }

    /** @internal Reclaims redundant memory occupied by this basic block once it is fully built. */
    public compactOccupiedMemory(): void {
        if (this.stmts.length > 0) {
            this.stmts = this.stmts.slice();
        }
        this.predecessorBlocks = this.compactBlockStore(this.predecessorBlocks);
        this.successorBlocks = this.compactBlockStore(this.successorBlocks);
        if (this.exceptionalSuccessorBlocks !== undefined && this.exceptionalSuccessorBlocks.length > 0) {
            this.exceptionalSuccessorBlocks = this.exceptionalSuccessorBlocks.slice();
        }
        if (this.exceptionalPredecessorBlocks !== undefined && this.exceptionalPredecessorBlocks.length > 0) {
            this.exceptionalPredecessorBlocks = this.exceptionalPredecessorBlocks.slice();
        }
    }
}
