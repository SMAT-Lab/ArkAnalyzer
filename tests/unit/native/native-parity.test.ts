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
import { createNativeScene, loadNativeAddon, NativeLoadError } from '../../../src/native';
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
            delete process.env[LEGACY_TS_ENV];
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


function expectSnapshotParity(projectDirPath: string): void {
    const tsScene = buildTsScene(projectDirPath);

    const tsFiles: string[] = [];
    const tsClasses: string[] = [];
    const tsMethods: string[] = [];
    const tsFields: string[] = [];
    const tsByFile = new Map<string, { classes: string[]; methods: string[]; fields: string[] }>();
    for (const file of tsScene.getFiles()) {
        const fileName = file.getName();
        tsFiles.push(fileName);
        const fileEntry = { classes: [] as string[], methods: [] as string[], fields: [] as string[] };
        tsByFile.set(fileName, fileEntry);
        for (const cls of file.getClasses()) {
            const classKey = `${fileName}::${cls.getName()}`;
            tsClasses.push(classKey);
            fileEntry.classes.push(classKey);
            for (const method of cls.getMethods(true)) {
                const methodKey = `${classKey}::${method.getName()}`;
                tsMethods.push(methodKey);
                fileEntry.methods.push(methodKey);
            }
            for (const field of cls.getFields()) {
                const fieldKey = `${classKey}::${field.getName()}`;
                tsFields.push(fieldKey);
                fileEntry.fields.push(fieldKey);
            }
        }
    }

    expect(tsFiles.length).toBeGreaterThan(0);
    expect(tsClasses.length).toBeGreaterThan(0);
    expect(tsMethods.length).toBeGreaterThan(0);

    const facade = createNativeScene();
    facade.build(projectDirPath);
    facade.inferTypes(1);
    const snapshot = facade.sceneSnapshot(false);
    const fileNames = new Map<number, string>();
    (snapshot.files.id as number[]).forEach((id, index) => fileNames.set(id, snapshot.files.name[index] as string));
    const classNames = new Map<number, string>();
    (snapshot.classes.id as number[]).forEach((id, index) => {
        classNames.set(id, `${fileNames.get(snapshot.classes.fileId[index] as number)}::${snapshot.classes.name[index]}`);
    });
    const nativeClasses = (snapshot.classes.id as number[]).map(id => classNames.get(id)!);
    const nativeMethods = (snapshot.methods.id as number[]).map((_, index) =>
        `${classNames.get(snapshot.methods.classId[index] as number)}::${snapshot.methods.name[index]}`
    );
    const nativeFields = (snapshot.fields.id as number[]).map((_, index) =>
        `${classNames.get(snapshot.fields.classId[index] as number)}::${snapshot.fields.name[index]}`
    );

    expect([...(snapshot.files.name as string[])].sort()).toEqual([...tsFiles].sort());
    expect(nativeClasses.sort()).toEqual([...tsClasses].sort());
    expect(nativeMethods.sort()).toEqual([...tsMethods].sort());
    expect(nativeFields.sort()).toEqual([...tsFields].sort());

    for (let index = 0; index < (snapshot.files.id as number[]).length; index++) {
        const fileId = (snapshot.files.id as number[])[index];
        const fileName = snapshot.files.name[index] as string;
        const expected = tsByFile.get(fileName);
        if (expected === undefined) {
            continue;
        }
        const fileSnapshot = facade.fileSnapshot(fileId);
        expect(fileSnapshot).not.toBeNull();
        expect(fileSnapshot!.files.id).toEqual([fileId]);
        expect(fileSnapshot!.counts.files).toBe(1);
        const fileFileNames = new Map<number, string>([[fileId, fileName]]);
        const fileClassNames = new Map<number, string>();
        (fileSnapshot!.classes.id as number[]).forEach((id, classIndex) => {
            fileClassNames.set(id, `${fileFileNames.get(fileSnapshot!.classes.fileId[classIndex] as number)}::${fileSnapshot!.classes.name[classIndex]}`);
        });
        const fileClasses = (fileSnapshot!.classes.id as number[]).map(id => fileClassNames.get(id)!).sort();
        const fileMethods = (fileSnapshot!.methods.id as number[]).map((_, methodIndex) =>
            `${fileClassNames.get(fileSnapshot!.methods.classId[methodIndex] as number)}::${fileSnapshot!.methods.name[methodIndex]}`
        ).sort();
        expect(fileClasses).toEqual([...expected.classes].sort());
        expect(fileMethods).toEqual([...expected.methods].sort());
        if (expected.fields.length > 0) {
            const fileFields = (fileSnapshot!.fields.id as number[]).map((_, fieldIndex) =>
                `${fileClassNames.get(fileSnapshot!.fields.classId[fieldIndex] as number)}::${fileSnapshot!.fields.name[fieldIndex]}`
            ).sort();
            expect(fileFields).toEqual([...expected.fields].sort());
        }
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
