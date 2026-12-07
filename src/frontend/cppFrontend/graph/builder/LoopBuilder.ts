/*
 * Copyright (c) 2025 Huawei Device Co., Ltd.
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

import { BasicBlock } from '../../../../core/graph/BasicBlock';
import type { Cfg } from '../../../../core/graph/Cfg';
import { ArkAssignStmt, ArkIfStmt, Stmt } from '../../../../core/base/Stmt';
import { AbstractInvokeExpr, ArkInstanceInvokeExpr } from '../../../../core/base/Expr';
import { BuiltinCxx } from '../../common/Builtin';
import { BlockBuilder } from './CfgBuilder';
import { ArkIRTransformer, DummyStmt } from '../../../../core/common/ArkIRTransformer';
import { ArkCxxIRTransformer } from '../../common/ArkIRTransformer';

/**
 * Builder for loop in CFG
 */
export class CxxLoopBuilder {
    private cfg: Cfg;

    constructor(cfg: Cfg) {
        this.cfg = cfg;
    }

    public rebuildBlocksInLoop(
        blockBuilderToCfgBlock: Map<BlockBuilder, BasicBlock>,
        blocksContainLoopCondition: Set<BlockBuilder>,
        basicBlockSet: Set<BasicBlock>,
        blockBuilders: BlockBuilder[],
    ): void {
        for (const blockBuilder of blocksContainLoopCondition) {
            if (!blockBuilderToCfgBlock.get(blockBuilder)) {
                continue;
            }
            const block = blockBuilderToCfgBlock.get(blockBuilder) as BasicBlock;

            const blockId = block.getId();
            const stmts = block.getStmts();
            const stmtsCnt = stmts.length;
            const { ifStmtIdx, iteratorNextStmtIdx, dummyInitializerStmtIdx } = this.findIteratorIdx(stmts);
            if (iteratorNextStmtIdx !== -1 || dummyInitializerStmtIdx !== -1) {
                const stmtsInsertBeforeCondition = stmts.slice(0, dummyInitializerStmtIdx);
                const firstStmtIdxInCondition = dummyInitializerStmtIdx + 1;
                const conditionStmts = new Set(stmts.slice(firstStmtIdxInCondition, ifStmtIdx + 1));
                const stmtsAfterCondition =
                    iteratorNextStmtIdx !== -1 && dummyInitializerStmtIdx !== -1 ? stmts.slice(iteratorNextStmtIdx + 1) : undefined;
                const iteratorStmts = iteratorNextStmtIdx !== -1 ? stmts[iteratorNextStmtIdx] : undefined;
                const stmtsReenterCondition =
                    dummyInitializerStmtIdx !== -1 && ifStmtIdx !== stmtsCnt - 1 ? stmts.slice(ifStmtIdx + 1) : undefined;

                // If the loop body is empty, the loop conditional block should contain its own
                const emptyLoopBody = blockBuilder.nexts.length === 1;
                if (emptyLoopBody) {
                    blockBuilder.nexts.splice(0, 0, blockBuilder);
                    blockBuilder.lasts.push(blockBuilder);
                    block.prependSuccessorBlock(block);
                    block.addPredecessorBlock(block);
                }

                let prevBlockBuilderContainsLoop = this.doesPrevBlockBuilderContainLoop(blockBuilder, blockId, blocksContainLoopCondition);
                if (prevBlockBuilderContainsLoop) {
                    // should create an extra block when previous block contains loop condition
                    this.insertBeforeConditionBlockBuilder(
                        blockBuilderToCfgBlock,
                        blockBuilder,
                        stmtsInsertBeforeCondition,
                        false,
                        basicBlockSet,
                        blockBuilders,
                    );
                } else {
                    const blockBuilderBeforeCondition = blockBuilder.lasts[0];
                    const blockBeforeCondition = blockBuilderToCfgBlock.get(blockBuilderBeforeCondition) as BasicBlock;
                    stmtsInsertBeforeCondition.forEach(stmt => blockBeforeCondition?.addStmt(stmt));
                }
                if (stmtsAfterCondition !== undefined && iteratorStmts !== undefined) {
                    // put statements which get value of iterator into block after condition
                    const blockBuilderAfterCondition = blockBuilder.nexts[0];
                    const blockAfterCondition = blockBuilderToCfgBlock.get(blockBuilderAfterCondition) as BasicBlock;
                    blockAfterCondition?.addHead(stmtsAfterCondition);
                    blockAfterCondition?.addStmt(iteratorStmts);
                } else if (stmtsReenterCondition !== undefined) {
                    // put incrementor statements into block which reenters condition
                    this.adjustIncrementorStmts(
                        stmtsReenterCondition,
                        blockBuilder,
                        blockId,
                        blockBuilderToCfgBlock,
                        blocksContainLoopCondition,
                        basicBlockSet,
                        emptyLoopBody,
                        blockBuilders,
                    );
                }
                this.removeStmtsOutsideCondition(block, conditionStmts);
            }
        }
    }

    private removeStmtsOutsideCondition(block: BasicBlock, conditionStmts: Set<Stmt>): void {
        for (const stmt of [...block.getStmts()]) {
            if (!conditionStmts.has(stmt)) {
                block.remove(stmt);
            }
        }
    }

    private doesPrevBlockBuilderContainLoop(currBlockBuilder: BlockBuilder, currBlockId: number, blocksContainLoopCondition: Set<BlockBuilder>): boolean {
        let prevBlockBuilderContainsLoop = false;
        for (const prevBlockBuilder of currBlockBuilder.lasts) {
            if (prevBlockBuilder.id < currBlockId && blocksContainLoopCondition.has(prevBlockBuilder)) {
                prevBlockBuilderContainsLoop = true;
                break;
            }
        }
        return prevBlockBuilderContainsLoop;
    }

    private insertBeforeConditionBlockBuilder(
        blockBuilderToCfgBlock: Map<BlockBuilder, BasicBlock>,
        conditionBlockBuilder: BlockBuilder,
        stmtsInsertBeforeCondition: Stmt[],
        collectReenter: Boolean,
        basicBlockSet: Set<BasicBlock>,
        blockBuilders: BlockBuilder[],
    ): void {
        if (stmtsInsertBeforeCondition.length === 0) {
            return;
        }
        const blockId = conditionBlockBuilder.id;
        const block = this.getBlockFromMap(blockBuilderToCfgBlock, conditionBlockBuilder);
        const {
            blockBuildersBeforeCondition,
            blocksBeforeCondition,
            blockBuildersReenterCondition,
            blocksReenterCondition,
        } =
            this.collectBlocksBeforeAndReenter(blockBuilderToCfgBlock, conditionBlockBuilder, blockId);

        const { collectedBlockBuilders, collectedBlocks } = this.getCollectedBlocks(
            collectReenter,
            blockBuildersBeforeCondition,
            blocksBeforeCondition,
            blockBuildersReenterCondition,
            blocksReenterCondition,
        );

        const { blockBuilderInsertBeforeCondition, blockInsertBeforeCondition } = this.createAndLinkBlocks(
            collectedBlockBuilders,
            collectedBlocks,
            conditionBlockBuilder,
            stmtsInsertBeforeCondition,
            block,
        );

        this.updatePredecessors(
            collectedBlockBuilders,
            blockBuilderToCfgBlock,
            conditionBlockBuilder,
            blockBuilderInsertBeforeCondition,
            blockInsertBeforeCondition,
        );

        const { newPrevBlockBuildersBeforeCondition, newPrevBlocksBeforeCondition } = this.getNewPrevBlocks(
            collectReenter,
            blockBuildersBeforeCondition,
            blocksBeforeCondition,
            blockBuilderInsertBeforeCondition,
            blockInsertBeforeCondition,
            blockBuildersReenterCondition,
            blocksReenterCondition,
        );

        this.updateConditionBlockBuilder(conditionBlockBuilder, newPrevBlockBuildersBeforeCondition, block, newPrevBlocksBeforeCondition);

        this.finalizeInsertion(blockBuilderInsertBeforeCondition, blockInsertBeforeCondition, basicBlockSet, blockBuilderToCfgBlock, blockBuilders);
    }

    private getBlockFromMap(blockBuilderToCfgBlock: Map<BlockBuilder, BasicBlock>, conditionBlockBuilder: BlockBuilder): BasicBlock {
        return blockBuilderToCfgBlock.get(conditionBlockBuilder) as BasicBlock;
    }

    private collectBlocksBeforeAndReenter(
        blockBuilderToCfgBlock: Map<BlockBuilder, BasicBlock>,
        conditionBlockBuilder: BlockBuilder,
        blockId: number,
    ): {
        blockBuildersBeforeCondition: BlockBuilder[];
        blocksBeforeCondition: BasicBlock[];
        blockBuildersReenterCondition: BlockBuilder[];
        blocksReenterCondition: BasicBlock[];
    } {
        const blockBuildersBeforeCondition: BlockBuilder[] = [];
        const blocksBeforeCondition: BasicBlock[] = [];
        const blockBuildersReenterCondition: BlockBuilder[] = [];
        const blocksReenterCondition: BasicBlock[] = [];
        for (const prevBlockBuilder of conditionBlockBuilder.lasts) {
            const prevBlock = blockBuilderToCfgBlock.get(prevBlockBuilder) as BasicBlock;
            if (prevBlock.getId() < blockId) {
                blockBuildersBeforeCondition.push(prevBlockBuilder);
                blocksBeforeCondition.push(prevBlock);
            } else {
                blockBuildersReenterCondition.push(prevBlockBuilder);
                blocksReenterCondition.push(prevBlock);
            }
        }
        return {
            blockBuildersBeforeCondition,
            blocksBeforeCondition,
            blockBuildersReenterCondition,
            blocksReenterCondition,
        };
    }

    private getCollectedBlocks(
        collectReenter: Boolean,
        blockBuildersBeforeCondition: BlockBuilder[],
        blocksBeforeCondition: BasicBlock[],
        blockBuildersReenterCondition: BlockBuilder[],
        blocksReenterCondition: BasicBlock[],
    ): { collectedBlockBuilders: BlockBuilder[]; collectedBlocks: BasicBlock[] } {
        let collectedBlockBuilders: BlockBuilder[] = [];
        let collectedBlocks: BasicBlock[] = [];
        if (collectReenter) {
            collectedBlockBuilders = blockBuildersReenterCondition;
            collectedBlocks = blocksReenterCondition;
        } else {
            collectedBlockBuilders = blockBuildersBeforeCondition;
            collectedBlocks = blocksBeforeCondition;
        }
        return { collectedBlockBuilders, collectedBlocks };
    }

    private createAndLinkBlocks(
        collectedBlockBuilders: BlockBuilder[],
        collectedBlocks: BasicBlock[],
        conditionBlockBuilder: BlockBuilder,
        stmtsInsertBeforeCondition: Stmt[],
        block: BasicBlock,
    ): {
        blockBuilderInsertBeforeCondition: BlockBuilder;
        blockInsertBeforeCondition: BasicBlock;
    } {
        const blockBuilderInsertBeforeCondition = new BlockBuilder(-1, []);
        blockBuilderInsertBeforeCondition.lasts.push(...collectedBlockBuilders);
        blockBuilderInsertBeforeCondition.nexts.push(conditionBlockBuilder);
        const blockInsertBeforeCondition = new BasicBlock(-1, this.cfg);
        stmtsInsertBeforeCondition.forEach(stmt => blockInsertBeforeCondition.addStmt(stmt));
        blockInsertBeforeCondition.addPredecessorBlocks(collectedBlocks);
        blockInsertBeforeCondition.addSuccessorBlock(block);
        return { blockBuilderInsertBeforeCondition, blockInsertBeforeCondition };
    }

    private updatePredecessors(
        collectedBlockBuilders: BlockBuilder[],
        blockBuilderToCfgBlock: Map<BlockBuilder, BasicBlock>,
        conditionBlockBuilder: BlockBuilder,
        blockBuilderInsertBeforeCondition: BlockBuilder,
        blockInsertBeforeCondition: BasicBlock,
    ): void {
        for (const prevBlockBuilder of collectedBlockBuilders) {
            const prevBlock = blockBuilderToCfgBlock.get(prevBlockBuilder) as BasicBlock;
            for (let j = 0; j < prevBlockBuilder.nexts.length; j++) {
                if (prevBlockBuilder.nexts[j] === conditionBlockBuilder) {
                    prevBlockBuilder.nexts[j] = blockBuilderInsertBeforeCondition;
                    prevBlock.setSuccessorBlock(j, blockInsertBeforeCondition);
                    break;
                }
            }
        }
    }

    private getNewPrevBlocks(
        collectReenter: Boolean,
        blockBuildersBeforeCondition: BlockBuilder[],
        blocksBeforeCondition: BasicBlock[],
        blockBuilderInsertBeforeCondition: BlockBuilder,
        blockInsertBeforeCondition: BasicBlock,
        blockBuildersReenterCondition: BlockBuilder[],
        blocksReenterCondition: BasicBlock[],
    ): {
        newPrevBlockBuildersBeforeCondition: BlockBuilder[];
        newPrevBlocksBeforeCondition: BasicBlock[];
    } {
        let newPrevBlockBuildersBeforeCondition: BlockBuilder[] = [];
        let newPrevBlocksBeforeCondition: BasicBlock[] = [];
        if (collectReenter) {
            newPrevBlockBuildersBeforeCondition = [...blockBuildersBeforeCondition, blockBuilderInsertBeforeCondition];
            newPrevBlocksBeforeCondition = [...blocksBeforeCondition, blockInsertBeforeCondition];
        } else {
            newPrevBlockBuildersBeforeCondition = [blockBuilderInsertBeforeCondition, ...blockBuildersReenterCondition];
            newPrevBlocksBeforeCondition = [blockInsertBeforeCondition, ...blocksReenterCondition];
        }
        return {
            newPrevBlockBuildersBeforeCondition,
            newPrevBlocksBeforeCondition,
        };
    }

    private updateConditionBlockBuilder(
        conditionBlockBuilder: BlockBuilder,
        newPrevBlockBuildersBeforeCondition: BlockBuilder[],
        block: BasicBlock,
        newPrevBlocksBeforeCondition: BasicBlock[],
    ): void {
        conditionBlockBuilder.lasts = newPrevBlockBuildersBeforeCondition;
        const predecessorsCnt = block.getPredecessors().length;
        block.replacePredecessors(predecessorsCnt, newPrevBlocksBeforeCondition);
    }

    private finalizeInsertion(
        blockBuilderInsertBeforeCondition: BlockBuilder,
        blockInsertBeforeCondition: BasicBlock,
        basicBlockSet: Set<BasicBlock>,
        blockBuilderToCfgBlock: Map<BlockBuilder, BasicBlock>,
        blockBuilders: BlockBuilder[],
    ): void {
        blockBuilders.push(blockBuilderInsertBeforeCondition);
        basicBlockSet.add(blockInsertBeforeCondition);
        blockBuilderToCfgBlock.set(blockBuilderInsertBeforeCondition, blockInsertBeforeCondition);
    }

    private findIteratorIdx(stmts: Stmt[]): {
        ifStmtIdx: number;
        iteratorNextStmtIdx: number;
        dummyInitializerStmtIdx: number;
    } {
        let ifStmtIdx = -1;
        let iteratorNextStmtIdx = -1;
        let dummyInitializerStmtIdx = -1;
        const stmtsCnt = stmts.length;
        for (let i = 0; i < stmtsCnt; i++) {
            const stmt = stmts[i];
            if (stmt instanceof ArkAssignStmt && stmt.getRightOp() instanceof ArkInstanceInvokeExpr) {
                const invokeExpr = stmt.getRightOp() as AbstractInvokeExpr;
                if (invokeExpr.getMethodSignature().getMethodSubSignature().getMethodName() === BuiltinCxx.ITERATOR_NEXT) {
                    iteratorNextStmtIdx = i;
                    continue;
                }
            }
            if (stmt.toString() === ArkIRTransformer.DUMMY_LOOP_INITIALIZER_STMT) {
                dummyInitializerStmtIdx = i;
                continue;
            }
            if (stmt instanceof ArkIfStmt) {
                ifStmtIdx = i;
            }
            if (stmt instanceof DummyStmt && (stmt.toString()?.startsWith(ArkCxxIRTransformer.DUMMY_IF_OPERATOR_END))) {
                ifStmtIdx = i;
            }
        }
        return {
            ifStmtIdx: ifStmtIdx,
            iteratorNextStmtIdx: iteratorNextStmtIdx,
            dummyInitializerStmtIdx: dummyInitializerStmtIdx,
        };
    }

    private adjustIncrementorStmts(
        stmtsReenterCondition: Stmt[],
        currBlockBuilder: BlockBuilder,
        currBlockId: number,
        blockBuilderToCfgBlock: Map<BlockBuilder, BasicBlock>,
        blocksContainLoopCondition: Set<BlockBuilder>,
        basicBlockSet: Set<BasicBlock>,
        emptyLoopBody: boolean,
        blockBuilders: BlockBuilder[],
    ): void {
        if (emptyLoopBody) {
            const incrementorBlockBuilder = new BlockBuilder(-1, []);
            incrementorBlockBuilder.lasts.push(currBlockBuilder);
            currBlockBuilder.nexts[0] = incrementorBlockBuilder;
            incrementorBlockBuilder.nexts.push(currBlockBuilder);
            currBlockBuilder.lasts[1] = incrementorBlockBuilder;
            const incrementorBlock = new BasicBlock(-1, this.cfg);
            blockBuilderToCfgBlock.set(incrementorBlockBuilder, incrementorBlock);
            stmtsReenterCondition.forEach(stmt => incrementorBlock.addStmt(stmt));
            const currBlock = blockBuilderToCfgBlock.get(currBlockBuilder) as BasicBlock;
            incrementorBlock.addPredecessorBlock(currBlock);
            currBlock.setPredecessorBlock(1, incrementorBlock);
            incrementorBlock.addSuccessorBlock(currBlock);
            currBlock.setSuccessorBlock(0, incrementorBlock);
            basicBlockSet.add(incrementorBlock);
            return;
        }

        const blockBuildersReenterCondition: BlockBuilder[] = [];
        for (const prevBlockBuilder of currBlockBuilder.lasts) {
            const prevBlock = blockBuilderToCfgBlock.get(prevBlockBuilder) as BasicBlock;

            if (prevBlock.getId() > currBlockId) {
                blockBuildersReenterCondition.push(prevBlockBuilder);
            }
        }

        if (
            blockBuildersReenterCondition.length > 1 ||
            blockBuildersReenterCondition[0].nexts.length > 1 ||
            blocksContainLoopCondition.has(blockBuildersReenterCondition[0])
        ) {
            // put incrementor statements into an extra block
            this.insertBeforeConditionBlockBuilder(blockBuilderToCfgBlock, currBlockBuilder, stmtsReenterCondition, true, basicBlockSet, blockBuilders);
        } else {
            // put incrementor statements into prev reenter block
            const blockReenterCondition = blockBuilderToCfgBlock.get(blockBuildersReenterCondition[0]) as BasicBlock;
            stmtsReenterCondition.forEach(stmt => blockReenterCondition?.addStmt(stmt));
        }
    }
}
