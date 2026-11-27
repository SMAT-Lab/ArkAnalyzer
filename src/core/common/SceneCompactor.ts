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

interface CompactedCounts {
    fields: number;
    methods: number;
    classes: number;
    files: number;
    namespaces: number;
}

/**
 * @internal Compacts every model registered when the SDK stage finishes. Only SDK models exist at
 * that point, so no project/SDK filter is needed; the later project build benefits from the
 * reduced baseline.
 */
export function compactSceneAfterSdkBuild(): void {
    const start = Date.now();
    const counts = compactRegisteredModels(false);
    logger.info(`compactSceneAfterSdkBuild: ${formatCounts(counts)} in ${Date.now() - start}ms`);
}

/**
 * @internal Compacts the project models once every type-inference round has finished. SDK models
 * are skipped because they were already compacted right after the SDK inference.
 */
export function compactSceneMemory(): void {
    const start = Date.now();
    const counts = compactRegisteredModels(true);
    logger.info(`compactSceneMemory: ${formatCounts(counts)} in ${Date.now() - start}ms`);
}

function compactRegisteredModels(projectOnly: boolean): CompactedCounts {
    const registry = SignatureCanonicalizerRegistry.getInstance();
    const counts: CompactedCounts = { fields: 0, methods: 0, classes: 0, files: 0, namespaces: 0 };

    const fieldCanonicalizer = registry.fieldSigCanonicalizer;
    for (let id = 1; id < fieldCanonicalizer.size(); id++) {
        const field = fieldCanonicalizer.getModel(id);
        if (field === undefined) {
            continue;
        }
        if (projectOnly && !field.getDeclaringArkClass().getDeclaringArkFile().isProjectFile()) {
            continue;
        }
        field.compactAfterTypeInference();
        counts.fields++;
    }

    const methodCanonicalizer = registry.methodSigCanonicalizer;
    for (let id = 1; id < methodCanonicalizer.size(); id++) {
        const method = methodCanonicalizer.getModel(id);
        if (method === undefined) {
            continue;
        }
        if (projectOnly && !method.getDeclaringArkFile().isProjectFile()) {
            continue;
        }
        if (method.getBody() === undefined) {
            method.compactAfterBodyBuild();
        }
        method.compactAfterTypeInference();
        counts.methods++;
    }

    const classCanonicalizer = registry.classSigCanonicalizer;
    for (let id = 1; id < classCanonicalizer.size(); id++) {
        const cls = classCanonicalizer.getModel(id);
        if (cls === undefined) {
            continue;
        }
        if (projectOnly && !cls.getDeclaringArkFile().isProjectFile()) {
            continue;
        }
        cls.compactAfterTypeInference();
        counts.classes++;
    }

    const fileCanonicalizer = registry.fileSigCanonicalizer;
    for (let id = 1; id < fileCanonicalizer.size(); id++) {
        const file = fileCanonicalizer.getModel(id);
        if (file === undefined) {
            continue;
        }
        if (projectOnly && !file.isProjectFile()) {
            continue;
        }
        file.compactAfterTypeInference();
        counts.files++;
    }

    const namespaceCanonicalizer = registry.namespaceSigCanonicalizer;
    for (let id = 1; id < namespaceCanonicalizer.size(); id++) {
        const ns = namespaceCanonicalizer.getModel(id);
        if (ns === undefined) {
            continue;
        }
        if (projectOnly && !ns.getDeclaringArkFile().isProjectFile()) {
            continue;
        }
        ns.compactAfterTypeInference();
        counts.namespaces++;
    }

    return counts;
}

function formatCounts(counts: CompactedCounts): string {
    return `compacted ${counts.methods} methods, ${counts.fields} fields, ${counts.classes} classes, ${counts.files} files, ${counts.namespaces} namespaces`;
}
