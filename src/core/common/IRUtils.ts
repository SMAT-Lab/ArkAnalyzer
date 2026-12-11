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

import { AbstractBinopExpr, AbstractInvokeExpr, ArkCastExpr, ArkUnopExpr } from '../base/Expr';
import { AbstractFieldRef, AbstractRef, ArkArrayRef, ArkInstanceFieldRef, ArkStaticFieldRef } from '../base/Ref';
import { Value } from '../base/Value';
import { Scene } from '../../Scene';
import ts from 'ohos-typescript';
import { SceneOptions } from '../../Config';
import { CommentsMetadata } from '../model/ArkMetadata';
import { Stmt } from '../base/Stmt';
import { ArkBaseModel } from '../model/ArkBaseModel';
import { FullPosition } from '../base/Position';
import { Local } from '../base/Local';
import { NAME_PREFIX } from './Const';
import { ArkMetadataBuilder } from '../model/builder/ArkMetadataBuilder';
import { ClearArrayAfter, ClearArrayBefore } from '../../utils/HighPerfUtils/ContainerUtils';

const operandCountScratch: Value[] = [];

export class IRUtils {
    public static moreThanOneAddress(value: Value): boolean {
        if (
            value instanceof AbstractBinopExpr ||
            value instanceof AbstractInvokeExpr ||
            value instanceof AbstractFieldRef ||
            value instanceof ArkArrayRef ||
            value instanceof ArkCastExpr ||
            value instanceof ArkUnopExpr
        ) {
            return true;
        }
        return false;
    }

    public static generateTextForStmt(scene: Scene): void {
        for (const method of scene.getMethods()) {
            const cfg = method.getCfg();
            if (cfg) {
                for (const stmt of cfg.getStmts()) {
                    stmt.setText(stmt.toString());
                }
            }
        }
    }

    public static setComments(metadata: Stmt | ArkBaseModel, node: ts.Node, sourceFile: ts.SourceFile, options: SceneOptions): void {
        ArkMetadataBuilder.setComments(metadata, node, sourceFile, options);
    }

    public static getCommentsMetadata(node: ts.Node, sourceFile: ts.SourceFile, options: SceneOptions, isLeading: boolean): CommentsMetadata {
        return ArkMetadataBuilder.getCommentsMetadata(node, sourceFile, options, isLeading);
    }

    public static isTempLocal(value: Value): boolean {
        return value instanceof Local && value.getName().startsWith(NAME_PREFIX);
    }

    @ClearArrayBefore(operandCountScratch)
    public static findOperandIdx(stmt: Stmt, operand: Value): number {
        let index: number = -1;
        const operands = stmt.getDefAndUses(operandCountScratch);
        for (let i = 0; i < operands.length; i++) {
            if (operands[i] === operand) {
                index = i;
                break;
            }
        }
        return index;
    }

    @ClearArrayBefore(operandCountScratch)
    private static defUseCount(stmt: Stmt): number {
        return stmt.getDefAndUses(operandCountScratch).length;
    }

    @ClearArrayBefore(operandCountScratch)
    private static usesCount(value: Value): number {
        return value.getUses(operandCountScratch).length;
    }

    @ClearArrayAfter(operandCountScratch)
    public static adjustOperandOriginalPositions(stmt: Stmt, oldValue: Value, newValue: Value): void {
        const splice = IRUtils.computeOperandPositionSplice(stmt, oldValue, newValue);
        if (splice === undefined) {
            return;
        }
        IRUtils.applyOperandPositionSplice(stmt, splice.spliceStart, splice.deleteWordCount, splice.insertPositionCount);
    }

    private static computeOperandPositionSplice(
        stmt: Stmt,
        oldValue: Value,
        newValue: Value
    ): { spliceStart: number; deleteWordCount: number; insertPositionCount: number } | undefined {
        const wordCount = stmt.getOperandPositionsPackedWordCount();
        if (wordCount < 0) {
            return undefined;
        }
        const operandOriginalPositionSize = wordCount >> 1;
        const defUseSize = IRUtils.defUseCount(stmt);
        const oldValueUseSize = IRUtils.usesCount(oldValue);
        const newValueUseSize = IRUtils.usesCount(newValue);
        const oldValueIdx = IRUtils.findOperandIdx(stmt, oldValue);
        const baseValueOffset = 1;
        const fieldValueOffset = 2;

        let spliceStart = -1;
        let deleteWordCount = 0;
        let insertPositionCount = 0;

        if (oldValue instanceof AbstractRef && newValue instanceof AbstractRef) {
            if (newValue instanceof ArkStaticFieldRef) {
                spliceStart = 2 * (oldValueIdx + baseValueOffset);
                deleteWordCount = 2 * (oldValueUseSize - newValueUseSize);
            } else if (oldValue instanceof ArkStaticFieldRef) {
                spliceStart = 2 * (oldValueIdx + baseValueOffset);
                insertPositionCount = newValueUseSize - oldValueUseSize;
            }

            if (oldValue instanceof ArkInstanceFieldRef && newValue instanceof ArkArrayRef) {
                if (operandOriginalPositionSize === defUseSize) {
                    // may not reserve positions for field name
                    spliceStart = 2 * (oldValueIdx + fieldValueOffset);
                    insertPositionCount = newValueUseSize - oldValueUseSize;
                }
            } else if (oldValue instanceof ArkArrayRef && newValue instanceof ArkInstanceFieldRef) {
                spliceStart = 2 * (oldValueIdx + fieldValueOffset);
                deleteWordCount = 2 * (oldValueUseSize - newValueUseSize);
            }
        } else if (oldValue instanceof AbstractInvokeExpr && newValue instanceof AbstractInvokeExpr) {
            if (oldValueUseSize === newValueUseSize + 1) {
                spliceStart = 2 * (oldValueIdx + baseValueOffset);
                deleteWordCount = 2;
            } else if (oldValueUseSize === newValueUseSize - 1) {
                spliceStart = 2 * (oldValueIdx + baseValueOffset);
                insertPositionCount = 1;
            }
        }

        if (spliceStart < 0 || (deleteWordCount <= 0 && insertPositionCount <= 0)) {
            return undefined;
        }
        return { spliceStart, deleteWordCount, insertPositionCount };
    }

    private static applyOperandPositionSplice(stmt: Stmt, spliceStart: number, deleteWordCount: number, insertPositionCount: number): void {
        if (stmt.trySpliceOperandPositionsPackedInPool(spliceStart, deleteWordCount, insertPositionCount * 2)) {
            return;
        }

        const packed = stmt.materializeOperandPositionsPacked();
        if (!packed) {
            return;
        }
        if (deleteWordCount > 0 && insertPositionCount > 0) {
            packed.splice(spliceStart, deleteWordCount, ...IRUtils.generateDefaultPositionsPacked(insertPositionCount));
        } else if (deleteWordCount > 0) {
            packed.splice(spliceStart, deleteWordCount);
        } else {
            packed.splice(spliceStart, 0, ...IRUtils.generateDefaultPositionsPacked(insertPositionCount));
        }
    }

    public static generateDefaultPositionsPacked(count: number): number[] {
        const packed: number[] = [];
        for (let i = 0; i < count; i++) {
            packed.push(...FullPosition.DEFAULT_PACKED);
        }
        return packed;
    }

    public static generateDefaultPositions(count: number): FullPosition[] {
        const defaultPositions: FullPosition[] = [];
        for (let i = 0; i < count; i++) {
            defaultPositions.push(FullPosition.DEFAULT);
        }
        return defaultPositions;
    }
}
