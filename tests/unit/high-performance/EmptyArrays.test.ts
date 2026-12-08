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
import {
    ArkField,
    ArkReturnVoidStmt,
    ArkStaticInvokeExpr,
    BasicBlock,
    Cfg,
    Local,
    MethodSignature,
    MethodSubSignature,
    UnknownType,
} from '../../../src';
import { EMPTY_STMTS, EMPTY_VALUES } from '../../../src/core/base/Value';
import { EMPTY_METHOD_PARAMETERS } from '../../../src/core/model/ArkSignature';
import { ArkPhiExpr } from '../../../src/core/base/Expr';

describe('frozen shared empty arrays', () => {
    it('EMPTY_VALUES is frozen and shared by getUses()', () => {
        expect(Object.isFrozen(EMPTY_VALUES)).toBe(true);
        expect(new ArkReturnVoidStmt().getUses()).toBe(EMPTY_VALUES);
        expect(() => EMPTY_VALUES.push(null as never)).toThrow(TypeError);
        expect(() => {
            EMPTY_VALUES[0] = null as never;
        }).toThrow(TypeError);
        expect(EMPTY_VALUES.length).toBe(0);
    });

    it('EMPTY_STMTS is frozen and shared by usedStmts and initializer', () => {
        expect(Object.isFrozen(EMPTY_STMTS)).toBe(true);

        const localA = new Local('a');
        const localB = new Local('b');
        expect(localA.getUsedStmts()).toBe(EMPTY_STMTS);
        expect(localB.getUsedStmts()).toBe(EMPTY_STMTS);

        const field = new ArkField();
        expect(field.getInitializer()).toBe(EMPTY_STMTS);

        expect(() => EMPTY_STMTS.push(new ArkReturnVoidStmt())).toThrow(TypeError);
        expect(() => field.getInitializer().push(new ArkReturnVoidStmt())).toThrow(TypeError);
        expect(EMPTY_STMTS.length).toBe(0);
    });

    it('EMPTY_METHOD_PARAMETERS is frozen and used by zero-parameter signatures', () => {
        expect(Object.isFrozen(EMPTY_METHOD_PARAMETERS)).toBe(true);

        const subSignature = new MethodSubSignature('foo', [], UnknownType.getInstanceID());
        expect(subSignature.getParameters()).toBe(EMPTY_METHOD_PARAMETERS);
        expect(() => subSignature.getParameters().push(null as never)).toThrow(TypeError);
        expect(EMPTY_METHOD_PARAMETERS.length).toBe(0);
    });

    it('Cfg def-use chain empty list is frozen', () => {
        const cfg = new Cfg();
        expect(Object.isFrozen(cfg.getDefUseChains())).toBe(true);
        expect(() => cfg.getDefUseChains().push(null as never)).toThrow(TypeError);
    });

    it('setArgs can replace shared empty args without mutating it', () => {
        const expr = new ArkStaticInvokeExpr(MethodSignature.DEFAULT, []);
        expect(expr.getArgs()).toBe(EMPTY_VALUES);

        const local = new Local('x');
        expr.setArgs([local]);
        expect(expr.getArgs()).toEqual([local]);
        expect(EMPTY_VALUES.length).toBe(0);

        expr.setArgs([]);
        expect(expr.getArgs()).toBe(EMPTY_VALUES);
    });

    it('ArkPhiExpr shares a frozen empty args array', () => {
        const phiA = new ArkPhiExpr();
        const phiB = new ArkPhiExpr();
        expect(phiA.getArgs()).toBe(phiB.getArgs());
        expect(Object.isFrozen(phiA.getArgs())).toBe(true);
        expect(() => phiA.getArgs().push(new Local('x'))).toThrow(TypeError);

        const local = new Local('x');
        phiA.setArgs([local]);
        expect(phiA.getArgs()).toEqual([local]);

        phiA.setArgs([]);
        expect(phiA.getArgs()).toBe(phiB.getArgs());
    });

    it('BasicBlock edge lists share a frozen empty until an edge is added', () => {
        const blockA = new BasicBlock();
        const blockB = new BasicBlock();

        expect(blockA.getPredecessors()).toBe(blockB.getPredecessors());
        expect(blockA.getSuccessors()).toBe(blockB.getSuccessors());
        expect(Object.isFrozen(blockA.getPredecessors())).toBe(true);
        expect(Object.isFrozen(blockA.getSuccessors())).toBe(true);
        expect(() => blockA.getPredecessors().push(blockB)).toThrow(TypeError);
        expect(() => blockA.getSuccessors().push(blockB)).toThrow(TypeError);

        blockA.addPredecessorBlock(blockB);
        blockA.addSuccessorBlock(blockB);
        expect(blockA.getPredecessors()).toEqual([blockB]);
        expect(blockA.getSuccessors()).toEqual([blockB]);

        blockA.removePredecessorBlock(blockB);
        blockA.removeSuccessorBlock(blockB);
        expect(blockA.getPredecessors()).toBe(blockB.getPredecessors());
        expect(blockA.getSuccessors()).toBe(blockB.getSuccessors());
    });
});
