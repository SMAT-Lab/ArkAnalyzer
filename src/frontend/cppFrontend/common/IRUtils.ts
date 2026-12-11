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

import { AbstractBinopExpr, AbstractInvokeExpr, ArkCastExpr, ArkUnopExpr } from '../../../core/base/Expr';
import { AbstractFieldRef, AbstractRef, ArkArrayRef, ArkInstanceFieldRef, ArkStaticFieldRef } from '../../../core/base/Ref';
import { Value } from '../../../core/base/Value';
import { Scene } from '../../../Scene';
import { SceneOptions } from '../../../Config';
import { ArkMetadataKind, CommentItem, CommentsMetadata } from '../../../core/model/ArkMetadata';
import { Stmt } from '../../../core/base/Stmt';
import { ArkBaseModel } from '../../../core/model/ArkBaseModel';
import { FullPosition } from '../../../core/base/Position';
import { Local } from '../../../core/base/Local';
import { NAME_PREFIX } from '../../../core/common/Const';
import type { CxxAstNode } from '../utils/ArkCxxAstNode';
import { AstKind } from '../utils/ArkCxxAstNode';
import { CxxClosureCaptureType } from '../base/Ref';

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

    public static setComments(metadata: Stmt | ArkBaseModel, node: CxxAstNode, sourceFile: CxxAstNode, options: SceneOptions): void {
        const leadingCommentsMetadata = this.getCommentsMetadata(node, sourceFile, options, true);
        if (leadingCommentsMetadata.getComments().length > 0) {
            metadata.setMetadata(ArkMetadataKind.LEADING_COMMENTS, leadingCommentsMetadata);
        }

        const trailingCommentsMetadata = this.getCommentsMetadata(node, sourceFile, options, false);
        if (trailingCommentsMetadata.getComments().length > 0) {
            metadata.setMetadata(ArkMetadataKind.TRAILING_COMMENTS, trailingCommentsMetadata);
        }
    }

    public static getCommentsMetadata(node: CxxAstNode, sourceFile: CxxAstNode, options: SceneOptions, isLeading: boolean): CommentsMetadata {
        const comments: CommentItem[] = [];
        if ((isLeading && !options.enableLeadingComments) || (!isLeading && !options.enableTrailingComments)) {
            return new CommentsMetadata(comments);
        }

        return new CommentsMetadata(comments);
    }

    public static isTempLocal(value: Value): boolean {
        return value instanceof Local && (value.getName() ?? '').startsWith(NAME_PREFIX);
    }

    public static findOperandIdx(stmt: Stmt, operand: Value): number {
        let index: number = -1;
        const operands = stmt.getDefAndUses();
        for (let i = 0; i < operands.length; i++) {
            if (operands[i] === operand) {
                index = i;
                break;
            }
        }
        return index;
    }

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
        const defUseSize = stmt.getDefAndUses().length;
        const oldValueUseSize = oldValue.getUses().length;
        const newValueUseSize = newValue.getUses().length;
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
        const first = FullPosition.DEFAULT.getFirstPacked();
        const last = FullPosition.DEFAULT.getLastPacked();
        for (let i = 0; i < count; i++) {
            packed.push(first, last);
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

    public static buildLambdaCaptureListFromAst(lambdaExpr: CxxAstNode): string {
        const parts: string[] = [];
        for (const child of lambdaExpr.inner ?? []) {
            if (child.kind === AstKind.ParmVarDecl || child.kind === AstKind.CompoundStmt) {
                break;
            }
            const part = IRUtils.formatLambdaCaptureEntry(child);
            if (part) {
                parts.push(part);
            }
        }
        return parts.join(', ');
    }

    private static formatLambdaCaptureEntry(node: CxxAstNode): string {
        const name = node.name?.trim() ?? '';
        if (name === '=' || name === '&') {
            return name;
        }
        if (name.startsWith('&')) {
            return name;
        }
        const qual = node.type?.qualType ?? '';
        if (qual.includes('&') && !qual.includes('&&')) {
            return `&${name}`;
        }
        return name;
    }

    public static getLambdaCapture(lambdaCode: string): string {
        if (!lambdaCode.startsWith('[')) {
            return '';
        }
        let depth = 0;
        for (let i = 0; i < lambdaCode.length; i++) {
            const ch = lambdaCode[i];
            if (ch === '[') {
                depth++;
            } else if (ch === ']') {
                depth--;
                if (depth === 0) {
                    return lambdaCode.substring(1, i);
                }
            }
        }
        return '';
    }

    public static analyzeLambdaDefaultCapture(captureList: string): CxxClosureCaptureType | null {
        const parts = captureList
            .split(',')
            .map(p => p.trim())
            .filter(Boolean);
        let defaultCaptureType: CxxClosureCaptureType | null = null;

        for (const part of parts) {
            if (part === '=') {
                defaultCaptureType = CxxClosureCaptureType.BY_VALUE;
            } else if (part === '&') {
                defaultCaptureType = CxxClosureCaptureType.BY_REF;
            }
        }
        return defaultCaptureType;
    }

    public static getLambdaExplicitCaptureVars(lambdaExpr: CxxAstNode): CxxAstNode[] {
        const captureNodes: CxxAstNode[] = [];
        for (const child of lambdaExpr.inner) {
            if (child.kind === AstKind.ParmVarDecl || child.kind === AstKind.CompoundStmt) {
                return captureNodes;
            }
            captureNodes.push(child);
        }
        return captureNodes;
    }
}
