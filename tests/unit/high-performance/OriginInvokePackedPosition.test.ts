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
import { ArkInvokeStmt, ArkReturnVoidStmt, ArkStaticInvokeExpr, BasicBlock, Cfg, FullPosition, LineColPosition, MethodSignature } from '../../../src';

const MAX = 0xffff;

function newBlock(): BasicBlock {
    return new BasicBlock(0, new Cfg());
}

function newStmt(): ArkReturnVoidStmt {
    return new ArkReturnVoidStmt(newBlock());
}

describe('Stmt origin position packed storage', () => {
    it('returns undefined when no origin position is set', () => {
        const stmt = newStmt();
        expect(stmt.getOriginFullPosition()).toBeUndefined();
        expect(stmt.getOriginPositionInfo()).toBe(LineColPosition.DEFAULT);
    });

    it('round-trips a normal origin position', () => {
        const stmt = newStmt();
        stmt.setOriginFullPosition(new FullPosition(3, 4, 5, 6));
        const position = stmt.getOriginFullPosition();
        expect(position).toBeDefined();
        expect(position!.getFirstLine()).toBe(3);
        expect(position!.getFirstCol()).toBe(4);
        expect(position!.getLastLine()).toBe(5);
        expect(position!.getLastCol()).toBe(6);
    });

    it('materializes DEFAULT as the shared singleton', () => {
        const stmt = newStmt();
        stmt.setOriginFullPosition(FullPosition.DEFAULT);
        expect(stmt.getOriginFullPosition()).toBe(FullPosition.DEFAULT);
        expect(stmt.getOriginPositionInfo().getLineNo()).toBe(-1);
    });

    it('round-trips the maximum packed coordinates', () => {
        const stmt = newStmt();
        stmt.setOriginFullPosition(new FullPosition(MAX, MAX, MAX, MAX));
        const position = stmt.getOriginFullPosition();
        expect(position!.getFirstLine()).toBe(MAX);
        expect(position!.getFirstCol()).toBe(MAX);
        expect(position!.getLastLine()).toBe(MAX);
        expect(position!.getLastCol()).toBe(MAX);
    });

    it('setOriginPositionInfo points first and last at the same coordinate', () => {
        const stmt = newStmt();
        stmt.setOriginPositionInfo(new LineColPosition(10, 20));
        const position = stmt.getOriginFullPosition();
        expect(position!.getFirstLine()).toBe(10);
        expect(position!.getFirstCol()).toBe(20);
        expect(position!.getLastLine()).toBe(10);
        expect(position!.getLastCol()).toBe(20);
        expect(stmt.getOriginPositionInfo().getLineNo()).toBe(10);
        expect(stmt.getOriginPositionInfo().getColNo()).toBe(20);
    });
});

describe('Stmt origin packed accessors', () => {
    it('returns undefined packed words when no origin is set', () => {
        const stmt = newStmt();
        expect(stmt.getStartPositionPacked()).toBeUndefined();
        expect(stmt.getEndPositionPacked()).toBeUndefined();
    });

    it('setOriginPositionPacked matches setOriginFullPosition', () => {
        const expected = new FullPosition(21, 22, 23, 24);
        const viaPacked = newStmt();
        viaPacked.setOriginFullPositionPacked(expected.getFirstPacked(), expected.getLastPacked());
        const viaFull = newStmt();
        viaFull.setOriginFullPosition(expected);
        expect(viaPacked.getStartPositionPacked()).toBe(viaFull.getStartPositionPacked());
        expect(viaPacked.getEndPositionPacked()).toBe(viaFull.getEndPositionPacked());
        expect(viaPacked.getOriginFullPosition()!.getFirstLine()).toBe(21);
        expect(viaPacked.getOriginFullPosition()!.getLastCol()).toBe(24);
    });

    it('round-trips maximum packed origin coordinates', () => {
        const stmt = newStmt();
        const max = new FullPosition(MAX, MAX, MAX, MAX);
        stmt.setOriginFullPositionPacked(max.getFirstPacked(), max.getLastPacked());
        expect(stmt.getStartPositionPacked()).toBe(max.getFirstPacked());
        expect(stmt.getOriginFullPosition()!.getLastLine()).toBe(MAX);
    });
});

describe('Stmt operand position packed accessors', () => {
    it('copyOperandPositionsFrom copies packed words and materializes coordinates', () => {
        const first = new FullPosition(1, 2, 3, 4);
        const second = new FullPosition(5, 6, 7, 8);
        const source = newStmt();
        source.setOperandOriginalPositions([first, second]);
        const target = newStmt();
        target.copyOperandOriginalPositionsFrom(source);

        const expected = [first.getFirstPacked(), first.getLastPacked(), second.getFirstPacked(), second.getLastPacked()];
        expect(target.copyOperandPositionsPacked()).toEqual(expected);
        expect(target.materializeOperandPositionsPacked()).not.toBe(source.materializeOperandPositionsPacked());
        const positions = target.getOperandOriginalPositions()!;
        expect(positions).toHaveLength(2);
        expect(positions[0]!.getFirstLine()).toBe(1);
        expect(positions[0]!.getLastCol()).toBe(4);
        expect(positions[1]!.getFirstLine()).toBe(5);
        expect(positions[1]!.getLastCol()).toBe(8);
    });

    it('copyOperandPositionsFrom copies an empty position array', () => {
        const source = newStmt();
        const target = newStmt();
        target.copyOperandOriginalPositionsFrom(source);
        expect(target.copyOperandPositionsPacked()).toEqual([]);
        expect(target.getOperandOriginalPositions()).toEqual([]);
    });
});

describe('FullPosition packed normalization', () => {
    it('normalizes negative four-tuple coordinates to DEFAULT packed words', () => {
        const position = new FullPosition(-2, -2, -2, -2);
        expect(position.getFirstPacked()).toBe(0);
        expect(position.getLastPacked()).toBe(0);
        expect(position.getFirstLine()).toBe(-1);
    });

    it('fromPacked(0, 0) returns the shared DEFAULT singleton', () => {
        expect(FullPosition.fromPacked(0, 0)).toBe(FullPosition.DEFAULT);
    });
});

describe('AbstractInvokeExpr invoke position packed storage', () => {
    it('returns undefined when no invoke position is set', () => {
        const invoke = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        expect(invoke.getInvokeFullPosition()).toBeUndefined();
        expect(invoke.getStartPositionPacked()).toBeUndefined();
        expect(invoke.getEndPositionPacked()).toBeUndefined();
    });

    it('round-trips a normal invoke position', () => {
        const invoke = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        invoke.setInvokeFullPosition(new FullPosition(7, 8, 9, 10));
        const position = invoke.getInvokeFullPosition();
        expect(position!.getFirstLine()).toBe(7);
        expect(position!.getFirstCol()).toBe(8);
        expect(position!.getLastLine()).toBe(9);
        expect(position!.getLastCol()).toBe(10);
    });

    it('materializes DEFAULT as the shared singleton', () => {
        const invoke = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        invoke.setInvokeFullPosition(FullPosition.DEFAULT);
        expect(invoke.getInvokeFullPosition()).toBe(FullPosition.DEFAULT);
    });

    it('round-trips the maximum packed coordinates', () => {
        const invoke = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        invoke.setInvokeFullPosition(new FullPosition(MAX, MAX, MAX, MAX));
        const position = invoke.getInvokeFullPosition();
        expect(position!.getFirstLine()).toBe(MAX);
        expect(position!.getLastCol()).toBe(MAX);
    });

    it('setInvokePositionPacked and packed getters round-trip', () => {
        const expected = new FullPosition(11, 12, 13, 14);
        const invoke = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        invoke.setInvokePositionPacked(expected.getFirstPacked(), expected.getLastPacked());
        expect(invoke.getStartPositionPacked()).toBe(expected.getFirstPacked());
        expect(invoke.getEndPositionPacked()).toBe(expected.getLastPacked());
        const position = invoke.getInvokeFullPosition();
        expect(position!.getFirstLine()).toBe(11);
        expect(position!.getFirstCol()).toBe(12);
        expect(position!.getLastLine()).toBe(13);
        expect(position!.getLastCol()).toBe(14);
    });

    it('StmtUseReplacer transfers invoke position without materializing', () => {
        const block = newBlock();
        const oldInvoke = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        oldInvoke.setInvokeFullPosition(new FullPosition(15, 16, 17, 18));
        const stmt = new ArkInvokeStmt(oldInvoke, block);
        const newInvoke = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        stmt.replaceUse(oldInvoke, newInvoke);
        expect(newInvoke.getInvokeFullPosition()!.getFirstLine()).toBe(15);
        expect(newInvoke.getInvokeFullPosition()!.getLastCol()).toBe(18);
    });
});
