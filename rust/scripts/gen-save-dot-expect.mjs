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

// Records the pinned mainline `DotFilePrinter` output for tests/resources/save.
//
// The oracle builds the scene with the mainline SceneConfig defaults (leading
// comments off) and runs inferTypes(), matching the Rust golden scene setup.
//
// Usage (from the repository root):
//   ARKANALYZER_ORACLE=<oracle-root> node rust/scripts/gen-save-dot-expect.mjs
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const outPath = path.join(repoRoot, 'rust/crates/arkanalyzer-tests/tests/save_dot_expect/save_dots.json');

function resolveOracleRoot() {
    if (process.env.ARKANALYZER_ORACLE) {
        return process.env.ARKANALYZER_ORACLE;
    }
    return execFileSync(path.join(repoRoot, 'rust/scripts/build-oracle.sh'), ['--print-root', '--quiet'], { encoding: 'utf8' }).trim();
}

const oracleRoot = resolveOracleRoot();
const oracle = require(path.join(oracleRoot, 'lib/index.js'));
const oracleMeta = JSON.parse(readFileSync(path.join(oracleRoot, 'oracle.json'), 'utf8'));
const { Scene, SceneConfig, SignatureCanonicalizerRegistry } = oracle;
const { DotFilePrinter } = require(path.join(oracleRoot, 'lib/save/DotPrinter.js'));

function sha256(text) {
    return createHash('sha256').update(text, 'utf8').digest('hex');
}

function lineCount(text) {
    return text.split('\n').length - (text.endsWith('\n') ? 1 : 0);
}

if (SignatureCanonicalizerRegistry.dispose) {
    SignatureCanonicalizerRegistry.dispose();
}
const config = new SceneConfig();
config.buildFromProjectDir(path.join(oracleRoot, 'tests/resources/save'));
const scene = new Scene();
scene.buildSceneFromProjectDir(config);
scene.inferTypes();

const files = [];
for (const file of scene.getFiles()) {
    const name = file.getName();
    if (!name.endsWith('.ts') && !name.endsWith('.ets')) {
        continue;
    }
    const source = new DotFilePrinter(file).dump();
    files.push({ name, lines: lineCount(source), sha256: sha256(source), source });
}
files.sort((left, right) => (left.name < right.name ? -1 : left.name > right.name ? 1 : 0));
if (files.length !== 14) {
    throw new Error(`expected 14 save DOT fixtures, found ${files.length}`);
}

mkdirSync(path.dirname(outPath), { recursive: true });
writeFileSync(
    outPath,
    `${JSON.stringify(
        {
            generator: 'rust/scripts/gen-save-dot-expect.mjs',
            oracleCommit: oracleMeta.commitShort,
            fixture: 'tests/resources/save',
            config: { enableLeadingComments: false, inferTypes: true },
            files,
        },
        null,
        2
    )}\n`
);
console.log(`wrote ${path.relative(repoRoot, outPath)}: ${files.length} file DOT goldens`);
