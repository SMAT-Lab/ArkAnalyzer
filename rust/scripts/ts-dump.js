#!/usr/bin/env node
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
