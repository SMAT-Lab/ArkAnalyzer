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

import { existsSync, mkdtempSync, readFileSync, rmSync } from 'fs';
import { tmpdir } from 'os';
import * as path from 'path';
import { describe, expect, it } from 'vitest';
import { buildSceneConfigFromProject, Scene } from '../../../src';
import { ScenePrinter } from '../../../src/save/PrinterBuilder';
import { createNativeScene, loadNativeAddon, NativeLoadError, NativeSceneFacade, SceneSnapshot } from '../../../src/native';
import { LEGACY_TS_ENV } from '../../../src/native/protocol';

function buildTsScene(projectDirPath: string): Scene {
    const saved = process.env[LEGACY_TS_ENV];
    process.env[LEGACY_TS_ENV] = '1';
    try {
        const config = buildSceneConfigFromProject(projectDirPath, undefined);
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

const resourcesDir = path.resolve(__dirname, '..', '..', 'resources');
const projectDir = path.join(resourcesDir, 'defUseChain');
const arkUiProjectDir = path.join(resourcesDir, 'scene');

interface NativeFileLike {
    id: number;
    name: string;
    getClassesDirectly(): Array<{ name: string }>;
}

describe('native parity', () => {
    it.skipIf(!nativeAvailable())('matches the TypeScript model entity-for-entity in the columnar snapshot', () => {
        for (const project of [projectDir, arkUiProjectDir]) {
            expectSnapshotParity(project);
        }
    });

    it.skipIf(!nativeAvailable())('builds the same CHA node signature set for plain and ArkUI projects', () => {
        for (const project of [projectDir, arkUiProjectDir]) {
            const parity = buildChaParity(project);
            expect([...parity.tsNodes].sort()).toEqual([...parity.nativeNodes].sort());
        }
    });

    it.skipIf(!nativeAvailable())('builds the same CHA edge set for a plain project', () => {
        const parity = buildChaParity(projectDir);
        expect([...parity.tsEdges].sort()).toEqual([...parity.nativeEdges].sort());
    });

    it.skipIf(!nativeAvailable())('returns identical text IR for a plain project and an ArkUI struct project', () => {
        for (const project of [projectDir, arkUiProjectDir]) {
            compareTextIr(project);
        }
    });

    it('surfaces a stable error code when the addon is missing', () => {
        let addon;
        try {
            addon = loadNativeAddon();
        } catch (error) {
            expect(error).toBeInstanceOf(NativeLoadError);
            expect((error as NativeLoadError).code).toMatch(/^ARK_E_/);
            return;
        }
        expect(addon.nativeApiVersion()).toBe(1);
    });
});

function compareTextIr(projectDirPath: string): void {
    const tsScene = buildTsScene(projectDirPath);

    const outputDir = mkdtempSync(path.join(tmpdir(), 'ark-native-ir-'));
    new ScenePrinter(tsScene, outputDir).dumpToIR();

    const addon = loadNativeAddon();
    const nativeScene = new addon.NativeScene();
    nativeScene.buildSceneFromProjectDir(projectDirPath, null);
    nativeScene.inferTypes(1);

    const files = nativeScene.getFiles() as NativeFileLike[];
    expect(files.length).toBeGreaterThan(0);
    let compared = 0;
    for (const file of files) {
        const tsIrPath = path.join(outputDir, `${file.name}.ir`);
        if (!existsSync(tsIrPath)) {
            continue;
        }
        compared++;
        expect(nativeScene.dumpFileToIr(file.id)).toBe(readFileSync(tsIrPath, 'utf-8'));
    }
    expect(compared).toBeGreaterThan(0);
    rmSync(outputDir, { recursive: true, force: true });
}

interface SceneEntities {
    files: string[];
    classes: string[];
    methods: string[];
    fields: string[];
}

interface FileEntities {
    classes: string[];
    methods: string[];
    fields: string[];
}

interface TsSceneEntities extends SceneEntities {
    byFile: Map<string, FileEntities>;
}

function column<T>(columns: Record<string, unknown[]>, name: string): T[] {
    return columns[name] as T[];
}

function collectTsEntities(scene: Scene): TsSceneEntities {
    const entities: TsSceneEntities = {
        files: [],
        classes: [],
        methods: [],
        fields: [],
        byFile: new Map<string, FileEntities>(),
    };
    for (const file of scene.getFiles()) {
        const fileName = file.getName();
        const fileEntities: FileEntities = { classes: [], methods: [], fields: [] };
        entities.files.push(fileName);
        entities.byFile.set(fileName, fileEntities);
        for (const cls of file.getClasses()) {
            const classKey = `${fileName}::${cls.getName()}`;
            const methodKeys = cls.getMethods(true).map(method => `${classKey}::${method.getName()}`);
            const fieldKeys = cls.getFields().map(field => `${classKey}::${field.getName()}`);
            entities.classes.push(classKey);
            entities.methods.push(...methodKeys);
            entities.fields.push(...fieldKeys);
            fileEntities.classes.push(classKey);
            fileEntities.methods.push(...methodKeys);
            fileEntities.fields.push(...fieldKeys);
        }
    }
    expect(entities.files.length).toBeGreaterThan(0);
    expect(entities.classes.length).toBeGreaterThan(0);
    expect(entities.methods.length).toBeGreaterThan(0);
    return entities;
}

function nativeSceneEntities(snapshot: SceneSnapshot): SceneEntities {
    const fileNames = new Map<number, string>();
    const fileIds = column<number>(snapshot.files, 'id');
    const fileNamesInOrder = column<string>(snapshot.files, 'name');
    fileIds.forEach((id, index) => fileNames.set(id, fileNamesInOrder[index]));
    const classNames = new Map<number, string>();
    const classIds = column<number>(snapshot.classes, 'id');
    classIds.forEach((id, index) => {
        const declaringFile = column<number>(snapshot.classes, 'fileId')[index];
        classNames.set(id, `${fileNames.get(declaringFile)}::${column<string>(snapshot.classes, 'name')[index]}`);
    });
    return {
        files: fileNamesInOrder,
        classes: classIds.map(id => classNames.get(id)!),
        methods: nativeMemberKeys(classNames, snapshot.methods),
        fields: nativeMemberKeys(classNames, snapshot.fields),
    };
}

function nativeMemberKeys(classNames: Map<number, string>, columns: Record<string, unknown[]>): string[] {
    const ids = column<number>(columns, 'id');
    const classIds = column<number>(columns, 'classId');
    const names = column<string>(columns, 'name');
    return ids.map((_, index) => `${classNames.get(classIds[index])}::${names[index]}`);
}

function expectSnapshotParity(projectDirPath: string): void {
    const tsEntities = collectTsEntities(buildTsScene(projectDirPath));
    const facade = createNativeScene();
    facade.build(projectDirPath);
    facade.inferTypes(1);
    const snapshot = facade.sceneSnapshot(false);
    const nativeEntities = nativeSceneEntities(snapshot);
    expect([...nativeEntities.files].sort()).toEqual([...tsEntities.files].sort());
    expect(nativeEntities.classes.sort()).toEqual([...tsEntities.classes].sort());
    expect(nativeEntities.methods.sort()).toEqual([...tsEntities.methods].sort());
    expect(nativeEntities.fields.sort()).toEqual([...tsEntities.fields].sort());
    expectFileSnapshotsParity(facade, snapshot, tsEntities);
}

function expectFileSnapshotsParity(facade: NativeSceneFacade, snapshot: SceneSnapshot, tsEntities: TsSceneEntities): void {
    const fileIds = column<number>(snapshot.files, 'id');
    const fileNames = column<string>(snapshot.files, 'name');
    for (let index = 0; index < fileIds.length; index++) {
        const expected = tsEntities.byFile.get(fileNames[index]);
        if (expected !== undefined) {
            expectFileSnapshotParity(facade, fileIds[index], fileNames[index], expected);
        }
    }
}

function expectFileSnapshotParity(facade: NativeSceneFacade, fileId: number, fileName: string, expected: FileEntities): void {
    const fileSnapshot = facade.fileSnapshot(fileId);
    expect(fileSnapshot).not.toBeNull();
    if (fileSnapshot === null) {
        return;
    }
    expect(fileSnapshot.files.id).toEqual([fileId]);
    expect(fileSnapshot.counts.files).toBe(1);
    const fileNames = new Map<number, string>([[fileId, fileName]]);
    const classNames = new Map<number, string>();
    const classIds = column<number>(fileSnapshot.classes, 'id');
    classIds.forEach((id, index) => {
        const declaringFile = column<number>(fileSnapshot.classes, 'fileId')[index];
        classNames.set(id, `${fileNames.get(declaringFile)}::${column<string>(fileSnapshot.classes, 'name')[index]}`);
    });
    const fileClasses = classIds.map(id => classNames.get(id)!).sort();
    const fileMethods = nativeMemberKeys(classNames, fileSnapshot.methods).sort();
    expect(fileClasses).toEqual([...expected.classes].sort());
    expect(fileMethods).toEqual([...expected.methods].sort());
    if (expected.fields.length > 0) {
        const fileFields = nativeMemberKeys(classNames, fileSnapshot.fields).sort();
        expect(fileFields).toEqual([...expected.fields].sort());
    }
}


interface CGNodeLike {
    getID(): number;
    getMethod(): { toString(): string };
    isSdkMethod(): boolean;
}


interface ChaParity {
    tsNodes: Set<string>;
    tsEdges: Set<string>;
    nativeNodes: Set<string>;
    nativeEdges: Set<string>;
}

function buildChaParity(projectDirPath: string): ChaParity {
    const tsScene = buildTsScene(projectDirPath);
    const entries = tsScene
        .getFiles()
        .flatMap(file => file.getClasses())
        .flatMap(cls => cls.getMethods(true))
        .map(method => method.getSignature());
    const callGraph = tsScene.makeCallGraphCHA(entries);
    const tsSignatures = new Map<number, string>();
    for (const node of callGraph.getNodesIter() as Iterable<CGNodeLike>) {
        tsSignatures.set(node.getID(), node.getMethod().toString());
    }
    const tsNodes = new Set<string>();
    for (const node of callGraph.getNodesIter() as Iterable<CGNodeLike>) {
        const signature = node.getMethod().toString();
        if (!node.isSdkMethod() && !signature.includes('%unk')) {
            tsNodes.add(signature);
        }
    }
    const tsEdges = new Set<string>();
    for (const edge of callGraph.getCallEdges()) {
        const src = tsSignatures.get(edge.getSrcID());
        const dst = tsSignatures.get(edge.getDstID());
        if (src !== undefined && dst !== undefined && tsNodes.has(src) && tsNodes.has(dst)) {
            tsEdges.add(`${src} -> ${dst}`);
        }
    }

    const facade = createNativeScene();
    facade.build(projectDirPath);
    facade.inferTypes(1);
    const snapshot = facade.callGraphSnapshot('cha', true, [], false);
    const nativeSignatures = new Map<number, string>();
    (snapshot.nodes.id as number[]).forEach((id, index) => nativeSignatures.set(id, snapshot.nodes.signature[index] as string));
    const nativeNodes = new Set<string>((snapshot.nodes.signature as string[]).filter(signature => !signature.includes('%unk')));
    const nativeEdges = new Set<string>();
    (snapshot.edges.caller as number[]).forEach((caller, index) => {
        const src = nativeSignatures.get(caller);
        const dst = nativeSignatures.get(snapshot.edges.callee[index] as number);
        if (src !== undefined && dst !== undefined && nativeNodes.has(src) && nativeNodes.has(dst)) {
            nativeEdges.add(`${src} -> ${dst}`);
        }
    });
    return { tsNodes, tsEdges, nativeNodes, nativeEdges };
}
