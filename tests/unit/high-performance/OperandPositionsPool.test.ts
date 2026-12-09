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

import { describe, expect, it } from 'vitest';
import { ArkAssignStmt, ArkInstanceFieldRef, ArkStaticFieldRef, BasicBlock, Cfg, FieldSignature, FullPosition, Local, NumberType, Stmt } from '../../../src';
import { ArkBody } from '../../../src/core/model/ArkBody';
import { IRUtils } from '../../../src/core/common/IRUtils';

function position(line: number, col: number): FullPosition {
    return new FullPosition(line, col, line, col + 1);
}

function poolOffset(stmt: Stmt): number {
    return (stmt as unknown as { operandPositionsPoolOffset: number }).operandPositionsPoolOffset;
}

function createBody(operandPositions: FullPosition[][]): { stmts: Stmt[]; body: ArkBody } {
    const cfg = new Cfg();
    const block = new BasicBlock(0, cfg);
    const stmts: Stmt[] = [];
    for (let i = 0; i < operandPositions.length; i++) {
        const stmt = new ArkAssignStmt(new Local(`l${i}`), new Local(`r${i}`), block);
        stmt.setOperandOriginalPositions(operandPositions[i]);
        stmts.push(stmt);
    }
    cfg.setStartingStmt(stmts[0]);
    const body = new ArkBody(new Set<Local>(), cfg);
    return { stmts, body };
}

describe('operand positions body pool', () => {
    it('pools three-position statements and reads coordinates back', () => {
        const positions = [position(1, 1), position(2, 3), position(3, 5)];
        const { stmts, body } = createBody([positions, positions, positions]);

        body.compactAllStmtsOperandPositions();

        const pool = body.getOperandPositionsPool();
        expect(pool).toBeDefined();
        expect(pool![0]).toBe(0);
        expect(pool![1]).toBe(6);
        expect(pool![2]).toBe(positions[0].getFirstPacked());

        for (const stmt of stmts) {
            expect(poolOffset(stmt)).toBeGreaterThan(0);
            expect(stmt.getOperandPositionsPackedWordCount()).toBe(6);
            const read = stmt.getOperandOriginalPositions()!;
            expect(read).toHaveLength(3);
            expect(read[0]!.getFirstLine()).toBe(1);
            expect(read[1]!.getFirstCol()).toBe(3);
            expect(read[2]!.getLastCol()).toBe(6);
            expect(stmt.getOperandOriginalPosition(0)!.getFirstLine()).toBe(1);
            expect(stmt.getOperandOriginalPosition(2)!.getFirstCol()).toBe(5);
        }
    });

    it('materializes a private array before mutation and leaves other statements pooled', () => {
        const positions = [position(1, 1), position(2, 3), position(3, 5)];
        const { stmts, body } = createBody([positions, positions, positions]);
        body.compactAllStmtsOperandPositions();

        const merged = stmts[0].materializeOperandPositionsPacked()!;
        expect(poolOffset(stmts[0])).toBe(0);
        expect(merged).toHaveLength(6);
        expect(poolOffset(stmts[1])).toBeGreaterThan(0);
        expect(stmts[1].getOperandOriginalPositions()).toHaveLength(3);
    });

    it('does not materialize pooled statements when adjust is a no-op', () => {
        const positions = [position(1, 1), position(2, 3), position(3, 5)];
        const { stmts, body } = createBody([positions, positions, positions]);
        body.compactAllStmtsOperandPositions();
        const stmt = stmts[0];
        expect(poolOffset(stmt)).toBeGreaterThan(0);

        IRUtils.adjustOperandOriginalPositions(stmt, new Local('a'), new Local('b'));

        expect(poolOffset(stmt)).toBeGreaterThan(0);
        expect(stmt.getOperandOriginalPositions()).toHaveLength(3);
    });

    it('copies packed words without detaching from the pool', () => {
        const positions = [position(1, 1), position(2, 3), position(3, 5)];
        const { stmts, body } = createBody([positions, positions, positions]);
        body.compactAllStmtsOperandPositions();

        const copied = stmts[0].copyOperandPositionsPacked()!;
        expect(copied).toHaveLength(6);
        expect(copied[0]).toBe(positions[0].getFirstPacked());
        expect(poolOffset(stmts[0])).toBeGreaterThan(0);
        expect(stmts[0].getOperandPositionsPackedWordCount()).toBe(6);
    });

    it('represents missing positions as the shared DEFAULT', () => {
        const withMissing = [position(1, 1), undefined as unknown as FullPosition, position(2, 2)];
        const { stmts, body } = createBody([withMissing, withMissing, withMissing]);
        body.compactAllStmtsOperandPositions();

        expect(body.getOperandPositionsPool()).toBeDefined();
        const read = stmts[0].getOperandOriginalPositions()!;
        expect(read[0]!.getFirstLine()).toBe(1);
        expect(read[1]).toBe(FullPosition.DEFAULT);
        expect(read[1]!.getFirstLine()).toBe(-1);
        expect(read[2]!.getFirstLine()).toBe(2);
    });

    it('decodes negative packed coordinates without treating them as holes', () => {
        const highLine = [new FullPosition(40000, 2, 40000, 3), position(1, 1), position(2, 2)];
        const { stmts, body } = createBody([highLine, highLine, highLine]);
        body.compactAllStmtsOperandPositions();

        expect(body.getOperandPositionsPool()).toBeDefined();
        const read = stmts[0].getOperandOriginalPositions()!;
        expect(read[0]!.getFirstLine()).toBe(40000);
        expect(read[0]!.getLastCol()).toBe(3);
        expect(read[1]!.getFirstLine()).toBe(1);
    });

    it('does not pool bodies below the slot threshold', () => {
        const { stmts, body } = createBody([[position(1, 1)]]);
        body.compactAllStmtsOperandPositions();

        expect(body.getOperandPositionsPool()).toBeUndefined();
        expect(poolOffset(stmts[0])).toBe(0);
        expect(stmts[0].getOperandOriginalPositions()).toHaveLength(1);
    });

    it('splices a pooled record in place for shrink', () => {
        const positions = [position(1, 1), position(2, 3), position(3, 5)];
        const { stmts, body } = createBody([positions, positions, positions]);
        body.compactAllStmtsOperandPositions();
        const stmt = stmts[0];
        const offsetBefore = poolOffset(stmt);
        expect(offsetBefore).toBeGreaterThan(0);

        expect(stmt.trySpliceOperandPositionsPackedInPool(2, 2, 0)).toBe(true);

        expect(poolOffset(stmt)).toBe(offsetBefore);
        expect(stmt.getOperandPositionsPackedWordCount()).toBe(4);
        const read = stmt.getOperandOriginalPositions()!;
        expect(read).toHaveLength(2);
        expect(read[1]!.getFirstLine()).toBe(3);
        expect(stmts[1].getOperandOriginalPositions()).toHaveLength(3);
    });

    it('refuses to grow a pooled record in place', () => {
        const positions = [position(1, 1), position(2, 3), position(3, 5)];
        const { stmts, body } = createBody([positions, positions, positions]);
        body.compactAllStmtsOperandPositions();
        const stmt = stmts[0];

        expect(stmt.trySpliceOperandPositionsPackedInPool(2, 0, 2)).toBe(false);
        expect(poolOffset(stmt)).toBeGreaterThan(0);
        expect(stmt.getOperandPositionsPackedWordCount()).toBe(6);
        expect(stmt.getOperandOriginalPositions()).toHaveLength(3);
    });

    it('refuses in-place splice for a private array', () => {
        const { stmts } = createBody([[position(1, 1)]]);

        expect(stmts[0].trySpliceOperandPositionsPackedInPool(0, 2, 0)).toBe(false);
        expect(poolOffset(stmts[0])).toBe(0);
    });

    it('keeps a pooled statement in the pool when a value replacement shrinks its operands', () => {
        const numTypeID = NumberType.getInstanceID();
        const instanceRef = new ArkInstanceFieldRef(new Local('base'), new FieldSignature('foo', 0, numTypeID, false));
        const staticRef = new ArkStaticFieldRef(new FieldSignature('foo', 0, numTypeID, true));
        const positions = [position(1, 1), position(2, 3), position(3, 5)];
        const cfg = new Cfg();
        const block = new BasicBlock(0, cfg);
        const stmts: Stmt[] = [];
        for (let i = 0; i < 3; i++) {
            const stmt = new ArkAssignStmt(new Local(`l${i}`), instanceRef, block);
            stmt.setOperandOriginalPositions(positions);
            stmts.push(stmt);
        }
        cfg.setStartingStmt(stmts[0]);
        const body = new ArkBody(new Set<Local>(), cfg);
        body.compactAllStmtsOperandPositions();
        const target = stmts[0];
        const offsetBefore = poolOffset(target);
        expect(offsetBefore).toBeGreaterThan(0);
        expect(target.getOperandPositionsPackedWordCount()).toBe(6);

        IRUtils.adjustOperandOriginalPositions(target, instanceRef, staticRef);

        expect(poolOffset(target)).toBe(offsetBefore);
        expect(target.getOperandPositionsPackedWordCount()).toBe(4);
        const read = target.getOperandOriginalPositions()!;
        expect(read).toHaveLength(2);
        expect(read[1]!.getFirstLine()).toBe(2);
    });
});
