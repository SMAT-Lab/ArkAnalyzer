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

const { parseArgs } = require('node:util');
const { Scene, SceneConfig, buildSceneConfigFromProject, SignatureCanonicalizerRegistry, Logger, LOG_LEVEL } = require('../../../lib');
const { ScenePrinter } = require('../../../lib/save/PrinterBuilder');
const { ArkAnalyzerError, ArkErrorCode } = require('../../../lib/core/common/ArkError');

const { values } = parseArgs({
    options: {
        config: { type: 'string' },
        project: { type: 'string' },
        'ohos-sdk-home': { type: 'string' },
        output: { type: 'string', default: 'out/harness' },
        format: { type: 'string', default: 'text' },
        infer: { type: 'string', default: '1' },
        log: { type: 'string', default: '' },
    },
});

function main() {
    const format = (values.format ?? 'text').toLowerCase();
    if (!['text', 'json', 'dot'].includes(format)) {
        throw new ArkAnalyzerError({ errCode: ArkErrorCode.CLI_INVALID_OPTION, errMsg: `Unsupported format: ${values.format}. Expected one of: text, json, dot` });
    }
    const inferRounds = Number.parseInt(values.infer ?? '1', 10);
    const outputDir = values.output ?? 'out/harness';

    Logger.configure(values.log ?? '', LOG_LEVEL.ERROR, LOG_LEVEL.INFO, false);

    let config;
    let input;
    if (values.config) {
        config = new SceneConfig();
        config.buildFromJson(values.config);
        input = values.config;
    } else if (values.project) {
        config = buildSceneConfigFromProject(values.project, values['ohos-sdk-home']);
        input = values.project;
    } else {
        throw new ArkAnalyzerError({ errCode: ArkErrorCode.CLI_INVALID_OPTION, errMsg: 'Missing required --config <path> or --project <dir>' });
    }

    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    scene.inferTypes(inferRounds);

    const fileCount = SignatureCanonicalizerRegistry.getInstance().fileSigCanonicalizer.size();
    const printer = new ScenePrinter(scene, outputDir);
    switch (format) {
        case 'json':
            printer.dumpToJson();
            break;
        case 'dot':
            printer.dumpToDot();
            break;
        default:
            printer.dumpToIR();
            break;
    }
    process.stdout.write(`${JSON.stringify({ input, format, outputDir, fileCount })}\n`);
}

try {
    main();
} catch (err) {
    let errCode = 1;
    if (err instanceof ArkAnalyzerError) {
        errCode = err.getErrCode();
        console.error(err.toString());
    } else {
        console.error(err);
    }
    process.exit(errCode);
}