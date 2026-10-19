/*
 * Copyright (c) 2024-2026 Huawei Device Co., Ltd.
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

import { ArkErrorCode } from '../../../../src/core/common/ArkError';
import {
    ArkConditionExpr,
    ArkIfStmt,
    ArkReturnVoidStmt,
    BasicBlock,
    Cfg,
    Local,
    RelationalBinaryOperator,
    Scene,
    SceneConfig,
    Stmt,
    ValueUtil,
} from '../../../../src/index';
import { assert, describe, expect, it } from 'vitest';
import path from 'path';
import {
    CONDITIONAL_OPERATOR_EXPECT_CASE1,
    CONDITIONAL_OPERATOR_EXPECT_CASE2,
    CONDITIONAL_OPERATOR_EXPECT_CASE3,
    CONDITIONAL_OPERATOR_EXPECT_CASE4,
    CONDITIONAL_OPERATOR_EXPECT_CASE5,
    CONDITIONAL_OPERATOR_EXPECT_CASE6,
    CONDITIONAL_OPERATOR_EXPECT_CASE7,
    CONDITIONAL_OPERATOR_EXPECT_CASE8,
} from '../../../resources/cfg/conditionalOperator/ConditionalOperatorExpect';
import {
    SWITCH_EXPECT_CASE1,
    SWITCH_EXPECT_CASE10,
    SWITCH_EXPECT_CASE11,
    SWITCH_EXPECT_CASE12,
    SWITCH_EXPECT_CASE13,
    SWITCH_EXPECT_CASE14,
    SWITCH_EXPECT_CASE15,
    SWITCH_EXPECT_CASE16,
    SWITCH_EXPECT_CASE17,
    SWITCH_EXPECT_CASE18,
    SWITCH_EXPECT_CASE19,
    SWITCH_EXPECT_CASE2,
    SWITCH_EXPECT_CASE3,
    SWITCH_EXPECT_CASE4,
    SWITCH_EXPECT_CASE5,
    SWITCH_EXPECT_CASE6,
    SWITCH_EXPECT_CASE7,
    SWITCH_EXPECT_CASE8,
    SWITCH_EXPECT_CASE9,
} from '../../../resources/cfg/switch/SwitchExpect';
import { LOOP_EXPECT_CASE1, LOOP_EXPECT_CASE2, LOOP_EXPECT_CASE3 } from '../../../resources/cfg/loop/LoopExpect';
import { LOOP_RETURN_EXPECT_CASE1 } from '../../../resources/cfg/loop/LoopReturnExpect';
import {
    INCREMENT_EXPECT_CASE1,
    INCREMENT_EXPECT_CASE2,
    INCREMENT_EXPECT_CASE3,
    INCREMENT_EXPECT_CASE4,
    INCREMENT_EXPECT_CASE5,
    INCREMENT_EXPECT_CASE6,
    INCREMENT_EXPECT_CASE7,
    INCREMENT_EXPECT_CASE8,
    INCREMENT_EXPECT_CASE9,
    INCREMENT_EXPECT_CASE10,
    INCREMENT_EXPECT_CASE11,
} from '../../../resources/cfg/increment/IncrementExpect';
import { testBlocks } from '../../common';
import {
    MIX_OF_STATEMENTS_EXPECT_CASE1,
    MIX_OF_STATEMENTS_EXPECT_CASE2,
    MIX_OF_STATEMENTS_EXPECT_CASE3,
    MIX_OF_STATEMENTS_EXPECT_CASE4,
} from '../../../resources/cfg/mixOfStatements/MixOfStatementsExpect';
import { TRY_CATCH_EXPECT_CASE1, TRY_CATCH_EXPECT_CASE2 } from '../../../resources/cfg/tryCatchFinally/TryCatchExpect';
import {
    CLOSURE_EXPECT_CASE1,
    CLOSURE_EXPECT_CASE2,
    CLOSURE_EXPECT_CASE3,
} from '../../../resources/cfg/closure/ClosureExpect';

import {
    LOGICAL_EXPR_EXPECT_CASE1,
    LOGICAL_EXPR_EXPECT_CASE2,
    LOGICAL_EXPR_EXPECT_CASE3,
    LOGICAL_EXPR_EXPECT_CASE4,
    LOGICAL_EXPR_EXPECT_CASE5,
} from '../../../resources/cfg/LogicalExpr/LogicalExprExpect';
import {
    IF_BUILDER_EXPECT_CASE1,
    IF_BUILDER_EXPECT_CASE2,
    IF_BUILDER_EXPECT_CASE3,
    IF_BUILDER_EXPECT_CASE4,
    IF_BUILDER_EXPECT_CASE5,
} from '../../../resources/cfg/ifBuilder/IfBuilderExpect';

import {
    TRY_FINALLY_EXPECT_CASE1,
    TRY_FINALLY_EXPECT_CASE2,
    TRY_FINALLY_EXPECT_CASE3,
    TRY_FINALLY_EXPECT_CASE4,
    TRY_FINALLY_EXPECT_CASE5,
    TRY_FINALLY_EXPECT_CASE6,
    TRY_FINALLY_EXPECT_CASE7,
    TRY_FINALLY_EXPECT_CASE8,
    TRY_FINALLY_EXPECT_CASE9,
    TRY_FINALLY_EXPECT_CASE10,
    TRY_FINALLY_EXPECT_CASE11,
    TRY_FINALLY_EXPECT_CASE12,
    TRY_FINALLY_EXPECT_CASE13,
    TRY_FINALLY_EXPECT_CASE14,
    TRY_FINALLY_EXPECT_CASE15,
    TRY_FINALLY_EXPECT_CASE16,
    TRY_FINALLY_EXPECT_CASE17,
    TRY_FINALLY_EXPECT_CASE18,
    TRY_FINALLY_EXPECT_CASE19,
    TRY_FINALLY_EXPECT_CASE20,
    TRY_FINALLY_EXPECT_CASE21,
    TRY_FINALLY_EXPECT_CASE22,
    TRY_FINALLY_EXPECT_CASE23,
    TRY_FINALLY_EXPECT_CASE24,
    TRY_FINALLY_EXPECT_CASE25,
    TRY_FINALLY_EXPECT_CASE26,
    TRY_FINALLY_EXPECT_CASE27,
    TRY_FINALLY_EXPECT_CASE28,
    TRY_FINALLY_EXPECT_CASE29,
    TRY_FINALLY_EXPECT_CASE30,
    TRY_FINALLY_EXPECT_CASE31,
    TRY_FINALLY_EXPECT_CASE32,
    TRY_FINALLY_EXPECT_CASE33,
    TRY_FINALLY_EXPECT_CASE34,
    TRY_FINALLY_EXPECT_CASE35,
    TRY_FINALLY_EXPECT_CASE36,
    TRY_FINALLY_EXPECT_CASE37,
    TRY_FINALLY_EXPECT_CASE38,
    TRY_FINALLY_EXPECT_CASE39,
    TRY_FINALLY_EXPECT_CASE40,
    TRY_FINALLY_EXPECT_CASE41,
    TRY_FINALLY_EXPECT_CASE42,
    TRY_FINALLY_EXPECT_CASE43,
    TRY_FINALLY_EXPECT_CASE44,
    TRY_FINALLY_EXPECT_CASE45,
    TRY_FINALLY_EXPECT_CASE46,
    TRY_FINALLY_EXPECT_CASE47,
    TRY_FINALLY_EXPECT_CASE48,
    TRY_FINALLY_EXPECT_CASE49,
    TRY_FINALLY_EXPECT_CASE50,
    TRY_FINALLY_EXPECT_CASE51,
    TRY_FINALLY_EXPECT_CASE52,
    TRY_FINALLY_EXPECT_CASE53,
    TRY_FINALLY_EXPECT_CASE54,
    TRY_FINALLY_EXPECT_CASE55,
    TRY_FINALLY_EXPECT_CASE56,
    TRY_FINALLY_EXPECT_CASE57,
    TRY_FINALLY_EXPECT_CASE58,
    TRY_FINALLY_EXPECT_CASE59,
    TRY_FINALLY_EXPECT_CASE60,
    TRY_FINALLY_EXPECT_CASE61,
    TRY_FINALLY_EXPECT_CASE62,
} from '../../../resources/cfg/tryCatchFinally/TryFinallyExpect';
import {
    LABEL_FOR_EXPECT,
    LABEL_SWITCH_EXPECT,
    LABEL_WHILE_EXPECT,
    LABEL_DO_WHILE_EXPECT,
    LABEL_FOR_OF_EXPECT,
} from '../../../resources/cfg/labeledStatement/LabeledStatementExpect';
import { SignatureCanonicalizerRegistry } from '../../../../src/core/common/SignatureCanonicalizerRegistry';


describe('CfgTest', () => {
    it('case1: patching interface', () => {
        let cfg = new Cfg();
        let bb: BasicBlock = new BasicBlock();
        let startingStmt: Stmt = new ArkReturnVoidStmt();
        startingStmt.setCfg(cfg);
        bb.addStmtToFirst(startingStmt);
        cfg.setStartingStmt(startingStmt);

        cfg.addBlock(bb);
        let stmt0 = new ArkIfStmt(
            new ArkConditionExpr(new Local('%0'), ValueUtil.getOrCreateNumberConst(0),
                RelationalBinaryOperator.Equality),
        );
        let ans = cfg.insertAfter(stmt0, startingStmt);
        expect(ans).eq(1);

        let err0 = bb.validate();
        expect(err0.errCode).eq(ArkErrorCode.BB_MORE_THAN_ONE_BRANCH_RET_STMT);

        let stmt1 = new ArkIfStmt(
            new ArkConditionExpr(new Local('%1'), ValueUtil.getOrCreateNumberConst(1),
                RelationalBinaryOperator.Equality),
        );
        let stmt2 = new ArkIfStmt(
            new ArkConditionExpr(new Local('%2'), ValueUtil.getOrCreateNumberConst(2),
                RelationalBinaryOperator.Equality),
        );
        ans = cfg.insertAfter([stmt1, stmt2], startingStmt);
        expect(ans).eq(2);
        expect(
            cfg
                .getStmts()
                .map((stmt) => stmt.toString())
                .join('\n'),
        ).eq([startingStmt, stmt1, stmt2, stmt0].map((stmt) => stmt.toString()).join('\n'));

        let stmt3 = new ArkIfStmt(
            new ArkConditionExpr(new Local('%3'), ValueUtil.getOrCreateNumberConst(1),
                RelationalBinaryOperator.Equality),
        );
        let stmt4 = new ArkIfStmt(
            new ArkConditionExpr(new Local('%4'), ValueUtil.getOrCreateNumberConst(2),
                RelationalBinaryOperator.Equality),
        );

        ans = cfg.insertBefore([stmt3, stmt4], startingStmt);
        expect(ans).eq(2);
        expect(
            cfg
                .getStmts()
                .map((stmt) => stmt.toString())
                .join('\n'),
        ).eq([stmt3, stmt4, startingStmt, stmt1, stmt2, stmt0].map((stmt) => stmt.toString()).join('\n'));

        cfg.remove(stmt4);
        expect(
            cfg
                .getStmts()
                .map((stmt) => stmt.toString())
                .join('\n'),
        ).eq([stmt3, startingStmt, stmt1, stmt2, stmt0].map((stmt) => stmt.toString()).join('\n'));

        ans = cfg.insertAfter(stmt3, stmt4);
        expect(ans).eq(0);

        let err = cfg.validate();
        expect(err.errCode).eq(ArkErrorCode.OK);
    });

    it('case2: conditional operator', () => {
        const scene = buildScene('conditionalOperator');
        const fileName = 'ConditionalOperatorSample.ts';
        testBlocks(scene, fileName, 'case1', CONDITIONAL_OPERATOR_EXPECT_CASE1.blocks);
        testBlocks(scene, fileName, 'case2', CONDITIONAL_OPERATOR_EXPECT_CASE2.blocks);
        testBlocks(scene, fileName, 'case3', CONDITIONAL_OPERATOR_EXPECT_CASE3.blocks);
        testBlocks(scene, fileName, 'case4', CONDITIONAL_OPERATOR_EXPECT_CASE4.blocks);
        testBlocks(scene, fileName, 'case5', CONDITIONAL_OPERATOR_EXPECT_CASE5.blocks);
        testBlocks(scene, fileName, 'case6', CONDITIONAL_OPERATOR_EXPECT_CASE6.blocks);
        testBlocks(scene, fileName, 'case7', CONDITIONAL_OPERATOR_EXPECT_CASE7.blocks);
        testBlocks(scene, fileName, 'case8', CONDITIONAL_OPERATOR_EXPECT_CASE8.blocks);

        const arkFile = scene.getFiles().find((file) => file.getName().endsWith(fileName));
        const stmts = arkFile?.getDefaultClass().getMethodWithName('case1')?.getCfg()?.getStmts();
        assert.isDefined(stmts);
        assert.isAtLeast(stmts!.length, 6);
        assert.equal(stmts![3].getOperandOriginalPosition(0)?.getLastCol(), 10);
        assert.equal(stmts![5].getOperandOriginalPosition(0)?.getLastCol(), 10);
    });

    it('case3: switch statement', () => {
        const scene = buildScene('switch');
        testBlocks(scene, 'SwitchSample.ts', 'case1', SWITCH_EXPECT_CASE1.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case2', SWITCH_EXPECT_CASE2.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case3', SWITCH_EXPECT_CASE3.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case4', SWITCH_EXPECT_CASE4.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case5', SWITCH_EXPECT_CASE5.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case6', SWITCH_EXPECT_CASE6.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case7', SWITCH_EXPECT_CASE7.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case8', SWITCH_EXPECT_CASE8.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case9', SWITCH_EXPECT_CASE9.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case10', SWITCH_EXPECT_CASE10.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case11', SWITCH_EXPECT_CASE11.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case12', SWITCH_EXPECT_CASE12.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case13', SWITCH_EXPECT_CASE13.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case14', SWITCH_EXPECT_CASE14.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case15', SWITCH_EXPECT_CASE15.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case16', SWITCH_EXPECT_CASE16.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case17', SWITCH_EXPECT_CASE17.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case18', SWITCH_EXPECT_CASE18.blocks);
        testBlocks(scene, 'SwitchSample.ts', 'case19', SWITCH_EXPECT_CASE19.blocks);
    });

    it('case4: loop statement', () => {
        const scene = buildScene('loop');
        testBlocks(scene, 'LoopSample.ts', 'case1', LOOP_EXPECT_CASE1.blocks);
        testBlocks(scene, 'LoopSample.ts', 'case2', LOOP_EXPECT_CASE2.blocks);
        testBlocks(scene, 'LoopSample.ts', 'case3', LOOP_EXPECT_CASE3.blocks);
    },
    );

    it('case4.1: for-loop with return in body (no re-entry block)', () => {
        const scene = buildScene('loop');
        testBlocks(scene, 'LoopReturnSample.ts', 'forLoopWithReturn', LOOP_RETURN_EXPECT_CASE1.blocks);
    });

    it('case5: mix of statements', () => {
        const scene = buildScene('mixOfStatements');
        testBlocks(scene, 'MixOfStatementsSample.ts', 'case1', MIX_OF_STATEMENTS_EXPECT_CASE1.blocks);
        testBlocks(scene, 'MixOfStatementsSample.ts', 'case2', MIX_OF_STATEMENTS_EXPECT_CASE2.blocks);
        testBlocks(scene, 'MixOfStatementsSample.ts', 'case3', MIX_OF_STATEMENTS_EXPECT_CASE3.blocks);
        testBlocks(scene, 'MixOfStatementsSample.ts', 'case4', MIX_OF_STATEMENTS_EXPECT_CASE4.blocks);
    });

    it('case6: try catch statement', () => {
        const scene = buildScene('tryCatchFinally');
        testBlocks(scene, 'TryCatchSample.ts', 'case1', TRY_CATCH_EXPECT_CASE1.blocks);
        testBlocks(scene, 'TryCatchSample.ts', 'case2', TRY_CATCH_EXPECT_CASE2.blocks);
    });

    it('case7: closure statement', () => {
        const scene = buildScene('closure');
        testBlocks(scene, 'ClosureSample.ts', 'case1', CLOSURE_EXPECT_CASE3.blocks);
        testBlocks(scene, 'ClosureSample.ts', 'callClosure', CLOSURE_EXPECT_CASE1.blocks);
        testBlocks(scene, 'ClosureSample.ts', '%AM1$case1', CLOSURE_EXPECT_CASE2.blocks);
    });

    it('case8: increment statement', () => {
        const scene = buildScene('increment');
        testBlocks(scene, 'IncrementSample.ts', 'case1', INCREMENT_EXPECT_CASE1.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case2', INCREMENT_EXPECT_CASE2.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case3', INCREMENT_EXPECT_CASE3.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case4', INCREMENT_EXPECT_CASE4.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case5', INCREMENT_EXPECT_CASE5.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case6', INCREMENT_EXPECT_CASE6.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case7', INCREMENT_EXPECT_CASE7.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case8', INCREMENT_EXPECT_CASE8.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case9', INCREMENT_EXPECT_CASE9.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case10', INCREMENT_EXPECT_CASE10.blocks);
        testBlocks(scene, 'IncrementSample.ts', 'case11', INCREMENT_EXPECT_CASE11.blocks);
    });

    it('case9: logical expression', () => {
        const scene = buildScene('LogicalExpr');
        testBlocks(scene, 'LogicalExprSample.ts', 'case1', LOGICAL_EXPR_EXPECT_CASE1.blocks);
        testBlocks(scene, 'LogicalExprSample.ts', 'case2', LOGICAL_EXPR_EXPECT_CASE2.blocks);
        testBlocks(scene, 'LogicalExprSample.ts', 'case3', LOGICAL_EXPR_EXPECT_CASE3.blocks);
        testBlocks(scene, 'LogicalExprSample.ts', 'case4', LOGICAL_EXPR_EXPECT_CASE4.blocks);
        testBlocks(scene, 'LogicalExprSample.ts', 'case5', LOGICAL_EXPR_EXPECT_CASE5.blocks);
    });

    it('case10: if with empty body and complex boolean condition', () => {
        const scene = buildScene('ifBuilder');
        testBlocks(scene, 'IfBuilderSample.ts', 'case1', IF_BUILDER_EXPECT_CASE1.blocks);
        testBlocks(scene, 'IfBuilderSample.ts', 'case2', IF_BUILDER_EXPECT_CASE2.blocks);
        testBlocks(scene, 'IfBuilderSample.ts', 'case3', IF_BUILDER_EXPECT_CASE3.blocks);
        testBlocks(scene, 'IfBuilderSample.ts', 'case4', IF_BUILDER_EXPECT_CASE4.blocks);
        testBlocks(scene, 'IfBuilderSample.ts', 'case5', IF_BUILDER_EXPECT_CASE5.blocks);
    });


    it('case11: try/finally — exception path finally body retains source line numbers', () => {
        const scene = buildScene('tryCatchFinally');
        testBlocks(scene, 'TryFinallySample.ts', 'case1', TRY_FINALLY_EXPECT_CASE1.blocks);
        const arkFile = scene.getFiles().find(f => f.getName().endsWith('TryFinallySample.ts'));
        const stmts = arkFile?.getDefaultClass().getMethodWithName('case1')?.getCfg()?.getStmts();
        assert.isDefined(stmts);
        const finallyStmts = stmts!.filter(s => s.toString() === 'r = 2');
        assert.isAtLeast(finallyStmts.length, 2);
        finallyStmts.forEach(s => assert.equal(s.getOriginFullPosition()?.getFirstLine(), 21));
        testBlocks(scene, 'TryFinallySample.ts', 'case2', TRY_FINALLY_EXPECT_CASE2.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case3', TRY_FINALLY_EXPECT_CASE3.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case4', TRY_FINALLY_EXPECT_CASE4.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case5', TRY_FINALLY_EXPECT_CASE5.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case6', TRY_FINALLY_EXPECT_CASE6.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case7', TRY_FINALLY_EXPECT_CASE7.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case8', TRY_FINALLY_EXPECT_CASE8.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case9', TRY_FINALLY_EXPECT_CASE9.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case10', TRY_FINALLY_EXPECT_CASE10.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case11', TRY_FINALLY_EXPECT_CASE11.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case12', TRY_FINALLY_EXPECT_CASE12.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case13', TRY_FINALLY_EXPECT_CASE13.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case14', TRY_FINALLY_EXPECT_CASE14.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case15', TRY_FINALLY_EXPECT_CASE15.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case16', TRY_FINALLY_EXPECT_CASE16.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case17', TRY_FINALLY_EXPECT_CASE17.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case18', TRY_FINALLY_EXPECT_CASE18.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case19', TRY_FINALLY_EXPECT_CASE19.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case20', TRY_FINALLY_EXPECT_CASE20.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case21', TRY_FINALLY_EXPECT_CASE21.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case22', TRY_FINALLY_EXPECT_CASE22.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case23', TRY_FINALLY_EXPECT_CASE23.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case24', TRY_FINALLY_EXPECT_CASE24.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case25', TRY_FINALLY_EXPECT_CASE25.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case26', TRY_FINALLY_EXPECT_CASE26.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case27', TRY_FINALLY_EXPECT_CASE27.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case28', TRY_FINALLY_EXPECT_CASE28.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case29', TRY_FINALLY_EXPECT_CASE29.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case30', TRY_FINALLY_EXPECT_CASE30.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case31', TRY_FINALLY_EXPECT_CASE31.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case32', TRY_FINALLY_EXPECT_CASE32.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case33', TRY_FINALLY_EXPECT_CASE33.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case34', TRY_FINALLY_EXPECT_CASE34.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case35', TRY_FINALLY_EXPECT_CASE35.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case36', TRY_FINALLY_EXPECT_CASE36.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case37', TRY_FINALLY_EXPECT_CASE37.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case38', TRY_FINALLY_EXPECT_CASE38.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case39', TRY_FINALLY_EXPECT_CASE39.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case40', TRY_FINALLY_EXPECT_CASE40.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case41', TRY_FINALLY_EXPECT_CASE41.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case42', TRY_FINALLY_EXPECT_CASE42.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case43', TRY_FINALLY_EXPECT_CASE43.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case44', TRY_FINALLY_EXPECT_CASE44.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case45', TRY_FINALLY_EXPECT_CASE45.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case46', TRY_FINALLY_EXPECT_CASE46.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case47', TRY_FINALLY_EXPECT_CASE47.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case48', TRY_FINALLY_EXPECT_CASE48.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case49', TRY_FINALLY_EXPECT_CASE49.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case50', TRY_FINALLY_EXPECT_CASE50.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case51', TRY_FINALLY_EXPECT_CASE51.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case52', TRY_FINALLY_EXPECT_CASE52.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case53', TRY_FINALLY_EXPECT_CASE53.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case54', TRY_FINALLY_EXPECT_CASE54.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case55', TRY_FINALLY_EXPECT_CASE55.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case56', TRY_FINALLY_EXPECT_CASE56.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case57', TRY_FINALLY_EXPECT_CASE57.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case58', TRY_FINALLY_EXPECT_CASE58.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case59', TRY_FINALLY_EXPECT_CASE59.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case60', TRY_FINALLY_EXPECT_CASE60.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case61', TRY_FINALLY_EXPECT_CASE61.blocks);
        testBlocks(scene, 'TryFinallySample.ts', 'case62', TRY_FINALLY_EXPECT_CASE62.blocks);
    });

    it('case12: labeled statements (for, while, do-while, for-of, switch)', () => {
        const scene = buildScene('labeledStatement');
        const fileName = 'LabeledStatementSample.ts';
        testBlocks(scene, fileName, 'labelFor', LABEL_FOR_EXPECT.blocks);
        testBlocks(scene, fileName, 'labelSwitch', LABEL_SWITCH_EXPECT.blocks);
        testBlocks(scene, fileName, 'labelWhile', LABEL_WHILE_EXPECT.blocks);
        testBlocks(scene, fileName, 'labelDoWhile', LABEL_DO_WHILE_EXPECT.blocks);
        testBlocks(scene, fileName, 'labelForOf', LABEL_FOR_OF_EXPECT.blocks);

    });
});

const TS_CFG_ROOT = path.resolve(__dirname, '../../../resources/cfg');

function buildScene(folderName: string): Scene {
    SignatureCanonicalizerRegistry.dispose();
    let config: SceneConfig = new SceneConfig();
    config.buildFromProjectDir(path.join(TS_CFG_ROOT, folderName));
    let scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    return scene;
}
