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
import { buildSceneConfigFromProject, JsonPrinter, Scene } from '../../../src';
import { createNativeScene, loadNativeAddon, NativeLoadError } from '../../../src/native';
import { LEGACY_TS_ENV } from '../../../src/native/protocol';

const resourcesDir = path.resolve(__dirname, '..', '..', 'resources');
const projectDir = path.join(resourcesDir, 'defUseChain');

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

describe('native facade: batch, analysis and editing entries', () => {
    const available = nativeAvailable();

    it.skipIf(!available)('filters the scene snapshot by file ids', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const scene = facade.sceneSnapshot(false);
        const fileId = scene.files.id[0] as number;
        const filtered = facade.sceneSnapshot(false, [fileId]);
        expect(filtered).toEqual(facade.fileSnapshot(fileId));
        expect(filtered.counts.files).toBe(1);
        const empty = facade.sceneSnapshot(false, [999999]);
        expect(empty.counts.files).toBe(0);
        expect(empty.counts.classes).toBe(0);
    });

    it.skipIf(!available)('filters the scene snapshot by class ids', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const scene = facade.sceneSnapshot(false);
        const classId = scene.classes.id[0] as number;
        const filtered = facade.sceneSnapshot(false, undefined, [classId]);
        expect(filtered.counts.classes).toBe(1);
        expect(filtered.classes.id).toEqual([classId]);
        for (const methodClass of filtered.methods.classId) {
            expect(methodClass).toBe(classId);
        }
        for (const fieldClass of filtered.fields.classId) {
            expect(fieldClass).toBe(classId);
        }
        const empty = facade.sceneSnapshot(false, undefined, [999999]);
        expect(empty.counts.classes).toBe(0);
        expect(empty.counts.methods).toBe(0);
    });

    it.skipIf(!available)('returns a columnar call graph snapshot whose edges reference its nodes', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const snapshot = facade.callGraphSnapshot('cha', true, [], false);
        expect(snapshot.nodes.id.length).toBeGreaterThan(0);
        expect(snapshot.nodes.signature.length).toBe(snapshot.nodes.id.length);
        expect(snapshot.nodes.name.length).toBe(snapshot.nodes.id.length);
        expect(snapshot.edges.caller.length).toBe(snapshot.edges.callee.length);
        expect(snapshot.counts.nodes).toBe(snapshot.nodes.id.length);
        expect(snapshot.counts.edges).toBe(snapshot.edges.caller.length);
        const ids = new Set(snapshot.nodes.id);
        for (const caller of snapshot.edges.caller) {
            expect(ids.has(caller)).toBe(true);
        }
        for (const callee of snapshot.edges.callee) {
            expect(ids.has(callee)).toBe(true);
        }
    });

    it.skipIf(!available)('returns the same JSON IR as the TypeScript JsonPrinter', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const scene = facade.sceneSnapshot(false);
        const fileId = scene.files.id[0] as number;
        const fileName = scene.files.name[0] as string;
        const nativeJson = facade.fileJson(fileId);
        expect(nativeJson).not.toBeNull();

        const saved = process.env.LEGACY_TS_ENV;
        process.env[LEGACY_TS_ENV] = '1';
        try {
            const tsConfig = buildSceneConfigFromProject(projectDir, undefined);
            const tsScene = new Scene();
            tsScene.buildSceneFromProjectDir(tsConfig);
            tsScene.inferTypes(1);
            const file = tsScene.getFiles().find(candidate => candidate.getName() === fileName);
            expect(file).toBeDefined();
            expect(nativeJson).toBe(new JsonPrinter(file!).dump());
        } finally {
            if (saved === undefined) {
                Reflect.deleteProperty(process.env, LEGACY_TS_ENV);
            } else {
                process.env[LEGACY_TS_ENV] = saved;
            }
        }
    });

    it.skipIf(!available)('returns only the unknown files and classes for a delta snapshot', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const scene = facade.sceneSnapshot(false);
        const knownFile = scene.files.id[0] as number;
        const delta = facade.sceneSnapshotDelta(false, [knownFile]);
        expect(delta.files.id).not.toContain(knownFile);
        for (const classId of delta.classes.id) {
            expect(scene.classes.id).toContain(classId);
        }
        const everything = facade.sceneSnapshotDelta(false, scene.files.id as number[], scene.classes.id as number[]);
        expect(everything.counts.files).toBe(0);
        expect(everything.counts.classes).toBe(0);
    });

    it.skipIf(!available)('filters the binary scene snapshot', () => {
        const facade = createNativeScene();
        facade.build(path.join(resourcesDir, 'save'));
        const scene = facade.sceneSnapshot(false);
        const fileId = scene.files.id[0] as number;
        const full = facade.sceneSnapshotBinary(false);
        const filtered = facade.sceneSnapshotBinary(false, [fileId]);
        expect(Array.from(filtered.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(filtered.length).toBeGreaterThan(8);
        expect(filtered.length).toBeLessThan(full.length);
    });

    it.skipIf(!available)('returns an ARKB binary file snapshot', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const scene = facade.sceneSnapshot(false);
        const fileId = scene.files.id[0] as number;
        const bytes = facade.fileSnapshotBinary(fileId);
        expect(bytes).not.toBeNull();
        expect(bytes!.length).toBeGreaterThan(8);
        expect(Array.from(bytes!.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(bytes![4]).toBe(1);
        expect(facade.fileSnapshotBinary(999999)).toBeNull();
    });

    it.skipIf(!available)('returns a columnar snapshot with aligned columns', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        facade.inferTypes(1);

        const snapshot = facade.sceneSnapshot(false);
        expect(snapshot.version).toBe(1);
        expect(snapshot.includeSdk).toBe(false);
        expect(snapshot.files.id.length).toBe(snapshot.counts.files);
        expect(snapshot.classes.id.length).toBe(snapshot.counts.classes);
        expect(snapshot.methods.signature.length).toBe(snapshot.counts.methods);
        expect(snapshot.fields.id.length).toBe(snapshot.counts.fields);
        expect(snapshot.imports.fileId.length).toBe(snapshot.counts.imports);
        expect(snapshot.exports.fileId.length).toBe(snapshot.counts.exports);
        expect(snapshot.counts.files).toBe(facade.projectFiles().length);
    });

    it.skipIf(!available)('reports stage statistics once enabled', () => {
        const facade = createNativeScene();
        expect(facade.statisticsReport()).toBeNull();
        facade.enableStatistics(true);
        facade.build(projectDir);
        const report = facade.statisticsReport();
        expect(report).toContain('builderSdk:');
        expect(report).toContain('builderFiles:');
    });

    it.skipIf(!available)('exposes source, view tree, modules and the call graph', () => {
        const facade = createNativeScene();
        facade.build(projectDir);

        expect(facade.projectSource()).toContain('function defUseChain');
        expect(facade.fileSource('test.ts')).toContain('defUseChain');

        const snapshot = facade.sceneSnapshot(false);
        const classId = snapshot.classes.id[0] as number;
        const tree = facade.viewTree(classId);
        expect(tree).toHaveProperty('root');
        expect(tree).toHaveProperty('containsBuilderParam');
        expect(typeof facade.viewTreeDot(classId)).toBe('string');

        const stats = facade.buildByModule(projectDir);
        expect(stats.length).toBeGreaterThanOrEqual(1);
        expect(facade.modules().length).toBeGreaterThanOrEqual(1);
        expect(facade.moduleGraphDot()).toContain('digraph');

        const graph = JSON.parse(facade.callGraph('cha')) as { nodes: unknown[]; edges: unknown[] };
        expect(Array.isArray(graph.nodes)).toBe(true);
        expect(Array.isArray(graph.edges)).toBe(true);
    });

    it.skipIf(!available)('runs pointer analysis and returns the report', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        facade.inferTypes(1);
        const report = JSON.parse(facade.pointerAnalysis(null, { format: 'json', context: 'func' })) as {
            mode: string;
            nodes: number;
        };
        expect(report.mode).toBe('whole-project');
        expect(typeof report.nodes).toBe('number');
    });

    it.skipIf(!available)('returns binary call graph and PTA snapshots with the documented header', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        facade.inferTypes(1);
        const callGraphBytes = facade.callGraphSnapshotBinary('cha', true, [], false);
        expect(callGraphBytes.length).toBeGreaterThan(8);
        expect(Array.from(callGraphBytes.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(callGraphBytes[4]).toBe(1);
        const ptaBytes = facade.ptaSnapshotBinary(null, { context: 'func' }, false);
        expect(ptaBytes.length).toBeGreaterThan(8);
        expect(Array.from(ptaBytes.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(ptaBytes[4]).toBe(1);
    });

    it.skipIf(!available)('returns a binary scene snapshot with the documented header', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const bytes = facade.sceneSnapshotBinary(false);
        expect(bytes.length).toBeGreaterThan(8);
        expect(Array.from(bytes.slice(0, 4))).toEqual([65, 82, 75, 66]);
        expect(bytes[4]).toBe(1);
        const jsonSnapshot = facade.sceneSnapshot(false);
        expect(jsonSnapshot.counts.files).toBeGreaterThan(0);
    });

    it.skipIf(!available)('returns a file snapshot that partitions the scene', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        const scene = facade.sceneSnapshot(false);
        const fileId = scene.files.id[0] as number;
        const snapshot = facade.fileSnapshot(fileId);
        expect(snapshot).not.toBeNull();
        expect(snapshot!.counts.files).toBe(1);
        expect(snapshot!.files.id).toEqual([fileId]);
        for (const classId of snapshot!.classes.fileId) {
            expect(classId).toBe(fileId);
        }
        expect(facade.fileSnapshot(999999)).toBeNull();
    });

    it.skipIf(!available)('returns a CSR-consistent PTA snapshot', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        facade.inferTypes(1);
        const snapshot = facade.ptaSnapshot(null, { context: 'func' }, false);
        expect(snapshot.methods.id.length).toBe(snapshot.methods.name.length);
        expect(snapshot.locals.method.length).toBe(snapshot.locals.pts_count.length);
        expect(snapshot.points_to.offsets.length).toBe(snapshot.locals.method.length + 1);
        expect(snapshot.points_to.offsets[0]).toBe(0);
        const lastOffset = snapshot.points_to.offsets[snapshot.points_to.offsets.length - 1];
        expect(lastOffset).toBe(snapshot.points_to.nodes.length);
        const total = snapshot.locals.pts_count.reduce((sum, count) => sum + count, 0);
        expect(total).toBe(snapshot.points_to.nodes.length);
        expect(snapshot.counts.points_to).toBe(snapshot.points_to.nodes.length);
        expect(typeof snapshot.counts.processed_copy).toBe('number');
        expect(typeof snapshot.counts.processed_addr).toBe('number');
        const methodIds = new Set(snapshot.methods.id);
        for (const method of snapshot.locals.method) {
            expect(methodIds.has(method)).toBe(true);
        }
    });

    it.skipIf(!available)('reads comments and JSDoc when enabled', () => {
        const commentsProject = path.resolve(__dirname, '..', '..', '..', 'rust', 'crates', 'arkanalyzer-core', 'tests', 'fixtures', 'comments', 'project');
        const facade = createNativeScene();
        facade.setCommentOptions(true, false, true);
        facade.build(commentsProject);

        const comments = facade.classComments('Calculator');
        const classComment = comments.find(comment => comment.content.includes('Calculator accumulates values.'));
        expect(classComment).toBeDefined();
        expect(classComment!.position.firstLine).toBeGreaterThan(0);

        const jsdoc = facade.methodJsDoc('add');
        expect(jsdoc.length).toBe(1);
        expect(jsdoc[0].description).toContain('Adds a value to the total.');
        expect(jsdoc[0].params[0].name).toBe('value');
        expect(jsdoc[0].params[0].typeName).toBe('number');
        expect(jsdoc[0].returns[0].typeName).toBe('number');
        expect(facade.methodComments('add').length).toBe(1);
    });

    it.skipIf(!available)('edits and compacts the model', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        expect(facade.removeMethod(999999)).toBe(false);
        facade.compactMemory();
        expect(facade.sceneSnapshot(false).version).toBe(1);
    });
});
