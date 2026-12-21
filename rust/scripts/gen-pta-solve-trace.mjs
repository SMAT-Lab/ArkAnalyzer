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

import path from 'node:path';
import fs from 'node:fs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(process.cwd());
const lib = p => require(path.join(repoRoot, 'lib', p));

const { SceneConfig, Scene, CallGraph, CallGraphBuilder, Pag, PointerAnalysis, PointerAnalysisConfig } = lib('index.js');
const { PtaAnalysisScale, ContextType } = lib('callgraph/pointerAnalysis/PointerAnalysisConfig.js');
const { PtsCollectionType } = lib('callgraph/pointerAnalysis/PtsDS.js');

const fixtures = process.argv.slice(2);
if (fixtures.length === 0) {
    fixtures.push('../tests/resources/pta/ExportNew');
}
const traceFixtures = [];
for (const fixture of fixtures) {
    traceFixtures.push(record(path.resolve(repoRoot, 'rust/crates/arkanalyzer-core', fixture)));
}

function record(fixture) {
const config = new SceneConfig();
config.buildFromProjectDir(fixture);
const scene = new Scene();
scene.buildSceneFromProjectDir(config);
scene.inferTypes();

const cg = new CallGraph(scene);
new CallGraphBuilder(cg, scene).buildDirectCallGraphForScene();
const entries = cg.getEntries();
const ptaConfig = PointerAnalysisConfig.create(
    2,
    './out',
    false,
    false,
    false,
    PtaAnalysisScale.WholeProgram,
    PtsCollectionType.Set,
    ContextType.CallSite
);
const pta = new PointerAnalysis(new Pag(), cg, scene, ptaConfig);
pta.setEntries(entries);
pta.start();

const pag = pta.getPag();
const results = [];
for (const method of scene.getMethods()) {
    const body = method.getBody();
    if (!body) {
        continue;
    }
    const locals = {};
    for (const [name, local] of body.getLocals()) {
        const nodes = pag.getNodesByValue(local);
        if (!nodes) {
            continue;
        }
        let count = 0;
        for (const nodeID of nodes.values()) {
            count += Array.from(pag.getNode(nodeID).getPointTo()).length;
        }
        locals[name] = count;
    }
    if (Object.keys(locals).length > 0) {
        results.push({ func: method.getName(), locals });
    }
}

const project = path.relative(repoRoot, fixture);
const knownFixtures = [
    'rust/crates/arkanalyzer-core/tests/fixtures/pta/project',
    'rust/crates/arkanalyzer-core/tests/fixtures/pta/array',
    'rust/crates/arkanalyzer-core/tests/fixtures/pta/nested',
    'rust/crates/arkanalyzer-core/tests/fixtures/pta/nested2',
    'tests/resources/pta/ExportNew',
    'tests/resources/pta/Container',
    'tests/resources/pta/Foreach',
    'tests/resources/pta/ArrayFieldOut',
    'tests/resources/pta/AVMetadataLiteral',
];
const parity = knownFixtures.includes(project);
return {
    project,
    parity,
    reason: parity ? undefined : 'export/global and container element propagation are not wired into the builder yet',
    entries: entries.length,
    results: results.sort((a, b) => a.func.localeCompare(b.func)),
};
}

const trace = {
    schema: 'arkanalyzer/pta-solve-trace@2',
    fixtures: traceFixtures,
};
const outPath = path.join(repoRoot, 'rust/crates/arkanalyzer-core/tests/fixtures/pta/solve_trace.json');
fs.writeFileSync(outPath, JSON.stringify(trace, null, 2) + '\n');
console.log('wrote', outPath);
