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

const path = require('node:path');

const root = process.env.ARKANALYZER_ROOT || path.resolve(__dirname, '../..');
const { Scene, SceneConfig, buildSceneConfigFromProject, SignatureCanonicalizerRegistry, Logger, LOG_LEVEL } = require(path.join(root, 'lib'));
const { ScenePrinter } = require(path.join(root, 'lib/save/PrinterBuilder'));

const args = process.argv.slice(2);
const opts = { format: 'text', infer: '1', output: 'out/ts-harness', project: '', config: '' };
for (let i = 0; i < args.length; i += 2) {
    if (args[i] && args[i].startsWith('--')) {
        opts[args[i].slice(2)] = args[i + 1];
    }
}
Logger.configure('', LOG_LEVEL.ERROR, LOG_LEVEL.INFO, false);
let config;
let input;
if (opts.config) {
    config = new SceneConfig();
    config.buildFromJson(opts.config);
    input = opts.config;
} else {
    config = buildSceneConfigFromProject(opts.project, undefined);
    input = opts.project;
}
const scene = new Scene();
scene.buildSceneFromProjectDir(config);
scene.inferTypes(Number.parseInt(opts.infer, 10));
const printer = new ScenePrinter(scene, opts.output);
if (opts.format === 'json') {
    printer.dumpToJson();
} else if (opts.format === 'dot') {
    printer.dumpToDot();
} else {
    printer.dumpToIR();
}
process.stdout.write(JSON.stringify({ input, format: opts.format, outputDir: opts.output, fileCount: SignatureCanonicalizerRegistry.getInstance().fileSigCanonicalizer.size() }) + '\n');
