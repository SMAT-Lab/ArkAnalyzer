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

// Records the mainline TypeScript PointerAnalysis per-local points-to sets for
// the representative PTA fixtures so the Rust PTA can be compared with the
// TypeScript oracle instead of hand-written expectations.
//
// The oracle is the pinned mainline snapshot (`ARKANALYZER_ORACLE`, built by
// `rust/scripts/build-oracle.sh`).  Each case runs
// `PointerAnalysis.pointerAnalysisForMethod` with the same k/context/collection
// configuration as the corresponding `tests/unit/pta` case (branch-local
// fixtures are read from this repository).  The recorded `targets` are sorted
// canonical descriptors of the points-to target PAG nodes: `new:<type>`,
// `newarray:<element type>`, `fn:<method signature>`.  Node ids are local to a
// PAG build, so descriptors are what both implementations can compare.
//
// Usage (from the repository root):
//   ARKANALYZER_ORACLE=<oracle-root> node rust/scripts/gen-pta-expect.mjs
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const outPath = path.join(repoRoot, 'rust/crates/arkanalyzer-tests/tests/pta_expect/pta_golden.json');

process.env.ARKANALYZER_LEGACY_TS = '1';

function resolveOracleRoot() {
    if (process.env.ARKANALYZER_ORACLE) {
        return process.env.ARKANALYZER_ORACLE;
    }
    return execFileSync(path.join(repoRoot, 'rust/scripts/build-oracle.sh'), ['--print-root', '--quiet'], { encoding: 'utf8' }).trim();
}

const oracleRoot = resolveOracleRoot();
const oracle = require(path.join(oracleRoot, 'lib/index.js'));
const { SceneConfig, Scene, PointerAnalysis, PointerAnalysisConfig, SignatureCanonicalizerRegistry } = oracle;
const { PtaAnalysisScale, ContextType } = require(path.join(oracleRoot, 'lib/callgraph/pointerAnalysis/PointerAnalysisConfig.js'));
const { PtsCollectionType } = require(path.join(oracleRoot, 'lib/callgraph/pointerAnalysis/PtsDS.js'));

let oracleMeta = {};
try {
    oracleMeta = JSON.parse(readFileSync(path.join(oracleRoot, 'oracle.json'), 'utf8'));
} catch {
    // oracle.json is optional in older snapshots; the commit is recorded as unknown.
}

// `sdk` is optional.  The AVMetadataLiteral case mirrors its unit test: it adds
// `tests/resources/Sdk` as `etsSdk`.  The remaining cases mirror the default
// SceneConfig used by `tests/unit/pta` (the worktree's `builtIn/typescript`
// SDK is a stub that contributes no project types).
const CASES = [
    { id: 'project-entry', fixture: 'rust/crates/arkanalyzer-core/tests/fixtures/pta/project', entry: 'entry', kLimit: 2, context: 'func', ptsCollection: 'set' },
    { id: 'project-main', fixture: 'rust/crates/arkanalyzer-core/tests/fixtures/pta/project', entry: 'main', kLimit: 2, context: 'func', ptsCollection: 'set' },
    { id: 'ArrayFieldOut', fixture: 'tests/resources/pta/ArrayFieldOut', entry: 'main', kLimit: 2, context: 'func', ptsCollection: 'set' },
    { id: 'Container', fixture: 'tests/resources/pta/Container', entry: 'main', kLimit: 2, context: 'func', ptsCollection: 'set' },
    { id: 'Foreach', fixture: 'tests/resources/pta/Foreach', entry: 'main', kLimit: 2, context: 'func', ptsCollection: 'set' },
    { id: 'closure', fixture: 'tests/resources/pta/closure', entry: 'main', kLimit: 2, context: 'func', ptsCollection: 'set' },
    { id: 'ExportNew-bitvector', fixture: 'tests/resources/pta/ExportNew', entry: 'main', kLimit: 2, context: 'callsite', ptsCollection: 'bitvector' },
    { id: 'ExportNew-set', fixture: 'tests/resources/pta/ExportNew', entry: 'main', kLimit: 2, context: 'callsite', ptsCollection: 'set' },
    { id: 'ExportNew2-bitvector', fixture: 'tests/resources/pta/ExportNew2', entry: 'main', kLimit: 2, context: 'callsite', ptsCollection: 'bitvector' },
    { id: 'ExportNew3-bitvector', fixture: 'tests/resources/pta/ExportNew3', entry: 'main', kLimit: 2, context: 'callsite', ptsCollection: 'bitvector' },
    { id: 'FunctionType', fixture: 'tests/resources/pta/FunctionType', entry: 'main', kLimit: 2, context: 'func', ptsCollection: 'set' },
    { id: 'AVMetadataLiteral', fixture: 'tests/resources/pta/AVMetadataLiteral', entry: 'main', kLimit: 2, context: 'func', ptsCollection: 'set', sdk: 'tests/resources/Sdk' },
];

function contextType(name) {
    switch (name) {
        case 'callsite':
            return ContextType.CallSite;
        case 'func':
            return ContextType.Func;
        case 'obj':
            return ContextType.Obj;
        default:
            throw new Error(`unknown context type ${name}`);
    }
}

function ptsType(name) {
    switch (name) {
        case 'set':
            return PtsCollectionType.Set;
        case 'bitvector':
            return PtsCollectionType.BitVector;
        default:
            throw new Error(`unknown points-to collection ${name}`);
    }
}

function targetDescriptor(node) {
    const value = node.getValue();
    const valueClass = value && value.constructor ? value.constructor.name : '';
    if (valueClass === 'ArkNewArrayExpr') {
        return `newarray:${value.getBaseType()}`;
    }
    const nodeClass = node.constructor ? node.constructor.name : '';
    if (nodeClass === 'PagFuncNode') {
        const method = node.getMethod();
        if (!method) {
            return 'fn:<no-method>';
        }
        return `fn:${method}`;
    }
    try {
        if (valueClass === 'ArkNewExpr' || nodeClass === 'PagNewContainerExprNode' || nodeClass === 'PagNewExprNode') {
            return `new:${value.getType()}`;
        }
    } catch {
        // Fall through to the generic descriptor below.
    }
    return `other:${nodeClass}:${value}`;
}

function byText(left, right) {
    return left < right ? -1 : left > right ? 1 : 0;
}

function buildScene(spec) {
    const config = new SceneConfig();
    const fixture = path.resolve(repoRoot, spec.fixture);
    config.buildFromProjectDir(fixture);
    if (spec.sdk) {
        config.getSdksObj().push({ moduleName: '', name: 'etsSdk', path: path.resolve(repoRoot, spec.sdk) });
    }
    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    scene.inferTypes();
    return scene;
}

function runCase(spec) {
    const scene = buildScene(spec);
    const entryMethods = scene.getMethods().filter(method => method.getName() === spec.entry);
    if (entryMethods.length !== 1) {
        throw new Error(`fixture ${spec.fixture} has ${entryMethods.length} methods named ${spec.entry}`);
    }
    const entryMethod = entryMethods[0];
    const entrySignature = entryMethod.getSignature().toString();
    const ptaConfig = PointerAnalysisConfig.create(
        spec.kLimit,
        path.join(os.tmpdir(), `arkanalyzer-pta-oracle-${process.pid}-${spec.id}`),
        false,
        false,
        false,
        PtaAnalysisScale.WholeProgram,
        ptsType(spec.ptsCollection),
        contextType(spec.context)
    );
    const pta = PointerAnalysis.pointerAnalysisForMethod(scene, entryMethod, ptaConfig);
    const pag = pta.getPag();
    const locals = [];
    for (const method of scene.getMethods()) {
        const body = method.getBody();
        if (!body) {
            continue;
        }
        const methodSignature = method.getSignature().toString();
        for (const [localName, local] of body.getLocals()) {
            const nodes = pag.getNodesByValue(local);
            if (!nodes) {
                continue;
            }
            const targetIds = new Set();
            for (const nodeId of nodes.values()) {
                const node = pag.getNode(nodeId);
                if (!node) {
                    continue;
                }
                for (const target of node.getPointTo()) {
                    targetIds.add(target);
                }
            }
            const targets = [...targetIds].map(target => targetDescriptor(pag.getNode(target))).sort(byText);
            if (targets.length > 0) {
                locals.push({ method: methodSignature, local: localName, count: targets.length, targets });
            }
        }
    }
    locals.sort((left, right) => byText(left.method, right.method) || byText(left.local, right.local));
    return {
        id: spec.id,
        fixture: spec.fixture,
        mode: 'method',
        entry: spec.entry,
        entrySignature,
        kLimit: spec.kLimit,
        context: spec.context,
        ptsCollection: spec.ptsCollection,
        sdk: spec.sdk ?? null,
        pagNodes: typeof pag.getNodeNum === 'function' ? pag.getNodeNum() : null,
        locals,
    };
}

function main() {
    const cases = [];
    for (const spec of CASES) {
        try {
            cases.push(runCase(spec));
            process.stdout.write(`ok   ${spec.id}\n`);
        } catch (error) {
            process.stdout.write(`fail ${spec.id}: ${String(error && error.message ? error.message : error).split('\n')[0]}\n`);
            throw error;
        } finally {
            SignatureCanonicalizerRegistry.dispose();
            PointerAnalysisConfig.dispose();
        }
    }
    const report = {
        schema: 'arkanalyzer/pta-oracle-golden@1',
        oracle: {
            commit: oracleMeta.commit ?? 'unknown',
            commitShort: oracleMeta.commitShort ?? 'unknown',
            treeSha256: oracleMeta.treeSha256 ?? 'unknown',
            builder: 'TypeScript PointerAnalysis.pointerAnalysisForMethod',
            legacyTs: true,
            note: 'PTA fixtures are branch-local; the pinned oracle lib/index.js builds them at runtime. targets are sorted canonical PAG-node descriptors with multiplicity; count equals targets.length.',
        },
        cases,
    };
    mkdirSync(path.dirname(outPath), { recursive: true });
    writeFileSync(outPath, `${JSON.stringify(report, null, 1)}\n`);
    let localCount = 0;
    let targetCount = 0;
    for (const item of cases) {
        for (const local of item.locals) {
            localCount += 1;
            targetCount += local.count;
        }
    }
    console.log(`wrote ${path.relative(repoRoot, outPath)}: ${cases.length} cases, ${localCount} locals, ${targetCount} target descriptors`);
}

main();
