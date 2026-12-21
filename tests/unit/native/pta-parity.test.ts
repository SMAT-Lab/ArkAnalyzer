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

import * as path from 'path';
import { describe, expect, it } from 'vitest';
import { buildSceneConfigFromProject, Scene } from '../../../src';
import { PointerAnalysis } from '../../../src/callgraph/pointerAnalysis/PointerAnalysis';
import { PointerAnalysisConfig } from '../../../src/callgraph/pointerAnalysis/PointerAnalysisConfig';
import { Pag, PagNode } from '../../../src/callgraph/pointerAnalysis/Pag';
import { Local } from '../../../src/core/base/Local';
import { ArkFile } from '../../../src/core/model/ArkFile';
import { ArkMethod } from '../../../src/core/model/ArkMethod';
import { createNativeScene, loadNativeAddon, NativeLoadError } from '../../../src/native';
import { LEGACY_TS_ENV } from '../../../src/native/protocol';

const fixtureDir = path.resolve(__dirname, '..', '..', '..', 'rust', 'crates', 'arkanalyzer-core', 'tests', 'fixtures', 'pta', 'project');

function nativeAvailable(): boolean {
    try {
        loadNativeAddon();
        return true;
    } catch (error) {
        if (error instanceof NativeLoadError) {
            return false;
        }
        throw error;
    }
}

function buildTsScene(): Scene {
    const saved = process.env[LEGACY_TS_ENV];
    process.env[LEGACY_TS_ENV] = '1';
    try {
        const config = buildSceneConfigFromProject(fixtureDir, undefined);
        const scene = new Scene();
        scene.buildSceneFromProjectDir(config);
        scene.inferTypes(1);
        return scene;
    } finally {
        if (saved === undefined) {
            Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
        } else {
            process.env[LEGACY_TS_ENV] = saved;
        }
    }
}

function tsPointsToCounts(scene: Scene): Map<string, number> {
    const entry = scene
        .getFiles()
        .flatMap(file => file.getClasses())
        .flatMap(cls => cls.getMethods(true))
        .find(method => method.getName() === 'entry');
    expect(entry).toBeDefined();
    const config = PointerAnalysisConfig.create(1, path.join(process.cwd(), 'out', 'pta-parity'), false, false);
    const analysis = PointerAnalysis.pointerAnalysisForMethod(scene, entry!, config);
    const pag = analysis.getPag();
    const counts = new Map<string, number>();
    for (const file of scene.getFiles()) {
        collectFilePointsToCounts(pag, file, counts);
    }
    return counts;
}

function collectFilePointsToCounts(pag: Pag, file: ArkFile, counts: Map<string, number>): void {
    for (const cls of file.getClasses()) {
        for (const method of cls.getMethods(true)) {
            collectMethodPointsToCounts(pag, cls.getName(), method, counts);
        }
    }
}

function collectMethodPointsToCounts(pag: Pag, className: string, method: ArkMethod, counts: Map<string, number>): void {
    const body = method.getBody();
    if (!body) {
        return;
    }
    for (const [name, local] of body.getLocals()) {
        const count = pointToCount(pag, local);
        if (count > 0) {
            counts.set(`${className}::${method.getName()}::${name}`, count);
        }
    }
}

function pointToCount(pag: Pag, local: Local): number {
    const nodes = pag.getNodesByValue(local);
    if (!nodes) {
        return 0;
    }
    let count = 0;
    for (const nodeId of nodes.values()) {
        const node = pag.getNode(nodeId) as PagNode | undefined;
        count += node ? node.getPointTo().count() : 0;
    }
    return count;
}

function nativePointsToCounts(): Map<string, number> {
    const facade = createNativeScene();
    facade.build(fixtureDir);
    facade.inferTypes(1);
    const scene = facade.sceneSnapshot(false);
    const entryIndex = (scene.methods.name as string[]).indexOf('entry');
    expect(entryIndex).toBeGreaterThanOrEqual(0);
    const entryId = (scene.methods.id as number[])[entryIndex];
    const snapshot = facade.ptaSnapshot(entryId, { context: 'func' }, false);
    const counts = new Map<string, number>();
    (snapshot.locals.method as number[]).forEach((methodId, index) => {
        const methodIndex = (snapshot.methods.id as number[]).indexOf(methodId);
        const key = `${snapshot.methods.class[methodIndex]}::${snapshot.methods.name[methodIndex]}::${snapshot.locals.name[index]}`;
        counts.set(key, snapshot.locals.pts_count[index] as number);
    });
    return counts;
}

describe('pta parity', () => {
    it.skipIf(!nativeAvailable())('matches per-local points-to counts for a method-level analysis', () => {
        const tsCounts = tsPointsToCounts(buildTsScene());
        const nativeCounts = nativePointsToCounts();
        expect(tsCounts.size).toBeGreaterThan(0);
        const keys = new Set([...tsCounts.keys(), ...nativeCounts.keys()]);
        const mismatches: string[] = [];
        for (const key of [...keys].sort()) {
            if (key.endsWith('::this')) {
                continue;
            }
            const ts = tsCounts.get(key) ?? 0;
            const native = nativeCounts.get(key) ?? 0;
            if (ts !== native) {
                mismatches.push(`${key}: ts=${ts} native=${native}`);
            }
        }
        expect(mismatches).toEqual([]);
    });
});
