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

// Records the pinned mainline JsonPrinter output for tests/resources/save.
//
// The generated `oracle/<name>.json` files are the exact `JsonPrinter.dump()` text of
// the legacy TypeScript oracle (SceneConfig defaults + inferTypes()), sorted by fixture
// name. `save_json_golden.rs` compares Rust `dump_file_to_json` output against them.
//
// Usage (from the repository root):
//   ARKANALYZER_ORACLE=<oracle-root> node rust/scripts/gen-save-json-expect.mjs
//
// The checked-in `lib/` is not reproducible from source and must not be used; the TS side
// always comes from the pinned oracle built by `rust/scripts/build-oracle.sh`.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const outDir = path.join(repoRoot, 'rust/crates/arkanalyzer-tests/tests/save_json_expect');
const oracleDir = path.join(outDir, 'oracle');
const manifestPath = path.join(outDir, 'oracle_manifest.json');

function resolveOracleRoot() {
    if (process.env.ARKANALYZER_ORACLE) {
        return process.env.ARKANALYZER_ORACLE;
    }
    return execFileSync(path.join(repoRoot, 'rust/scripts/build-oracle.sh'), ['--print-root', '--quiet'], { encoding: 'utf8' }).trim();
}

const oracleRoot = resolveOracleRoot();
const oracle = require(path.join(oracleRoot, 'lib/index.js'));
const oracleMeta = JSON.parse(readFileSync(path.join(oracleRoot, 'oracle.json'), 'utf8'));
const { Scene, SceneConfig, JsonPrinter, SignatureCanonicalizerRegistry } = oracle;

if (SignatureCanonicalizerRegistry && SignatureCanonicalizerRegistry.dispose) {
    SignatureCanonicalizerRegistry.dispose();
}
const config = new SceneConfig({ enableLeadingComments: false });
config.buildFromProjectDir(path.join(oracleRoot, 'tests/resources/save'));
const scene = new Scene();
scene.buildSceneFromProjectDir(config);
scene.inferTypes();

function sha256(text) {
    return createHash('sha256').update(text, 'utf8').digest('hex');
}

const files = [];
for (const file of scene.getFiles()) {
    const name = file.getName();
    if (!name.endsWith('.ts') && !name.endsWith('.ets')) {
        continue;
    }
    const json = new JsonPrinter(file).dump();
    // The bytes the oracle prints are the golden, including the absence of a trailing newline.
    files.push({ name, bytes: Buffer.byteLength(json, 'utf8'), sha256: sha256(json), json });
}
files.sort((left, right) => (left.name < right.name ? -1 : left.name > right.name ? 1 : 0));
if (files.length !== 14) {
    throw new Error(`expected 14 save JSON fixtures, found ${files.length}`);
}

rmSync(oracleDir, { recursive: true, force: true });
mkdirSync(oracleDir, { recursive: true });
for (const file of files) {
    writeFileSync(path.join(oracleDir, `${file.name}.json`), file.json);
}

writeFileSync(
    manifestPath,
    `${JSON.stringify(
        {
            generator: 'rust/scripts/gen-save-json-expect.mjs',
            oracleCommit: oracleMeta.commitShort,
            fixture: 'tests/resources/save',
            config: { enableLeadingComments: false, inferTypes: true, printer: 'JsonPrinter.dump()' },
            files: files.map(file => ({ name: file.name, bytes: file.bytes, sha256: file.sha256 })),
        },
        null,
        2
    )}\n`
);
if (readdirSync(oracleDir).length !== files.length) {
    throw new Error('oracle directory does not contain exactly the recorded files');
}
console.log(`wrote ${files.length} JsonPrinter oracle files + ${path.relative(repoRoot, manifestPath)} (${files.reduce((sum, file) => sum + file.bytes, 0)} bytes)`);
