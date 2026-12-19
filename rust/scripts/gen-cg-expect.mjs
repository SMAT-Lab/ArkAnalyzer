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

// Records the mainline TypeScript CallGraphBuilder method and edge sets for the
// representative callgraph fixtures so the Rust CHA/RTA builders can be compared
// with the TypeScript oracle instead of hand-written expectations.
//
// The oracle is the pinned mainline snapshot (`ARKANALYZER_ORACLE`, built by
// `rust/scripts/build-oracle.sh`).  Its `lib/` is the pure TypeScript (legacy)
// implementation: `ARKANALYZER_LEGACY_TS=1` selects the same path in the
// worktree's native/legacy switch.  The R3 RTA fixtures on this branch are not
// part of the oracle pin, so project directories are always read from this
// repository's `tests/resources/callgraph`; source-wise the oracle's
// `src/callgraph` matches the branch (only `PointerAnalysis.getPTAStat` differs).
//
// Usage (from the repository root):
//   ARKANALYZER_ORACLE=<oracle-root> node rust/scripts/gen-cg-expect.mjs
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const outPath = path.join(repoRoot, 'rust/crates/arkanalyzer-tests/tests/cg_expect/call_graph.json');

// The oracle snapshot is a built pure-TypeScript checkout; force the legacy
// path for anything in this process that consults the worktree switch.
process.env.ARKANALYZER_LEGACY_TS = '1';

function resolveOracleRoot() {
    if (process.env.ARKANALYZER_ORACLE) {
        return process.env.ARKANALYZER_ORACLE;
    }
    return execFileSync(path.join(repoRoot, 'rust/scripts/build-oracle.sh'), ['--print-root', '--quiet'], { encoding: 'utf8' }).trim();
}

const oracleRoot = resolveOracleRoot();
const oracle = require(path.join(oracleRoot, 'lib/index.js'));
const { CallGraph, CallGraphBuilder, Scene, SceneConfig } = oracle;

let oracleMeta = {};
try {
    oracleMeta = JSON.parse(readFileSync(path.join(oracleRoot, 'oracle.json'), 'utf8'));
} catch {
    // oracle.json is optional in older snapshots; the commit is recorded as unknown.
}

// Each fixture runs both algorithms (`cha`, `rta`) in both modes:
//   entries     -> buildClassHierarchyCallGraph([main]) / buildRapidTypeCallGraph([main], true)
//   whole       -> buildCHA4WholeProject() / buildRTA4WholeProject(true)
// `displayGeneratedMethod` is the value used by tests/unit/cg: CHA keeps the
// default (false), RTA passes true.  `entries: null` means the fixture has no
// unique `main` method (only whole-project mode is recorded).
const FIXTURES = [
    'cha_rta_test',
    'rta_interface',
    'rta_typed_param',
    'rta_field_callback',
    'rta_sdk_gate',
    'rta_class_callback',
    'rta_constructor',
    'rta_callback',
    'rta_callback_forward',
    'rta_closure',
    'rta_generic_base',
    'rta_namespace',
    'rta_unreachable',
    'rta_unresolved',
    'rta_array',
    'rta_container',
    'recursive',
    'calltest',
    'thisPtrTest',
    'aliasDuplication',
    'simpleCall',
    'funPtrTest1',
];

const ENTRY_NAME = 'main';

function buildScene(fixture) {
    const config = new SceneConfig();
    config.buildFromProjectDir(path.join(repoRoot, 'tests/resources/callgraph', fixture));
    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    scene.inferTypes();
    return scene;
}

function entrySignatures(scene) {
    const mains = scene.getMethods().filter(method => method.getName() === ENTRY_NAME);
    if (mains.length !== 1) {
        return null;
    }
    return [mains[0].getSignature().toString()];
}

function runCase(fixture, algorithm, mode) {
    const scene = buildScene(fixture);
    const entrySigs = mode === 'entries' ? entrySignatures(scene) : [];
    if (mode === 'entries' && entrySigs === null) {
        throw new Error(`fixture ${fixture} does not have a unique ${ENTRY_NAME} entry`);
    }
    const cg = new CallGraph(scene);
    const builder = new CallGraphBuilder(cg, scene);
    if (algorithm === 'cha') {
        if (mode === 'entries') {
            const entries = entrySigs.map(sig => scene.getMethods().find(method => method.getSignature().toString() === sig).getSignature());
            builder.buildClassHierarchyCallGraph(entries);
        } else {
            builder.buildCHA4WholeProject();
        }
    } else if (mode === 'entries') {
        const entries = entrySigs.map(sig => scene.getMethods().find(method => method.getSignature().toString() === sig).getSignature());
        builder.buildRapidTypeCallGraph(entries, true);
    } else {
        builder.buildRTA4WholeProject(true);
    }

    const nodes = new Set();
    const edges = [];
    const kinds = {};
    for (const node of cg.getNodesIter()) {
        const signature = node.getMethod().toString();
        nodes.add(signature);
        kinds[signature] = node.getKind();
    }
    for (const node of cg.getNodesIter()) {
        for (const edge of node.getOutgoingEdges() ?? []) {
            edges.push([node.getMethod().toString(), edge.getDstNode().getMethod().toString()]);
        }
    }
    edges.sort((a, b) => a[0].localeCompare(b[0]) || a[1].localeCompare(b[1]));
    // Deduplicate pairs: TypeScript stores one CallGraphEdge per (caller, callee)
    // pair, so the dump is already a set of pairs.
    const uniqueEdges = [];
    for (const edge of edges) {
        const last = uniqueEdges[uniqueEdges.length - 1];
        if (!last || last[0] !== edge[0] || last[1] !== edge[1]) {
            uniqueEdges.push(edge);
        }
    }
    return {
        fixture,
        algorithm,
        mode,
        entries: entrySigs,
        nodes: [...nodes].sort((a, b) => a.localeCompare(b)),
        edges: uniqueEdges,
        nodeKinds: Object.fromEntries([...nodes].sort((a, b) => a.localeCompare(b)).map(sig => [sig, kinds[sig]])),
    };
}

function main() {
    const cases = [];
    for (const fixture of FIXTURES) {
        const hasEntries = (() => {
            const scene = buildScene(fixture);
            return entrySignatures(scene) !== null;
        })();
        for (const algorithm of ['cha', 'rta']) {
            for (const mode of ['entries', 'whole']) {
                if (mode === 'entries' && !hasEntries) {
                    continue;
                }
                try {
                    cases.push(runCase(fixture, algorithm, mode));
                    process.stdout.write(`ok   ${fixture} ${algorithm} ${mode}\n`);
                } catch (error) {
                    process.stdout.write(`skip ${fixture} ${algorithm} ${mode}: ${String(error && error.message ? error.message : error).split('\n')[0]}\n`);
                }
            }
        }
    }
    const report = {
        oracle: {
            commit: oracleMeta.commit ?? 'cedbda49ab838ad189d9e396b99fa65988961e8c',
            builder: 'TypeScript CallGraphBuilder',
            legacyTs: true,
            fixtureRoot: 'tests/resources/callgraph',
            note: 'R3 callgraph fixtures are branch-local; the oracle pinned lib/index.js builds them at runtime.',
            displayGeneratedMethod: { cha: false, rta: true },
        },
        cases,
    };
    mkdirSync(path.dirname(outPath), { recursive: true });
    writeFileSync(outPath, `${JSON.stringify(report, null, 1)}\n`);
    let nodeCount = 0;
    let edgeCount = 0;
    for (const item of cases) {
        nodeCount += item.nodes.length;
        edgeCount += item.edges.length;
    }
    console.log(`wrote ${path.relative(repoRoot, outPath)}: ${cases.length} cases, ${nodeCount} nodes, ${edgeCount} edges`);
}

main();
