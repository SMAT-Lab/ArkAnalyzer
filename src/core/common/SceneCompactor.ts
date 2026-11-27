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

import { SignatureCanonicalizerRegistry } from './SignatureCanonicalizerRegistry';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'SceneCompactor');

/**
 * @internal Drives the hierarchy-level compaction that must wait until every type-inference round
 * has finished. Each model decides what its own `compactAfterTypeInference` should shrink; this
 * entry point only enumerates the current models once.
 */
export function compactSceneMemory(): void {
    const start = Date.now();
    const registry = SignatureCanonicalizerRegistry.getInstance();

    const fieldCanonicalizer = registry.fieldSigCanonicalizer;
    let fieldCount = 0;
    for (let id = 1; id < fieldCanonicalizer.size(); id++) {
        const field = fieldCanonicalizer.getModel(id);
        if (field !== undefined) {
            field.compactAfterTypeInference();
            fieldCount++;
        }
    }

    const methodCanonicalizer = registry.methodSigCanonicalizer;
    let bodyCount = 0;
    for (let id = 1; id < methodCanonicalizer.size(); id++) {
        const method = methodCanonicalizer.getModel(id);
        if (method === undefined || method.getBody() === undefined) {
            continue;
        }
        method.compactAfterTypeInference();
        bodyCount++;
    }

    logger.info(`compactSceneMemory: compacted ${bodyCount} bodies and ${fieldCount} fields in ${Date.now() - start}ms`);
}
