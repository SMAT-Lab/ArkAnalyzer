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

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const expectRoot = path.join(root, 'tests/resources/cfg');

const modules = {
    conditionalOperator: 'conditionalOperator/ConditionalOperatorExpect.ts',
    switch: 'switch/SwitchExpect.ts',
    loop: 'loop/LoopExpect.ts',
    loopReturn: 'loop/LoopReturnExpect.ts',
    mixOfStatements: 'mixOfStatements/MixOfStatementsExpect.ts',
    tryCatch: 'tryCatchFinally/TryCatchExpect.ts',
    closure: 'closure/ClosureExpect.ts',
    increment: 'increment/IncrementExpect.ts',
    logicalExpr: 'LogicalExpr/LogicalExprExpect.ts',
    ifBuilder: 'ifBuilder/IfBuilderExpect.ts',
    tryFinally: 'tryCatchFinally/TryFinallyExpect.ts',
    labeledStatement: 'labeledStatement/LabeledStatementExpect.ts',
};

function numbered(prefix, count) {
    const cases = [];
    for (let i = 1; i <= count; i++) {
        cases.push({ method: `case${i}`, exportName: `${prefix}${i}` });
    }
    return cases;
}

const groups = [
    { project: 'conditionalOperator', file: 'ConditionalOperatorSample.ts', module: 'conditionalOperator', cases: numbered('CONDITIONAL_OPERATOR_EXPECT_CASE', 8) },
    { project: 'switch', file: 'SwitchSample.ts', module: 'switch', cases: numbered('SWITCH_EXPECT_CASE', 19) },
    { project: 'loop', file: 'LoopSample.ts', module: 'loop', cases: numbered('LOOP_EXPECT_CASE', 3) },
    { project: 'loop', file: 'LoopReturnSample.ts', module: 'loopReturn', cases: [{ method: 'forLoopWithReturn', exportName: 'LOOP_RETURN_EXPECT_CASE1' }] },
    { project: 'mixOfStatements', file: 'MixOfStatementsSample.ts', module: 'mixOfStatements', cases: numbered('MIX_OF_STATEMENTS_EXPECT_CASE', 4) },
    { project: 'tryCatchFinally', file: 'TryCatchSample.ts', module: 'tryCatch', cases: numbered('TRY_CATCH_EXPECT_CASE', 2) },
    {
        project: 'closure',
        file: 'ClosureSample.ts',
        module: 'closure',
        cases: [
            { method: 'case1', exportName: 'CLOSURE_EXPECT_CASE3' },
            { method: 'callClosure', exportName: 'CLOSURE_EXPECT_CASE1' },
            { method: '%AM1$case1', exportName: 'CLOSURE_EXPECT_CASE2' },
        ],
    },
    { project: 'increment', file: 'IncrementSample.ts', module: 'increment', cases: numbered('INCREMENT_EXPECT_CASE', 11) },
    { project: 'LogicalExpr', file: 'LogicalExprSample.ts', module: 'logicalExpr', cases: numbered('LOGICAL_EXPR_EXPECT_CASE', 5) },
    { project: 'ifBuilder', file: 'IfBuilderSample.ts', module: 'ifBuilder', cases: numbered('IF_BUILDER_EXPECT_CASE', 5) },
    { project: 'tryCatchFinally', file: 'TryFinallySample.ts', module: 'tryFinally', cases: numbered('TRY_FINALLY_EXPECT_CASE', 62) },
    {
        project: 'labeledStatement',
        file: 'LabeledStatementSample.ts',
        module: 'labeledStatement',
        cases: [
            { method: 'labelFor', exportName: 'LABEL_FOR_EXPECT' },
            { method: 'labelSwitch', exportName: 'LABEL_SWITCH_EXPECT' },
            { method: 'labelWhile', exportName: 'LABEL_WHILE_EXPECT' },
            { method: 'labelDoWhile', exportName: 'LABEL_DO_WHILE_EXPECT' },
            { method: 'labelForOf', exportName: 'LABEL_FOR_OF_EXPECT' },
        ],
    },
];

const loaded = new Map();
for (const [name, relative] of Object.entries(modules)) {
    const url = new URL(`file://${path.join(expectRoot, relative)}`);
    loaded.set(name, await import(url.href));
}

function normalizeBlocks(blocks) {
    return blocks.map(block => ({
        id: block.id,
        stmts: block.stmts,
        preds: block.preds,
        succes: block.succes,
        exceptionalPreds: block.exceptionalPreds ?? [],
        exceptionalSucces: block.exceptionalSucces ?? [],
    }));
}

const output = groups.map(group => {
    const mod = loaded.get(group.module);
    return {
        project: group.project,
        file: group.file,
        cases: group.cases.map(({ method, exportName }) => {
            const value = mod[exportName];
            if (!value || !Array.isArray(value.blocks)) {
                throw new Error(`missing export ${exportName} in ${group.module}`);
            }
            return { method, blocks: normalizeBlocks(value.blocks) };
        }),
    };
});

const outPath = path.join(root, 'rust/crates/arkanalyzer-tests/tests/cfg_expect/blocks.json');
fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, `${JSON.stringify(output, null, 2)}\n`);
const caseCount = output.reduce((sum, group) => sum + group.cases.length, 0);
console.log(`wrote ${caseCount} cases to ${path.relative(root, outPath)}`);
