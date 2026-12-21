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

// Records the pinned mainline source printer output for tests/resources/save.
//
// The `files` table is the oracle the Rust `dump_file_to_source` is compared with:
// the mainline SceneConfig defaults (leading comments off) with inferTypes().
// The `mainlineExpectations` table replays the whole-file EXPECT templates from
// tests/unit/save against the oracle with each test's own configuration and also
// records their hashes.
//
// Usage (from the repository root):
//   ARKANALYZER_ORACLE=<oracle-root> node rust/scripts/gen-save-source-expect.mjs
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const outPath = path.join(repoRoot, 'rust/crates/arkanalyzer-tests/tests/save_source_expect/save_sources.json');
const ts = require('typescript');

function resolveOracleRoot() {
    if (process.env.ARKANALYZER_ORACLE) {
        return process.env.ARKANALYZER_ORACLE;
    }
    return execFileSync(path.join(repoRoot, 'rust/scripts/build-oracle.sh'), ['--print-root', '--quiet'], { encoding: 'utf8' }).trim();
}

const oracleRoot = resolveOracleRoot();
const oracle = require(path.join(oracleRoot, 'lib/index.js'));
const oracleMeta = JSON.parse(readFileSync(path.join(oracleRoot, 'oracle.json'), 'utf8'));
const { Scene, SceneConfig, SignatureCanonicalizerRegistry, SourceFilePrinter } = oracle;

const EXPECTATIONS = [
    {
        test: 'tests/unit/save/SourceClasses.test.ts',
        case: 'case1: whole file',
        constant: 'SourceClassesTest_CASE1_EXPECT',
        file: 'classes.ets',
        leadingComments: true,
        inferTypes: true,
    },
    {
        test: 'tests/unit/save/SourceEnums.test.ts',
        case: 'case1: whole file',
        constant: 'CASE1_EXPECT',
        file: 'enums.ts',
        leadingComments: true,
        inferTypes: false,
    },
    {
        test: 'tests/unit/save/SourceFor.test.ts',
        case: 'case1: whole file',
        constant: 'CASE1_EXPECT',
        file: 'iterators-and-generators.ts',
        leadingComments: true,
        inferTypes: false,
    },
    {
        test: 'tests/unit/save/SourceGenerics.test.ts',
        case: 'case1: whole file',
        constant: 'CASE1_EXPECT',
        file: 'generics.ts',
        leadingComments: true,
        inferTypes: true,
    },
    {
        test: 'tests/unit/save/SourceModules.test.ts',
        case: 'case1: whole file',
        constant: 'CASE1_EXPECT',
        file: 'modules.ts',
        leadingComments: true,
        inferTypes: false,
    },
    {
        test: 'tests/unit/save/SourceNamespace.test.ts',
        case: 'case1: whole file',
        constant: 'CASE1_EXPECT',
        file: 'namespaces.ts',
        leadingComments: true,
        inferTypes: false,
    },
    {
        test: 'tests/unit/save/SourceThrow.test.ts',
        case: 'case1: whole file',
        constant: 'CASE1_EXPECT',
        file: 'throw.ts',
        leadingComments: true,
        inferTypes: false,
    },
    {
        test: 'tests/unit/save/SourceTypeAlias.test.ts',
        case: 'case1: whole file',
        constant: 'SourceTypeAliasTest_CASE1_EXPECT',
        file: 'type_alias.ts',
        leadingComments: false,
        inferTypes: true,
    },
];

function sha256(text) {
    return createHash('sha256').update(text, 'utf8').digest('hex');
}

function lineCount(text) {
    return text.split('\n').length - (text.endsWith('\n') ? 1 : 0);
}

function extractTemplateLiteral(testFile, constantName) {
    const source = readFileSync(path.join(repoRoot, testFile), 'utf8');
    const sourceFile = ts.createSourceFile(testFile, source, ts.ScriptTarget.Latest, true);
    let found;
    const visit = node => {
        if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.name.text === constantName) {
            if (node.initializer && ts.isNoSubstitutionTemplateLiteral(node.initializer)) {
                found = node.initializer.text;
            }
        }
        ts.forEachChild(node, visit);
    };
    visit(sourceFile);
    if (found === undefined) {
        throw new Error(`${testFile} has no template literal ${constantName}`);
    }
    return found;
}

function buildScene(leadingComments, inferTypes) {
    if (SignatureCanonicalizerRegistry.dispose) {
        SignatureCanonicalizerRegistry.dispose();
    }
    const config = new SceneConfig({ enableLeadingComments: leadingComments });
    config.buildFromProjectDir(path.join(oracleRoot, 'tests/resources/save'));
    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    if (inferTypes) {
        scene.inferTypes();
    }
    return scene;
}

function dumpWholeFile(scene, name) {
    const file = scene.getFiles().find(value => value.getName() === name);
    if (!file) {
        throw new Error(`oracle scene has no file ${name}`);
    }
    return new SourceFilePrinter(file).dump();
}

const oracleScene = buildScene(false, true);
const files = [];
for (const file of oracleScene.getFiles()) {
    const name = file.getName();
    if (!name.endsWith('.ts') && !name.endsWith('.ets')) {
        continue;
    }
    const source = new SourceFilePrinter(file).dump();
    files.push({ name, lines: lineCount(source), sha256: sha256(source), source });
}
files.sort((left, right) => (left.name < right.name ? -1 : left.name > right.name ? 1 : 0));

const mainlineExpectations = [];
for (const expectation of EXPECTATIONS) {
    const expected = extractTemplateLiteral(expectation.test, expectation.constant);
    const scene = buildScene(expectation.leadingComments, expectation.inferTypes);
    const actual = dumpWholeFile(scene, expectation.file);
    if (actual !== expected) {
        throw new Error(
            `${expectation.test} ${expectation.case}: oracle output differs from ${expectation.constant} (${actual.length} vs ${expected.length} chars)`
        );
    }
    mainlineExpectations.push({
        test: expectation.test,
        case: expectation.case,
        constant: expectation.constant,
        file: expectation.file,
        leadingComments: expectation.leadingComments,
        inferTypes: expectation.inferTypes,
        lines: lineCount(expected),
        sha256: sha256(expected),
        source: expected,
    });
}

if (files.length !== 14) {
    throw new Error(`expected 14 save source fixtures, found ${files.length}`);
}

mkdirSync(path.dirname(outPath), { recursive: true });
writeFileSync(
    outPath,
    `${JSON.stringify(
        {
            generator: 'rust/scripts/gen-save-source-expect.mjs',
            oracleCommit: oracleMeta.commitShort,
            fixture: 'tests/resources/save',
            config: { enableLeadingComments: false, inferTypes: true },
            files,
            mainlineExpectations,
        },
        null,
        2
    )}\n`
);
console.log(
    `wrote ${path.relative(repoRoot, outPath)}: ${files.length} files, ${mainlineExpectations.length} mainline whole-file expectations replayed`
);
