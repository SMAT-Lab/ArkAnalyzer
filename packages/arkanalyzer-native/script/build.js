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
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

const packageRoot = path.resolve(__dirname, '..');
const repoRoot = path.resolve(packageRoot, '..', '..');
const cargoHome = process.env.CARGO_HOME || path.join(repoRoot, '.cargo-home');
const targetDir = process.env.CARGO_TARGET_DIR || path.join(repoRoot, 'rust', 'target');
const profile = process.env.ARKANALYZER_PROFILE || 'release';

const env = { ...process.env, CARGO_HOME: cargoHome, CARGO_TARGET_DIR: targetDir };
execFileSync('cargo', ['build', '-p', 'arkanalyzer-napi', ...(profile === 'release' ? ['--release'] : [])], {
    cwd: path.join(repoRoot, 'rust'),
    stdio: 'inherit',
    env,
});

const libraryNames =
    process.platform === 'win32'
        ? ['arkanalyzer_napi.dll']
        : process.platform === 'darwin'
          ? ['libarkanalyzer_napi.dylib']
          : ['libarkanalyzer_napi.so'];

const builtDir = path.join(targetDir, profile);
const library = libraryNames.map(name => path.join(builtDir, name)).find(candidate => fs.existsSync(candidate));
if (!library) {
    console.error(`native library not found in ${builtDir}; build arkanalyzer-napi first`);
    process.exit(1);
}

const binDir = path.join(packageRoot, 'bin');
fs.mkdirSync(binDir, { recursive: true });
const destination = path.join(binDir, `arkanalyzer-${process.platform}-${process.arch}.node`);
fs.copyFileSync(library, destination);
console.log(`staged ${path.relative(repoRoot, destination)}`);
