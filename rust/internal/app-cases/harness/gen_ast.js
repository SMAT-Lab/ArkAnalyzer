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

const fs = require('fs');
const path = require('path');
const ts = require('ohos-typescript');
const { Scene, buildSceneConfigFromProject } = require('../../../lib');
const { parseArkSourceFile } = require('../../../lib/utils/parseArkSourceFile');
const { ETS_COMPILER_OPTIONS } = require('../../../lib/core/common/EtsConst');

const corpusPath = process.argv[2];
const outDir = process.argv[3];
const sdkHome = process.argv[4] || '/home/redx/OH_SDK/6.1/default';

function visit(node, sf) {
    const o = { kind: node.kind, pos: node.pos, end: node.end, flags: node.flags };
    const kids = [];
    ts.forEachChild(node, (c) => {
        kids.push(visit(c, sf));
    });
    if (kids.length) {
        o.children = kids;
    } else {
        o.text = node.getText(sf);
    }
    return o;
}

function main() {
    const config = buildSceneConfigFromProject('tests/resources/scene/mainModule', sdkHome);
    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    const componentCount = ETS_COMPILER_OPTIONS.ets.components.length;

    fs.mkdirSync(outDir, { recursive: true });
    const corpus = fs.readFileSync(corpusPath, 'utf8').trim().split('\n').filter(Boolean);
    const manifest = [];
    corpus.forEach((file, i) => {
        const text = fs.readFileSync(file, 'utf8');
        const sf = parseArkSourceFile(file, text, false, ETS_COMPILER_OPTIONS);
        const ast = visit(sf, sf);
        const result = {
            fileName: file,
            textLength: sf.text.length,
            statementCount: sf.statements.length,
            parseDiagnostics: sf.parseDiagnostics.length,
            libReferences: sf.libReferenceDirectives.map((r) => r.fileName),
            ast,
        };
        const name = `${String(i).padStart(3, '0')}-${path.basename(file)}.json`;
        fs.writeFileSync(path.join(outDir, name), JSON.stringify(result));
        manifest.push({ index: i, file, name, nodes: countNodes(ast) });
    });
    fs.writeFileSync(path.join(outDir, 'manifest.json'), JSON.stringify({ componentCount, files: manifest }, null, 2));
    process.stdout.write(`${JSON.stringify({ componentCount, files: manifest.length, totalNodes: manifest.reduce((a, m) => a + m.nodes, 0) })}\n`);
}

function countNodes(o) {
    let n = 1;
    if (o.children) for (const c of o.children) n += countNodes(c);
    return n;
}

main();