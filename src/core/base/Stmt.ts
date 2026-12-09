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

import { StmtUseReplacer } from '../common/StmtUseReplacer';
import type { Cfg } from '../graph/Cfg';
import { BasicBlock } from '../graph/BasicBlock';
import { AbstractExpr, AbstractInvokeExpr, AliasTypeExpr, ArkConditionExpr } from './Expr';
import { AbstractFieldRef, ArkArrayRef } from './Ref';
import { EMPTY_VALUES, Value } from './Value';
import { FullPosition, getColNo, getLineNo, LineCol, LineColPosition, setLineCol } from './Position';
import { ArkMetadata, ArkMetadataKind, ArkMetadataType } from '../model/ArkMetadata';
import { StmtDefReplacer } from '../common/StmtDefReplacer';
import { IRUtils } from '../common/IRUtils';
import { AliasType, ArrayType, IntersectionType, TupleType, Type, UnionType, internChild, resolveChild } from './Type';
import { ModifierType } from '../model/ArkBaseModel';
import { AbstractTypeExpr } from './TypeExpr';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'Stmt');
const usesScratch: Value[] = [null as unknown as Value];

/**
 * @category core/base/stmt
 */
export abstract class Stmt {
    protected text?: string; // just for debug
    protected originalText?: string;
    protected sourceCode?: string;
    /** Packed line/col word of the statement start. Undefined when automatically generated. */
    protected originFirstPacked?: LineCol;
    /** Packed line/col word of the statement end. */
    protected originLastPacked?: LineCol;
    public block: BasicBlock;
    // interleaved [first, last] packed LineCol words, corresponding with def and uses one by one
    protected operandPositionsPacked?: LineCol[] | Int32Array;
    /** @internal Offset into the body-level operand positions pool. 0 = private array / unpooled. */
    protected operandPositionsPoolOffset: number;
    metadata?: ArkMetadata;

    public constructor(block: BasicBlock);
    /** @deprecated Use `new Stmt(block)` so the statement is bound to a basic block. */
    public constructor(block?: BasicBlock);
    public constructor(block?: BasicBlock) {
        if (block) {
            block.addStmt(this);
        }
        this.block = block as BasicBlock;
        this.originFirstPacked = undefined;
        this.originLastPacked = undefined;
        this.operandPositionsPacked = undefined;
        this.operandPositionsPoolOffset = 0;
    }

    public getMetadata(kind: ArkMetadataKind): ArkMetadataType | undefined {
        return this.metadata?.getMetadata(kind);
    }

    public setMetadata(kind: ArkMetadataKind, value: ArkMetadataType): void {
        if (!this.metadata) {
            this.metadata = new ArkMetadata();
        }
        return this.metadata?.setMetadata(kind, value);
    }

    /** Return a list of values which are uesd in this statement */
    public getUses(acc?: Value[]): Value[] {
        return acc ?? EMPTY_VALUES;
    }

    public replaceUse(oldUse: Value, newUse: Value): void {
        const stmtUseReplacer = new StmtUseReplacer(oldUse, newUse);
        stmtUseReplacer.caseStmt(this);
    }

    /**
     * Return the definition which is uesd in this statement. Generally, the definition is the left value of `=` in
     * 3AC.  For example, the definition in 3AC of `value = parameter0: @project-1/sample-1.ets: AnonymousClass-0` is
     * `value`,  and the definition in `$temp0 = staticinvoke <@_ProjectName/_FileName: xxx.create()>()` is `\$temp0`.
     * @returns The definition in 3AC (may be a **null**).
     * @example
     * 1. get the def in stmt.
     ```typescript
     for (const block of this.blocks) {
     for (const stmt of block.getStmts()) {
     const defValue = stmt.getDef();
     ...
     }
     }
     ```
     */
    public getDef(): Value | null {
        return null;
    }

    public replaceDef(oldDef: Value, newDef: Value): void {
        const stmtDefReplacer = new StmtDefReplacer(oldDef, newDef);
        stmtDefReplacer.caseStmt(this);
    }

    public getDefAndUses(acc?: Value[]): Value[] {
        const defAndUses = acc ?? [];
        const def = this.getDef();
        if (def) {
            defAndUses.push(def);
        }
        this.getUses(defAndUses);
        return defAndUses;
    }

    /** Get the CFG (i.e., control flow graph) of an {@link ArkBody} in which the statement is. */
    public getCfg(): Cfg {
        return this.block.getCfg();
    }

    /**
     * @deprecated CFG ownership is derived from `Stmt.block` and `BasicBlock.cfg`. This method only keeps legacy
     * statements usable by creating a detached block when the statement was constructed without one.
     */
    public setCfg(cfg: Cfg): void {
        if (!this.block) {
            this.block = new BasicBlock(-1);
        }
        if (this.block.getCfg() !== cfg) {
            this.block.setCfg(cfg);
        }
    }

    /**
     * Return true if the following statement may not execute after this statement.
     * The ArkIfStmt and ArkGotoStmt will return true.
     */
    public isBranch(): boolean {
        return false;
    }

    /** Return the number of statements which this statement may go to */
    public getExpectedSuccessorCount(): number {
        return 1;
    }

    public containsInvokeExpr(): boolean {
        while (usesScratch.length > 1) {
            usesScratch.pop();
        }
        this.getUses(usesScratch);
        for (let usesIdx = 1; usesIdx < usesScratch.length; usesIdx++) {
            const use = usesScratch[usesIdx];
            if (use instanceof AbstractInvokeExpr) {
                return true;
            }
        }
        return false;
    }

    /**
     * Returns the method's invocation expression (including method signature and its arguments)
     * in the current statement. An **undefined** will be returned if there is no method used in this statement.
     * @returns  the method's invocation expression from the statement. An **undefined** will be returned if there is
     *     no method can be found in this statement.
     * @example
     * 1. get invoke expr based on stmt.
     ```typescript
     let invoke = stmt.getInvokeExpr();
     ```
     */
    public getInvokeExpr(): AbstractInvokeExpr | undefined {
        while (usesScratch.length > 1) {
            usesScratch.pop();
        }
        this.getUses(usesScratch);
        for (let usesIdx = 1; usesIdx < usesScratch.length; usesIdx++) {
            const use = usesScratch[usesIdx];
            if (use instanceof AbstractInvokeExpr) {
                return use as AbstractInvokeExpr;
            }
        }
        return undefined;
    }

    /**
     * Returns an array of expressions in the statement.
     * @returns An array of expressions in the statement.
     * @example
     * 1. Traverse expression of statement.

     ```typescript
     for (const expr of stmt.getExprs()) {
     ...
     }
     ```
     */
    public getExprs(): AbstractExpr[] {
        const uses = this.getUses();
        const exprs: AbstractExpr[] = [];
        for (let i = 0; i < uses.length; i++) {
            const use = uses[i];
            if (use instanceof AbstractExpr) {
                exprs.push(use);
            }
        }
        return exprs;
    }

    public getTypeExprs(): AbstractTypeExpr[] {
        let typeExprs: AbstractTypeExpr[] = [];
        for (const value of this.getDefAndUses()) {
            const valueType = value.getType();
            if (valueType instanceof AbstractTypeExpr) {
                typeExprs.push(valueType);
            }
        }
        return typeExprs;
    }

    public containsArrayRef(): boolean {
        while (usesScratch.length > 1) {
            usesScratch.pop();
        }
        this.getUses(usesScratch);
        for (let usesIdx = 1; usesIdx < usesScratch.length; usesIdx++) {
            const use = usesScratch[usesIdx];
            if (use instanceof ArkArrayRef) {
                return true;
            }
        }
        if (this.getDef() instanceof ArkArrayRef) {
            return true;
        }
        return false;
    }

    public getArrayRef(): ArkArrayRef | undefined {
        while (usesScratch.length > 1) {
            usesScratch.pop();
        }
        this.getUses(usesScratch);
        for (let usesIdx = 1; usesIdx < usesScratch.length; usesIdx++) {
            const use = usesScratch[usesIdx];
            if (use instanceof ArkArrayRef) {
                return use as ArkArrayRef;
            }
        }

        if (this.getDef() instanceof ArkArrayRef) {
            return undefined;
        }

        return undefined;
    }

    public containsFieldRef(): boolean {
        while (usesScratch.length > 1) {
            usesScratch.pop();
        }
        this.getUses(usesScratch);
        for (let usesIdx = 1; usesIdx < usesScratch.length; usesIdx++) {
            const use = usesScratch[usesIdx];
            if (use instanceof AbstractFieldRef) {
                return true;
            }
        }

        if (this.getDef() instanceof AbstractFieldRef) {
            return true;
        }
        return false;
    }

    public getFieldRef(): AbstractFieldRef | undefined {
        while (usesScratch.length > 1) {
            usesScratch.pop();
        }
        this.getUses(usesScratch);
        for (let usesIdx = 1; usesIdx < usesScratch.length; usesIdx++) {
            const use = usesScratch[usesIdx];
            if (use instanceof AbstractFieldRef) {
                return use as AbstractFieldRef;
            }
        }
        if (this.getDef() instanceof AbstractFieldRef) {
            return undefined;
        }
        return undefined;
    }

    /**
     * @deprecated Since version 1.0.91. Use {@link setOriginPositionPacked} instead.
     * @param originPositionInfo - The LineColPosition to set.
     */
    public setOriginPositionInfo(originPositionInfo: LineColPosition): void {
        const packed = setLineCol(originPositionInfo.getLineNo(), originPositionInfo.getColNo());
        this.originFirstPacked = packed;
        this.originLastPacked = packed;
    }

    /**
     * Returns the original position of the statement.
     * The position consists of two parts: line number and column number.
     * In the source file, the former (i.e., line number) indicates which line the statement is in,
     * and the latter (i.e., column number) indicates the position of the statement in the line.
     * The position is described as `LineColPosition(lineNo,colNum)` in ArkAnalyzer,
     * and its default value is LineColPosition(-1,-1).
     * @deprecated Since version 1.0.91. Use {@link getOriginFullPosition} instead.
     * @returns The original location of the statement as LineColPosition.
     * @example
     * 1. Get the stmt position info to make some condition judgements.
     ```typescript
     for (const stmt of stmts) {
     if (stmt.getOriginFullPosition()?.getFirstLine() === -1) {
     stmt.setOriginFullPosition(originalStmt.getOriginFullPosition()!);
     this.stmtToOriginalStmt.set(stmt, originalStmt);
     }
     }
     ```
     */
    public getOriginPositionInfo(): LineColPosition {
        if (this.originFirstPacked === undefined) {
            return LineColPosition.DEFAULT;
        }
        return new LineColPosition(getLineNo(this.originFirstPacked), getColNo(this.originFirstPacked));
    }

    /**
     * Sets the full position (start/end line/col) of this statement in the source file.
     * @param originFullPosition - The full position in the source code to set.
     */
    public setOriginFullPosition(originFullPosition: FullPosition): void {
        this.originFirstPacked = originFullPosition.getFirstPacked();
        this.originLastPacked = originFullPosition.getLastPacked();
    }

    /**
     * Returns the full position (start/end line/col) of this statement in the source file.
     * @returns The full position in the source code of this statement, or undefined if this statement
     *          is automatically generated during IR construction.
     */
    public getOriginFullPosition(): FullPosition | undefined {
        const first = this.originFirstPacked;
        const last = this.originLastPacked;
        if (first === undefined || last === undefined) {
            return undefined;
        }
        return FullPosition.fromPacked(first, last);
    }

    /** @internal Raw packed line/col word of the statement start. */
    public getOriginFirstPacked(): LineCol | undefined {
        return this.originFirstPacked;
    }

    /** @internal Raw packed line/col word of the statement end. */
    public getOriginLastPacked(): LineCol | undefined {
        return this.originLastPacked;
    }

    /** @internal Sets the origin span from raw packed line/col words. */
    public setOriginPositionPacked(first: LineCol, last: LineCol): void {
        this.originFirstPacked = first;
        this.originLastPacked = last;
    }

    abstract toString(): string;

    public setText(text: string): void {
        this.text = text;
    }

    /**
     * @deprecated Source text is now stored on ArkFile only. This method has no effect.
     * @param originalText - The source text (ignored).
     */
    public setOriginalText(originalText: string): void {}

    /**
     * Returns the source text of this statement extracted from the declaring ArkFile
     * using the statement's origin position. Implements lazy loading with caching.
     * @returns The source text, or undefined if the statement was automatically generated
     *          during IR construction or if the extraction fails.
     */
    public getOriginalText(): string | undefined {
        if (this.sourceCode !== undefined) {
            return this.sourceCode;
        }
        const first = this.originFirstPacked;
        const last = this.originLastPacked;
        if (first === undefined || last === undefined) {
            return undefined;
        }
        const arkFile = this.getCfg().getDeclaringMethod()?.getDeclaringArkFile();
        const code = arkFile.getSourceTextByFullPosition(FullPosition.fromPacked(first, last));
        if (code !== undefined) {
            this.sourceCode = code;
        }
        return code;
    }

    /**
     * Returns the absolute full position of this statement's invoke.
     * Start is the callee identifier; end is the CallExpression span end (right of `)`),
     * same half-open convention as {@link getOriginFullPosition}.
     * The span is captured from the AST at IR construction.
     * @returns Absolute `FullPosition` of `methodName(...)`, or `FullPosition.DEFAULT` if not found.
     */
    public getInvokeFullPosition(): FullPosition {
        let invoke: AbstractInvokeExpr | undefined;
        if (this instanceof ArkInvokeStmt) {
            invoke = this.getInvokeExpr();
        } else if (this instanceof ArkAssignStmt && this.getRightOp() instanceof AbstractInvokeExpr) {
            invoke = this.getRightOp() as AbstractInvokeExpr;
        } else {
            return FullPosition.DEFAULT;
        }
        if (!invoke) {
            return FullPosition.DEFAULT;
        }
        return invoke.getInvokeFullPosition() ?? FullPosition.DEFAULT;
    }

    /**
     * Clears the cached source text, forcing re-extraction on next getOriginalText call.
     */
    public clearSourceCode(): void {
        this.sourceCode = undefined;
    }

    /** @internal Installs already-packed operand positions in interleaved [first, last] words; takes ownership of the array. */
    public setOperandOriginalPositionsPacked(packed: LineCol[]): void {
        this.operandPositionsPacked = packed;
        this.operandPositionsPoolOffset = 0;
    }

    public setOperandOriginalPositions(operandOriginalPositions: FullPosition[]): void {
        const packed = new Array<LineCol>(operandOriginalPositions.length * 2);
        for (let i = 0; i < operandOriginalPositions.length; i++) {
            const position = operandOriginalPositions[i];
            if (position === undefined || position === null) {
                packed[2 * i] = FullPosition.DEFAULT.getFirstPacked();
                packed[2 * i + 1] = FullPosition.DEFAULT.getLastPacked();
            } else {
                packed[2 * i] = position.getFirstPacked();
                packed[2 * i + 1] = position.getLastPacked();
            }
        }
        this.operandPositionsPacked = packed;
        this.operandPositionsPoolOffset = 0;
    }

    public getOperandOriginalPositions(): FullPosition[] | undefined {
        const info = this.getOperandPositionsStorage();
        if (info === undefined) {
            return undefined;
        }
        const positions = new Array<FullPosition>(info.wordCount >> 1);
        for (let i = 0; i < positions.length; i++) {
            const wordIndex = info.base + 2 * i;
            positions[i] = FullPosition.fromPacked(info.words[wordIndex], info.words[wordIndex + 1]);
        }
        return positions;
    }

    /** @internal Packed [first, last] of the operand at the given index/operand; undefined when absent. */
    public getOperandOriginalPositionPacked(indexOrOperand: number | Value): LineCol[] | undefined {
        const words = this.getOperandPositionWords(indexOrOperand);
        if (words === undefined) {
            return undefined;
        }
        return [words.words[words.wordIndex], words.words[words.wordIndex + 1]];
    }

    public getOperandOriginalPosition(indexOrOperand: number | Value): FullPosition | null {
        const words = this.getOperandPositionWords(indexOrOperand);
        if (words === undefined) {
            return null;
        }
        return FullPosition.fromPacked(words.words[words.wordIndex], words.words[words.wordIndex + 1]);
    }

    /** @internal Resolves the current packed words without changing storage state. */
    private getOperandPositionsStorage():
        | { pooled: true; words: Int32Array; base: number; wordCount: number }
        | { pooled: false; words: LineCol[]; base: number; wordCount: number }
        | undefined {
        const offset = this.operandPositionsPoolOffset;
        const storage = this.operandPositionsPacked;
        if (offset > 0) {
            if (!(storage instanceof Int32Array)) {
                logger.error(`Operand positions pool offset is set (${offset}) but storage is not an Int32Array.`);
                return undefined;
            }
            return { pooled: true, words: storage, base: offset + 1, wordCount: storage[offset] };
        }
        if (storage === undefined) {
            return undefined;
        }
        if (!Array.isArray(storage)) {
            logger.error('Operand positions pool offset is 0 but storage is not a private array.');
            return undefined;
        }
        return { pooled: false, words: storage, base: 0, wordCount: storage.length };
    }

    private getOperandPositionWords(indexOrOperand: number | Value): { words: Int32Array | LineCol[]; wordIndex: number } | undefined {
        const info = this.getOperandPositionsStorage();
        if (info === undefined) {
            return undefined;
        }
        const index = typeof indexOrOperand === 'number' ? indexOrOperand : IRUtils.findOperandIdx(this, indexOrOperand);
        if (index < 0 || index >= info.wordCount >> 1) {
            return undefined;
        }
        return { words: info.words, wordIndex: info.base + 2 * index };
    }

    /** @internal Returns a copy of the packed words without detaching from the pool. */
    public copyOperandPositionsPacked(): LineCol[] | undefined {
        const info = this.getOperandPositionsStorage();
        if (info === undefined) {
            return undefined;
        }
        const packed = new Array<LineCol>(info.wordCount);
        for (let i = 0; i < info.wordCount; i++) {
            packed[i] = info.words[info.base + i];
        }
        return packed;
    }

    /**
     * @internal Materializes the packed words into a private array so callers can splice them.
     * A pooled statement is detached from the shared pool in the process.
     */
    public materializeOperandPositionsPacked(): LineCol[] | undefined {
        const info = this.getOperandPositionsStorage();
        if (info === undefined) {
            return undefined;
        }
        if (!info.pooled) {
            return info.words;
        }
        const packed = new Array<LineCol>(info.wordCount);
        for (let i = 0; i < info.wordCount; i++) {
            packed[i] = info.words[info.base + i];
        }
        this.operandPositionsPacked = packed;
        this.operandPositionsPoolOffset = 0;
        return packed;
    }

    /**
     * @internal Splices a pooled record in place. Returns false when the caller must materialize
     * (unpooled statement, or a grow that cannot fit into the pre-allocated record).
     * A shrink leaves the trailing words as pool slack; the updated wordCount makes them unreachable.
     */
    public trySpliceOperandPositionsPackedInPool(start: number, deleteWordCount: number, insertWordCount: number): boolean {
        const info = this.getOperandPositionsStorage();
        if (info === undefined || !info.pooled) {
            return false;
        }
        const deleteWords = deleteWordCount > 0 ? deleteWordCount : 0;
        const insertWords = insertWordCount > 0 ? insertWordCount : 0;
        if (insertWords > deleteWords) {
            return false;
        }
        if (deleteWords === 0 && insertWords === 0) {
            return true;
        }
        if (start < 0 || start + deleteWords > info.wordCount) {
            return false;
        }
        const words = info.words;
        const base = info.base;
        const tailStart = base + start + deleteWords;
        const tailEnd = base + info.wordCount;
        const destStart = base + start + insertWords;
        if (tailStart < tailEnd) {
            words.copyWithin(destStart, tailStart, tailEnd);
        }
        for (let i = 0; i < insertWords; i += 2) {
            words[destStart + i] = FullPosition.DEFAULT.getFirstPacked();
            words[destStart + i + 1] = FullPosition.DEFAULT.getLastPacked();
        }
        words[base - 1] = info.wordCount - deleteWords + insertWords;
        return true;
    }

    /** @internal Number of packed words for this statement's operands; -1 when no positions exist. */
    public getOperandPositionsPackedWordCount(): number {
        const info = this.getOperandPositionsStorage();
        return info !== undefined ? info.wordCount : -1;
    }

    /** @internal Writes the current packed operands into the body pool and returns the next offset. */
    public compactOperandPositions(pool: Int32Array, offset: number): number {
        const info = this.getOperandPositionsStorage();
        if (info === undefined || info.wordCount === 0) {
            return offset;
        }
        pool[offset] = info.wordCount;
        for (let i = 0; i < info.wordCount; i++) {
            pool[offset + 1 + i] = info.words[info.base + i];
        }
        this.operandPositionsPacked = pool;
        this.operandPositionsPoolOffset = offset;
        return offset + info.wordCount + 1;
    }

    /** @internal Copies packed operand words from another statement. */
    public copyOperandOriginalPositionsFrom(source: Stmt): void {
        const info = source.getOperandPositionsStorage();
        if (info === undefined) {
            this.operandPositionsPacked = [];
            this.operandPositionsPoolOffset = 0;
            return;
        }
        const packed = new Array<LineCol>(info.wordCount);
        for (let i = 0; i < info.wordCount; i++) {
            packed[i] = info.words[info.base + i];
        }
        this.operandPositionsPacked = packed;
        this.operandPositionsPoolOffset = 0;
    }
}

export class ArkAssignStmt extends Stmt {
    private leftOp: Value;
    private rightOp: Value;

    /** @deprecated Use `new ArkAssignStmt(leftOp, rightOp, block)`. */
    constructor(leftOp: Value, rightOp: Value);
    constructor(leftOp: Value, rightOp: Value, block: BasicBlock);
    constructor(leftOp: Value, rightOp: Value, block?: BasicBlock) {
        super(block);
        this.leftOp = leftOp;
        this.rightOp = rightOp;
    }

    /**
     * Returns the left operand of the assigning statement.
     * @returns The left operand of the assigning statement.
     * @example
     * 1. If the statement is `a=b;`, the right operand is `a`; if the statement is `dd = cc + 5;`, the right operand
     *     is `cc`.
     */
    public getLeftOp(): Value {
        return this.leftOp;
    }

    public setLeftOp(newLeftOp: Value): void {
        this.leftOp = newLeftOp;
    }

    /**
     * Returns the right operand of the assigning statement.
     * @returns The right operand of the assigning statement.
     * @example
     * 1. If the statement is `a=b;`, the right operand is `b`; if the statement is `dd = cc + 5;`, the right operand
     *     is `cc + 5`.
     * 2. Get the rightOp from stmt.
     ```typescript
     const rightOp = stmt.getRightOp();
     ```
     */
    public getRightOp(): Value {
        return this.rightOp;
    }

    public setRightOp(rightOp: Value): void {
        this.rightOp = rightOp;
    }

    public toString(): string {
        const str = this.getLeftOp() + ' = ' + this.getRightOp();
        return str;
    }

    public getDef(): Value | null {
        return this.leftOp;
    }

    public getUses(acc: Value[] = []): Value[] {
        this.leftOp.getUses(acc);
        acc.push(this.rightOp);
        this.rightOp.getUses(acc);
        return acc;
    }
}

export class ArkInvokeStmt extends Stmt {
    private invokeExpr: AbstractInvokeExpr;

    /** @deprecated Use `new ArkInvokeStmt(invokeExpr, block)`. */
    constructor(invokeExpr: AbstractInvokeExpr);
    constructor(invokeExpr: AbstractInvokeExpr, block: BasicBlock);
    constructor(invokeExpr: AbstractInvokeExpr, block?: BasicBlock) {
        super(block);
        this.invokeExpr = invokeExpr;
    }

    public replaceInvokeExpr(newExpr: AbstractInvokeExpr): void {
        this.invokeExpr = newExpr;
    }

    public getInvokeExpr(): AbstractInvokeExpr {
        return this.invokeExpr;
    }

    public toString(): string {
        const str = this.invokeExpr.toString();
        return str;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.invokeExpr);
        this.invokeExpr.getUses(acc);
        return acc;
    }
}

export class ArkIfStmt extends Stmt {
    private conditionExpr: ArkConditionExpr;

    /** @deprecated Use `new ArkIfStmt(conditionExpr, block)`. */
    constructor(conditionExpr: ArkConditionExpr);
    constructor(conditionExpr: ArkConditionExpr, block: BasicBlock);
    constructor(conditionExpr: ArkConditionExpr, block?: BasicBlock) {
        super(block);
        this.conditionExpr = conditionExpr;
    }

    /**
     * The condition expression consisit of two values as operands and one binary operator as operator.
     * The operator can indicate the relation between the two values, e.g., `<`, `<=`,`>`, `>=`, `==`, `!=`, `===`,
     * `!==`.
     * @returns a condition expression.
     * @example
     * 1. When a statement is `if (a > b)`, the operands are `a` and `b`, the operator is `<`. Therefore, the condition
     *     expression is `a > b`.
     * 2. get a conditon expr from a condition statement.
     ```typescript
     let expr = (this.original as ArkIfStmt).getConditionExpr();
     ```
     */
    public getConditionExpr(): ArkConditionExpr {
        return this.conditionExpr;
    }

    public setConditionExpr(newConditionExpr: ArkConditionExpr): void {
        this.conditionExpr = newConditionExpr;
    }

    public isBranch(): boolean {
        return true;
    }

    public getExpectedSuccessorCount(): number {
        return 2;
    }

    public toString(): string {
        const str = 'if ' + this.conditionExpr;
        return str;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.conditionExpr);
        this.conditionExpr.getUses(acc);
        return acc;
    }
}

export class ArkReturnStmt extends Stmt {
    private op: Value;

    /** @deprecated Use `new ArkReturnStmt(op, block)`. */
    constructor(op: Value);
    constructor(op: Value, block: BasicBlock);
    constructor(op: Value, block?: BasicBlock) {
        super(block);
        this.op = op;
    }

    public getExpectedSuccessorCount(): number {
        return 0;
    }

    public getOp(): Value {
        return this.op;
    }

    public setReturnValue(returnValue: Value): void {
        this.op = returnValue;
    }

    public toString(): string {
        const str = 'return ' + this.op;
        return str;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.op);
        this.op.getUses(acc);
        return acc;
    }
}

export class ArkReturnVoidStmt extends Stmt {
    /** @deprecated Use `new ArkReturnVoidStmt(block)`. */
    constructor();
    constructor(block: BasicBlock);
    constructor(block?: BasicBlock) {
        super(block);
    }

    public getExpectedSuccessorCount(): number {
        return 0;
    }

    public toString(): string {
        const str = 'return';
        return str;
    }
}

export class ArkThrowStmt extends Stmt {
    private op: Value;

    /** @deprecated Use `new ArkThrowStmt(op, block)`. */
    constructor(op: Value);
    constructor(op: Value, block: BasicBlock);
    constructor(op: Value, block?: BasicBlock) {
        super(block);
        this.op = op;
    }

    public getOp(): Value {
        return this.op;
    }

    public setOp(newOp: Value): void {
        this.op = newOp;
    }

    public toString(): string {
        const str = 'throw ' + this.op;
        return str;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.op);
        this.op.getUses(acc);
        return acc;
    }
}

/**
 * Statement of type alias definition combines with the left hand as {@link AliasType} and right hand as {@link AliasTypeExpr}.
 * @category core/base/stmt
 * @extends Stmt
 * @example
 ```typescript
 type A = string;
 type B = import('./abc').TypeB;

 let c = 123;
 declare type C = typeof c;
 ```
 */
export class ArkAliasTypeDefineStmt extends Stmt {
    private aliasTypeID: number;
    private aliasTypeExpr: AliasTypeExpr;

    /** @deprecated Use `new ArkAliasTypeDefineStmt(aliasType, typeAliasExpr, block)`. */
    constructor(aliasType: AliasType, typeAliasExpr: AliasTypeExpr);
    /** @deprecated Use `new ArkAliasTypeDefineStmt(aliasTypeID, typeAliasExpr, block)`. */
    constructor(aliasTypeID: number, typeAliasExpr: AliasTypeExpr);
    constructor(aliasType: AliasType, typeAliasExpr: AliasTypeExpr, block: BasicBlock);
    constructor(aliasTypeID: number, typeAliasExpr: AliasTypeExpr, block: BasicBlock);
    constructor(aliasTypeOrID: AliasType | number, typeAliasExpr: AliasTypeExpr, block?: BasicBlock) {
        super(block);
        this.aliasTypeID = typeof aliasTypeOrID === 'number' ? aliasTypeOrID : internChild(aliasTypeOrID);
        this.aliasTypeExpr = typeAliasExpr;
    }

    public getAliasType(): AliasType {
        return resolveChild(this.aliasTypeID) as AliasType;
    }

    /** @internal 持有点 ID 直读（拷贝构造等已有 ID 场景免反查）。 */
    public getAliasTypeID(): number {
        return this.aliasTypeID;
    }

    /** @internal 演进写回（推导期 alias 声明体 unclear → clear 时经工厂构造新实例替换持有）。 */
    public setAliasType(aliasType: AliasType): void {
        this.aliasTypeID = internChild(aliasType);
    }

    /** @internal 演进写回 ID 直通（演进点手头已有新 TypeID，免实例往返）。 */
    public setAliasTypeID(id: number): void {
        this.aliasTypeID = id;
    }

    public getAliasTypeExpr(): AliasTypeExpr {
        return this.aliasTypeExpr;
    }

    public getAliasName(): string {
        return this.getAliasType().getName();
    }

    public toString(): string {
        let str = `type ${this.getAliasType().toString()} = ${this.getAliasTypeExpr().toString()}`;
        if (this.getAliasType().containsModifier(ModifierType.DECLARE)) {
            str = 'declare ' + str;
        }
        if (this.getAliasType().containsModifier(ModifierType.EXPORT)) {
            str = 'export ' + str;
        }
        return str;
    }

    public getUses(acc: Value[] = []): Value[] {
        for (const e of this.getTypeExprs()) {
            e.getUses(acc);
        }
        acc.push(this.aliasTypeExpr);
        return acc;
    }

    public getTypeExprs(): AbstractTypeExpr[] {
        function getTypeExprsInType(originalObject: Type): AbstractTypeExpr[] {
            let typeExprs: AbstractTypeExpr[] = [];
            if (originalObject instanceof AbstractTypeExpr) {
                typeExprs.push(originalObject);
            } else if (originalObject instanceof ArrayType) {
                typeExprs.push(...getTypeExprsInType(originalObject.getBaseType()));
            } else if (originalObject instanceof UnionType || originalObject instanceof IntersectionType || originalObject instanceof TupleType) {
                for (const member of originalObject.getTypes()) {
                    typeExprs.push(...getTypeExprsInType(member));
                }
            }
            return typeExprs;
        }

        const originalObject = this.getAliasTypeExpr().getOriginalObject();
        if (originalObject instanceof Type) {
            return getTypeExprsInType(originalObject);
        }
        return [];
    }
}
