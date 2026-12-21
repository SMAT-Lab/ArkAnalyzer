#!/usr/bin/env node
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

// Records the mainline reaching-definition in/out tables for the fixtures covered by
// tests/unit/core/dataflow/ReachingDefiniton.test.ts (conditionalOperator, loop,
// switch, tryCatch).  Each table is produced by the pinned TypeScript oracle's
// ReachingDefProblem + MFPDataFlowSolver, and checked against the checked-in
// Expect tables before being written out.
//
// The same methods' DVFG nodes and edges are recorded using the same statement
// indices. The oracle reproduces mainline's `getOrNewDVFGNode` quirk: node id 0
// is falsy, so the first node of a method is duplicated when it is requested
// again. The golden keeps the oracle output verbatim and the Rust test pins the
// four affected methods as known gaps.
//
// Statement texts are recorded (not only statement indices) so the Rust port can
// be compared with the oracle without depending on statement numbering.  Some
// fixtures contain several statements with the same text (for example repeated
// `flag = false` assignments, and the duplicated finally-region statements of
// tryCatch case2); those rows are disambiguated with `occurrence` and the in/out
// lists keep one entry per definition, so they are multisets of statement texts.
//
// The mainline unit test builds its scenes without inferTypes().  The recorded
// text sets are produced after scene.inferTypes() so they match the Rust scene
// setup used by the other oracle goldens; the index-based in/out tables are
// identical in both setups and are asserted against the Expect modules either
// way.
//
// Usage (from the repository root):
//   ARKANALYZER_ORACLE=<oracle-root> node rust/scripts/gen-reaching-def-expect.mjs
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const outPath = path.join(repoRoot, 'rust/crates/arkanalyzer-tests/tests/reaching_def_expect/reaching_definitions.json');
const ts = require('typescript');

function resolveOracleRoot() {
    if (process.env.ARKANALYZER_ORACLE) {
        return process.env.ARKANALYZER_ORACLE;
    }
    return execFileSync(path.join(repoRoot, 'rust/scripts/build-oracle.sh'), ['--print-root', '--quiet'], { encoding: 'utf8' }).trim();
}

const oracleRoot = resolveOracleRoot();
const oracle = require(path.join(oracleRoot, 'lib/index.js'));
const { CallGraph, DVFG, DVFGBuilder, MFPDataFlowSolver, ReachingDefProblem, Scene, SceneConfig, SignatureCanonicalizerRegistry } = oracle;

// Mirrors the cases wired up in tests/unit/core/dataflow/ReachingDefiniton.test.ts.
const GROUPS = [
    {
        fixture: 'conditionalOperator',
        file: 'ConditionalOperatorSample.ts',
        expectFile: 'ConditionalOperatorExpect.ts',
        methods: [
            { name: 'case1', expect: 'CONDITIONAL_OPERATOR_EXPECT_CASE1' },
            { name: 'case2', expect: 'CONDITIONAL_OPERATOR_EXPECT_CASE2' },
        ],
    },
    {
        fixture: 'loop',
        file: 'LoopSample.ts',
        expectFile: 'LoopExpect.ts',
        methods: [
            { name: 'forLoopCase', expect: 'FOR_LOOP_EXPECT_CASE' },
            { name: 'whileLoopCase', expect: 'WHILE_LOOP_EXPECT_CASE' },
            { name: 'doWhileLoopCase', expect: 'DO_WHILE_LOOP_EXPECT_CASE' },
            { name: 'forInLoopCase', expect: 'FOR_IN_LOOP_EXPECT_CASE' },
            { name: 'forOfLoopCase', expect: 'FOR_OF_LOOP_EXPECT_CASE' },
        ],
    },
    {
        fixture: 'switch',
        file: 'SwitchSample.ts',
        expectFile: 'SwitchExpect.ts',
        methods: [
            { name: 'case1', expect: 'SWITCH_EXPECT_CASE1' },
            { name: 'case2', expect: 'SWITCH_EXPECT_CASE2' },
            { name: 'case3', expect: 'SWITCH_EXPECT_CASE3' },
        ],
    },
    {
        fixture: 'tryCatch',
        file: 'TryCatchSample.ts',
        expectFile: 'TryCatchExpect.ts',
        methods: [
            { name: 'case1', expect: 'TRY_CATCH_EXPECT_CASE1' },
            { name: 'case2', expect: 'TRY_CATCH_EXPECT_CASE2' },
            { name: 'case3', expect: 'TRY_CATCH_EXPECT_CASE3' },
        ],
    },
];

function loadExpectModule(file) {
    const source = readFileSync(file, 'utf8');
    const compiled = ts.transpileModule(source, {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
    }).outputText;
    const module = { exports: {} };
    new Function('exports', 'module', compiled)(module.exports, module);
    return module.exports;
}

function buildScene(fixture) {
    if (SignatureCanonicalizerRegistry.dispose) {
        SignatureCanonicalizerRegistry.dispose();
    }
    const config = new SceneConfig();
    config.buildFromProjectDir(path.join(oracleRoot, 'tests/resources/reachingDef', fixture));
    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    scene.inferTypes();
    return scene;
}

// The mainline helper compares the index strings `Array.from(defs).join(', ')` against
// the Expect tables; replay that check so a generator run fails loudly if the oracle
// no longer reproduces the committed expectations.
function assertExpectations(fixture, methodName, expectTable, solution) {
    if (solution.in.size !== Object.keys(expectTable.in).length || solution.out.size !== Object.keys(expectTable.out).length) {
        throw new Error(`${fixture}.${methodName}: solution size does not match Expect table`);
    }
    for (const kind of ['in', 'out']) {
        for (const [nodeId, defs] of solution[kind]) {
            const actual = defs ? Array.from(defs).join(', ') : '';
            const expected = expectTable[kind][nodeId];
            if (actual !== expected) {
                throw new Error(`${fixture}.${methodName}: ${kind}[${nodeId}] actual ${JSON.stringify(actual)} != expected ${JSON.stringify(expected)}`);
            }
        }
    }
}

function collectMethod(method) {
    const stmts = method.getCfg().getStmts();
    const solution = new MFPDataFlowSolver().calculateMopSolutionForwards(new ReachingDefProblem(method));
    const texts = stmts.map(stmt => stmt.toString());
    const occurrences = new Map();
    const rows = stmts.map((_, index) => {
        const text = texts[index];
        const occurrence = occurrences.get(text) ?? 0;
        occurrences.set(text, occurrence + 1);
        const names = defs => [...defs].sort((a, b) => a - b).map(id => texts[id]).sort();
        return {
            index,
            stmt: text,
            occurrence,
            in: names(solution.in.get(index)),
            out: names(solution.out.get(index)),
        };
    });
    return { rows, solution };
}

// DVFG node and edge endpoints are recorded as indices into the same statement
// sequence as the reaching-definition table (index -> statement text is in the
// rows above), which keeps the golden compact and unambiguous even when several
// statements share the same text.
function collectDvfg(scene, records) {
    const indexByStmt = new Map();
    const methodByStmt = new Map();
    const perMethod = new Map(records.map(record => [record.entry.name, { nodes: [], edges: [] }]));
    for (const record of records) {
        record.method.getCfg().getStmts().forEach((stmt, index) => {
            indexByStmt.set(stmt, index);
            methodByStmt.set(stmt, record.entry.name);
        });
    }
    const callGraph = new CallGraph(scene);
    const dvfg = new DVFG(callGraph);
    const builder = new DVFGBuilder(dvfg, scene);
    for (const record of records) {
        builder.buildForSingleMethod(record.method);
    }
    const stmtById = new Map();
    for (const node of dvfg.getNodesIter()) {
        stmtById.set(node.getID(), node.getStmt());
    }
    for (const node of dvfg.getNodesIter()) {
        const stmt = node.getStmt();
        const methodName = methodByStmt.get(stmt);
        if (methodName === undefined) {
            throw new Error(`DVFG node does not belong to a fixture method: ${stmt.toString()}`);
        }
        const record = perMethod.get(methodName);
        record.nodes.push(indexByStmt.get(stmt));
        const outgoing = node.getOutgoingEdges();
        if (!outgoing) {
            continue;
        }
        for (const edge of outgoing) {
            const dstStmt = stmtById.get(edge.getDstID());
            const dstMethod = dstStmt === undefined ? undefined : methodByStmt.get(dstStmt);
            if (dstMethod !== methodName) {
                throw new Error(`DVFG edge crosses fixture methods in ${methodName}: ${stmt.toString()}`);
            }
            record.edges.push([indexByStmt.get(stmt), indexByStmt.get(dstStmt)]);
        }
    }
    for (const record of perMethod.values()) {
        record.nodes.sort((a, b) => a - b);
        record.edges.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    }
    return perMethod;
}

function main() {
    const oracleMarker = JSON.parse(readFileSync(path.join(oracleRoot, 'oracle.json'), 'utf8'));
    const report = {
        oracle: {
            commit: oracleMarker.commit,
            sample: 'tests/unit/core/dataflow/ReachingDefiniton.test.ts',
            fixture: 'tests/resources/reachingDef',
            inferTypes: true,
        },
        groups: [],
    };
    let methodCount = 0;
    let rowCount = 0;
    let duplicateRows = 0;
    let dvfgNodeCount = 0;
    let dvfgEdgeCount = 0;
    for (const group of GROUPS) {
        const scene = buildScene(group.fixture);
        const file = scene.getFiles().find(candidate => candidate.getName().endsWith(group.file));
        if (!file) {
            throw new Error(`fixture file ${group.file} not found in ${group.fixture}`);
        }
        const defaultClass = file.getDefaultClass();
        const expectModule = loadExpectModule(path.join(oracleRoot, 'tests/resources/reachingDef', group.fixture, group.expectFile));
        const records = [];
        for (const entry of group.methods) {
            const method = defaultClass.getMethods().find(candidate => candidate.getName() === entry.name);
            if (!method) {
                throw new Error(`fixture method ${group.fixture}.${entry.name} not found`);
            }
            const expectTable = expectModule[entry.expect];
            if (!expectTable) {
                throw new Error(`expect export ${entry.expect} not found in ${group.expectFile}`);
            }
            const { rows, solution } = collectMethod(method);
            assertExpectations(group.fixture, entry.name, expectTable, solution);
            const duplicates = rows.length - new Set(rows.map(row => row.stmt)).size;
            duplicateRows += duplicates;
            rowCount += rows.length;
            records.push({ entry, method, rows, duplicates });
            methodCount += 1;
        }
        const dvfgByMethod = collectDvfg(scene, records);
        const methods = [];
        for (const { entry, rows, duplicates } of records) {
            const dvfg = dvfgByMethod.get(entry.name);
            dvfgNodeCount += dvfg.nodes.length;
            dvfgEdgeCount += dvfg.edges.length;
            methods.push({
                name: entry.name,
                expect: entry.expect,
                statementCount: rows.length,
                duplicateStatementCount: duplicates,
                reachingDefinitions: rows,
                dvfg: {
                    nodeCount: dvfg.nodes.length,
                    edgeCount: dvfg.edges.length,
                    nodes: dvfg.nodes,
                    edges: dvfg.edges,
                },
            });
        }
        report.groups.push({ fixture: group.fixture, file: group.file, methods });
    }
    mkdirSync(path.dirname(outPath), { recursive: true });
    writeFileSync(outPath, `${JSON.stringify(report, null, 2)}\n`);
    console.log(
        `wrote ${path.relative(repoRoot, outPath)}: ${report.groups.length} fixtures, ${methodCount} methods, ${rowCount} statements, ${duplicateRows} duplicate-text rows, ${dvfgNodeCount} DVFG nodes, ${dvfgEdgeCount} DVFG edges`,
    );
}

main();
