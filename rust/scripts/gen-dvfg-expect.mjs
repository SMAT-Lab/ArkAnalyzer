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

// Records the mainline DVFG and reaching-definition tables for the
// tests/resources/reachingDef fixture (tests/samples/DVFGTest.ts) so the Rust
// port can be compared with the TypeScript oracle instead of hand-written
// expectations.
//
// Usage (from the repository root):
//   ARKANALYZER_ORACLE=<oracle-root> node rust/scripts/gen-dvfg-expect.mjs
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const outPath = path.join(repoRoot, 'rust/crates/arkanalyzer-tests/tests/dvfg_expect/reaching_def.json');

function resolveOracleRoot() {
    if (process.env.ARKANALYZER_ORACLE) {
        return process.env.ARKANALYZER_ORACLE;
    }
    return execFileSync(path.join(repoRoot, 'rust/scripts/build-oracle.sh'), ['--print-root', '--quiet'], { encoding: 'utf8' }).trim();
}

const oracleRoot = resolveOracleRoot();
const oracle = require(path.join(oracleRoot, 'lib/index.js'));
const oracleMeta = JSON.parse(readFileSync(path.join(oracleRoot, 'oracle.json'), 'utf8'));
const { CallGraph, DVFG, DVFGBuilder, MFPDataFlowSolver, ReachingDefProblem, Scene, SceneConfig } = oracle;

function buildScene() {
    const config = new SceneConfig();
    config.buildFromProjectDir(path.join(oracleRoot, 'tests/resources/reachingDef'));
    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    scene.inferTypes();
    return scene;
}

function collectInAndOut(method) {
    const cfgStmts = method.getCfg().getStmts();
    const problem = new ReachingDefProblem(method);
    const solution = new MFPDataFlowSolver().calculateMopSolutionForwards(problem);
    const seen = new Set();
    return cfgStmts.map((stmt, index) => {
        const text = stmt.toString();
        if (seen.has(text)) {
            throw new Error(`duplicate statement text in reaching-definition table: ${text}`);
        }
        seen.add(text);
        const names = defs => [...defs].sort((a, b) => a - b).map(id => cfgStmts[id].toString());
        return {
            stmt: text,
            in: names(solution.in.get(index)),
            out: names(solution.out.get(index)),
        };
    });
}

function main() {
    const scene = buildScene();
    const methods = ['test1', 'test2'].map(name => {
        const method = scene.getMethods().find(candidate => candidate.getName() === name);
        if (!method) {
            throw new Error(`fixture method ${name} not found`);
        }
        return method;
    });
    const methodOfStmt = new Map();
    for (const method of methods) {
        for (const stmt of method.getCfg().getStmts()) {
            methodOfStmt.set(stmt, method.getName());
        }
    }

    const callGraph = new CallGraph(scene);
    const dvfg = new DVFG(callGraph);
    const builder = new DVFGBuilder(dvfg, scene);
    for (const method of methods) {
        builder.buildForSingleMethod(method);
    }

    const nodesByMethod = new Map(methods.map(method => [method.getName(), []]));
    const nodesText = new Map();
    for (const node of dvfg.getNodesIter()) {
        const stmt = node.getStmt();
        const method = methodOfStmt.get(stmt);
        if (method === undefined) {
            throw new Error(`DVFG node does not belong to a fixture method: ${stmt.toString()}`);
        }
        const text = stmt.toString();
        nodesText.set(node.getID(), text);
        nodesByMethod.get(method).push(text);
    }

    const edgesByMethod = new Map(methods.map(method => [method.getName(), []]));
    for (const node of dvfg.getNodesIter()) {
        const outgoing = node.getOutgoingEdges();
        if (!outgoing) {
            continue;
        }
        for (const edge of outgoing) {
            const src = nodesText.get(edge.getSrcID());
            const dst = nodesText.get(edge.getDstID());
            const method = methodOfStmt.get(node.getStmt());
            if (src === undefined || dst === undefined || method === undefined) {
                throw new Error('DVFG edge references a statement outside the fixture methods');
            }
            if (edge.getKind() !== 0) {
                throw new Error(`unexpected DVFG edge kind ${edge.getKind()}`);
            }
            edgesByMethod.get(method).push([src, dst]);
        }
    }

    const report = {
        oracle: {
            commit: oracleMeta.commit,
            sample: 'tests/samples/DVFGTest.ts',
            fixture: 'tests/resources/reachingDef',
        },
        methods: methods.map(method => {
            const name = method.getName();
            const reachingDefinitions = collectInAndOut(method);
            const nodes = nodesByMethod.get(name);
            const edges = edgesByMethod.get(name).sort((a, b) => a[0].localeCompare(b[0]) || a[1].localeCompare(b[1]));
            return {
                name,
                nodeCount: nodes.length,
                edgeCount: edges.length,
                nodes,
                edges,
                reachingDefinitions,
            };
        }),
    };
    mkdirSync(path.dirname(outPath), { recursive: true });
    writeFileSync(outPath, `${JSON.stringify(report, null, 2)}\n`);
    const totalNodes = report.methods.reduce((sum, method) => sum + method.nodeCount, 0);
    const totalEdges = report.methods.reduce((sum, method) => sum + method.edgeCount, 0);
    console.log(`wrote ${path.relative(repoRoot, outPath)}: ${report.methods.length} methods, ${totalNodes} nodes, ${totalEdges} edges`);
}

main();
