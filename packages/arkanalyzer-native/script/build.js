#!/usr/bin/env node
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
