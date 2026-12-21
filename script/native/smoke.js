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

'use strict';
const path = require('path');
const { execFileSync } = require('child_process');

const repoRoot = path.resolve(__dirname, '..', '..');
const addonEnv = process.env.ARKANALYZER_NATIVE_PATH;
const targetDirs = [
    process.env.CARGO_TARGET_DIR,
    path.join(repoRoot, 'rust', 'target'),
].filter(Boolean);
const candidates = [
    addonEnv,
    path.join(repoRoot, 'packages', 'arkanalyzer-native', 'bin', `arkanalyzer-${process.platform}-${process.arch}.node`),
    ...targetDirs.map(dir => path.join(dir, 'debug', 'libarkanalyzer_napi.dylib')),
    ...targetDirs.map(dir => path.join(dir, 'debug', 'libarkanalyzer_napi.so')),
    path.join(repoRoot, 'rust', 'target', 'debug', 'libarkanalyzer_napi.dylib'),
    path.join(repoRoot, 'rust', 'target', 'release', 'libarkanalyzer_napi.dylib'),
    path.join(repoRoot, 'rust', 'target', 'debug', 'libarkanalyzer_napi.so'),
].filter(Boolean);

const fs = require('fs');
const addonPath = candidates.find(candidate => fs.existsSync(candidate));
if (!addonPath) {
    console.error('native addon not built; run: cargo build -p arkanalyzer-napi');
    process.exit(2);
}
const staged = path.join('/tmp', 'arkanalyzer-native-smoke.node');
fs.copyFileSync(addonPath, staged);
process.env.ARKANALYZER_NATIVE = '1';
process.env.ARKANALYZER_NATIVE_PATH = staged;

function loadNativeFacade() {
    const candidates = [path.join(repoRoot, 'lib', 'native', 'index.js'), path.join(repoRoot, 'lib', 'native-build', 'index.js')];
    const found = candidates.find(candidate => fs.existsSync(candidate));
    if (!found) {
        console.error('native TypeScript layer not built; run: npx tsc -p tsconfig.prod.json');
        process.exit(2);
    }
    return require(found);
}

const native = loadNativeFacade();
const facade = native.createNativeScene();
const project = path.join(repoRoot, 'tests', 'resources', 'scene');
facade.build(project);
facade.inferTypes(1);

const failures = [];
function check(label, condition, detail) {
    if (condition) {
        console.log(`ok   ${label}`);
    } else {
        failures.push(label);
        console.log(`FAIL ${label}${detail ? ': ' + detail : ''}`);
    }
}

check('api available', native.nativeAddonAvailable());
check('file count includes sdk', facade.fileCount() > 2, String(facade.fileCount()));
const files = facade.projectFiles();
check('two project files', files.length === 2, JSON.stringify(files.map(f => f.name)));
check('class names', files.some(f => f.classNames.includes('Parent')));
const method = facade.methodSnapshot('build');
check('method signature', method !== null && method.signature.text.includes('Parent.build()'));
check('cfg blocks', method !== null && method.blockCount > 0);
check('ir text', (facade.fileIr('mainModule/main.ts') || '').includes('class %dflt'));
check('diagnostics channel', Array.isArray(facade.diagnostics()));

const asyncRun = (async () => {
    const second = native.createNativeScene();
    await second.buildAsync(project);
    second.inferTypes(1);
    check('async build parity', second.fileCount() === facade.fileCount());
})();

function compareWithTypeScriptCore(project, label) {
    const libPath = path.join(repoRoot, 'lib');
    if (!fs.existsSync(path.join(libPath, 'index.js'))) {
        console.log(`skip ${label}: TypeScript core not built (run tsc -p tsconfig.prod.json)`);
        return;
    }
    const { Scene, buildSceneConfigFromProject } = require(libPath);
    const { ScenePrinter } = require(path.join(libPath, 'save', 'PrinterBuilder'));
    const outDir = fs.mkdtempSync(path.join('/tmp', 'ark-native-ts-'));
    const savedFlag = process.env.ARKANALYZER_NATIVE;
    delete process.env.ARKANALYZER_NATIVE;
    const tsScene = new Scene();
    tsScene.buildSceneFromProjectDir(buildSceneConfigFromProject(project, undefined));
    tsScene.inferTypes(1);
    new ScenePrinter(tsScene, outDir).dumpToIR();
    if (savedFlag !== undefined) {
        process.env.ARKANALYZER_NATIVE = savedFlag;
    }

    const nativeScene = native.createNativeScene();
    nativeScene.build(project);
    nativeScene.inferTypes(1);

    const tsNames = tsScene.getFiles().map(file => file.getName());
    const nativeNames = nativeScene.projectFiles().map(file => file.name);
    check(`${label} file names`, JSON.stringify(tsNames) === JSON.stringify(nativeNames), JSON.stringify(nativeNames));
    let compared = 0;
    for (const file of nativeScene.projectFiles()) {
        const tsIrPath = path.join(outDir, `${file.name}.ir`);
        if (!fs.existsSync(tsIrPath)) {
            continue;
        }
        compared++;
        const nativeIr = nativeScene.fileIr(file.name) || '';
        check(`${label} ir ${file.name}`, nativeIr === fs.readFileSync(tsIrPath, 'utf-8'));
    }
    check(`${label} ir compared`, compared > 0, String(compared));
    fs.rmSync(outDir, { recursive: true, force: true });
}

setTimeout(() => {
    compareWithTypeScriptCore(path.join(repoRoot, 'tests', 'resources', 'sample'), 'sample');
    compareWithTypeScriptCore(path.join(repoRoot, 'tests', 'resources', 'defUseChain'), 'defUseChain');
    compareWithTypeScriptCore(path.join(repoRoot, 'tests', 'resources', 'scene'), 'scene');
    if (failures.length > 0) {
        console.error(`native smoke failed: ${failures.join(', ')}`);
        process.exit(1);
    }
    console.log('native smoke passed');
}, 0);
