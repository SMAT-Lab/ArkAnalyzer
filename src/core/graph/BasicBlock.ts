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
    private stmts: Stmt[] = [];
    private predecessorBlocks?: BasicBlock[];
    private successorBlocks?: BasicBlock[];
    private exceptionalSuccessorBlocks?: BasicBlock[];
    private exceptionalPredecessorBlocks?: BasicBlock[];

    constructor(id?: number) {
        if (id !== undefined) {
            this.id = id;
        }
    }

    public getId(): number {
        return this.id;
    }

    public setId(id: number): void {
        this.id = id;
    }

    /**
     * Returns an array of the statements in a basic block.
     * @returns An array of statements in a basic block.
     */
    public getStmts(): Stmt[] {
        return this.stmts;
    }

    public addStmt(stmt: Stmt): void {
        stmt.block = this;
        this.stmts.push(stmt);
    }

    /**
     * Adds the given stmt at the beginning of the basic block.
     * @param stmt
     */
    public addHead(stmt: Stmt | Stmt[]): void {
        if (stmt instanceof Stmt) {
            stmt.block = this;
            this.stmts.unshift(stmt);
        } else {
            for (const s of stmt) {
                s.block = this;
            }
            this.stmts.unshift(...stmt);
        }
    }

    /**
     * Adds the given stmt at the end of the basic block.
     * @param stmt
     */
    public addTail(stmt: Stmt | Stmt[]): void {
        if (stmt instanceof Stmt) {
            stmt.block = this;
            this.stmts.push(stmt);
        } else {
            for (const s of stmt) {
                s.block = this;
                this.stmts.push(s);
            }
        }
    }

    /**
     * Inserts toInsert in the basic block after point.
     * @param toInsert
     * @param point
     * @returns The number of successfully inserted statements
     */
    public insertAfter(toInsert: Stmt | Stmt[], point: Stmt): number {
        let index = this.stmts.indexOf(point);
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
        let index = this.stmts.indexOf(point);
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
        stmt.block = undefined;
    }

    /**
     * Removes the first stmt from this basic block.
     */
    public removeHead(): void {
        const removed = this.stmts.splice(0, 1);
        if (removed.length > 0) {
            removed[0].block = undefined;
        }
    }

    /**
     * Removes the last stmt from this basic block.
     */
    public removeTail(): void {
        const removed = this.stmts.splice(this.stmts.length - 1, 1);
        if (removed.length > 0) {
            removed[0].block = undefined;
        }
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
        return this.successorBlocks ?? EMPTY_BLOCKS;
    }

    /**
     * Returns predecessors of the current basic block, whose types are also basic blocks.
     * @returns An array of basic blocks.
     */
    public getPredecessors(): BasicBlock[] {
        return this.predecessorBlocks ?? EMPTY_BLOCKS;
    }

    public addPredecessorBlock(block: BasicBlock): void {
        (this.predecessorBlocks ??= []).push(block);
    }

    public addPredecessorBlocks(blocks: BasicBlock[]): void {
        if (blocks.length === 0) {
            return;
        }
        const arr = (this.predecessorBlocks ??= []);
        for (let i = 0; i < blocks.length; i++) {
            arr.push(blocks[i]);
        }
    }

    public setPredecessorBlock(idx: number, block: BasicBlock): boolean {
        const arr = this.predecessorBlocks;
        if (arr !== undefined && idx < arr.length) {
            arr[idx] = block;
            return true;
        }
        return false;
    }

    public setSuccessorBlock(idx: number, block: BasicBlock): boolean {
        const arr = this.successorBlocks;
        if (arr !== undefined && idx < arr.length) {
            arr[idx] = block;
            return true;
        }
        return false;
    }

    // Temp just for SSA
    public addStmtToFirst(stmt: Stmt): void {
        this.addHead(stmt);
    }

    // Temp just for SSA
    public addSuccessorBlock(block: BasicBlock): void {
        (this.successorBlocks ??= []).push(block);
    }

    public prependSuccessorBlock(block: BasicBlock): void {
        (this.successorBlocks ??= []).unshift(block);
    }

    public replacePredecessors(deleteCount: number, blocks: BasicBlock[]): void {
        if (deleteCount === 0 && blocks.length === 0) {
            return;
        }
        const arr = (this.predecessorBlocks ??= []);
        arr.splice(0, deleteCount, ...blocks);
        if (arr.length === 0) {
            this.predecessorBlocks = undefined;
        }
    }

    public removePredecessorBlock(block: BasicBlock): boolean {
        const arr = this.predecessorBlocks;
        if (arr === undefined) {
            return false;
        }
        const index = arr.indexOf(block);
        if (index < 0) {
            return false;
        }
        arr.splice(index, 1);
        if (arr.length === 0) {
            this.predecessorBlocks = undefined;
        }
        return true;
    }

    public removePredecessorBlockAt(index: number): boolean {
        const arr = this.predecessorBlocks;
        if (arr === undefined || index < 0 || index >= arr.length) {
            return false;
        }
        arr.splice(index, 1);
        if (arr.length === 0) {
            this.predecessorBlocks = undefined;
        }
        return true;
    }

    public removeSuccessorBlock(block: BasicBlock): boolean {
        const arr = this.successorBlocks;
        if (arr === undefined) {
            return false;
        }
        const index = arr.indexOf(block);
        if (index < 0) {
            return false;
        }
        arr.splice(index, 1);
        if (arr.length === 0) {
            this.successorBlocks = undefined;
        }
        return true;
    }

    public clearSuccessors(): void {
        this.successorBlocks = undefined;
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
            toInsert.block = this;
            this.stmts.splice(index, 0, toInsert);
            return 1;
        }
        for (const stmt of toInsert) {
            stmt.block = this;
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
        if (this.predecessorBlocks !== undefined) {
            this.predecessorBlocks = this.predecessorBlocks.length > 0 ? this.predecessorBlocks.slice() : undefined;
        }
        if (this.successorBlocks !== undefined) {
            this.successorBlocks = this.successorBlocks.length > 0 ? this.successorBlocks.slice() : undefined;
        }
        if (this.exceptionalSuccessorBlocks !== undefined && this.exceptionalSuccessorBlocks.length > 0) {
            this.exceptionalSuccessorBlocks = this.exceptionalSuccessorBlocks.slice();
        }
        if (this.exceptionalPredecessorBlocks !== undefined && this.exceptionalPredecessorBlocks.length > 0) {
            this.exceptionalPredecessorBlocks = this.exceptionalPredecessorBlocks.slice();
        }
    }
}
