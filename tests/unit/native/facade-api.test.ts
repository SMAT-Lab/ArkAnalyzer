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
import { loadNativeAddon, NativeAddon, NativeLoadError, NativeMethod, NativeScene } from '../../../src/native';

const resourcesDir = path.resolve(__dirname, '..', '..', 'resources');
const projectDir = path.join(resourcesDir, 'defUseChain');
const arkUiProjectDir = path.join(resourcesDir, 'scene');
const namespaceProjectDir = path.join(resourcesDir, 'nsAnonObject');

function nativeAddon(): NativeAddon | undefined {
    try {
        return loadNativeAddon();
    } catch (error) {
        if (error instanceof NativeLoadError) {
            return undefined;
        }
        throw error;
    }
}

function buildScene(addon: NativeAddon, project: string): NativeScene {
    const scene = new addon.NativeScene();
    scene.buildSceneFromProjectDir(project, null);
    scene.inferTypes(1);
    return scene;
}

describe('native facade: scene level queries', () => {
    const addon = nativeAddon();

    it.skipIf(addon === undefined)('reports the ABI version and rejects a mismatched one', () => {
        expect(addon!.nativeApiVersion()).toBe(1);
        expect(() => addon!.assertNativeApiVersion(1)).not.toThrow();
        expect(() => addon!.assertNativeApiVersion(999)).toThrowError(/ARK_E_/);
    });

    it.skipIf(addon === undefined)('enumerates project and sdk files separately', () => {
        const scene = buildScene(addon!, projectDir);
        const projectFiles = scene.projectFileNames();
        expect(projectFiles.length).toBeGreaterThan(0);
        expect(scene.fileCount).toBeGreaterThanOrEqual(projectFiles.length);
        expect(projectFiles.every((name: string) => !name.includes('/sdk/'))).toBe(true);
        const first = scene.getFileByName(projectFiles[0]);
        expect(first).not.toBeNull();
        expect(first!.isProjectFile()).toBe(true);
        expect(scene.getFileById(first!.id)!.name).toBe(first!.name);
        expect(scene.getFileByPath(first!.path)!.id).toBe(first!.id);
        expect(scene.getFileByName('missing/NotThere.ts')).toBeNull();
    });

    it.skipIf(addon === undefined)('exposes source code and the line table of a project file', () => {
        const scene = buildScene(addon!, projectDir);
        const file = scene.getFiles()[0];
        const code = file.getCode();
        const lineStarts = file.getLineStarts();
        expect(typeof code).toBe('string');
        expect(code.length).toBeGreaterThan(0);
        expect(lineStarts.length).toBeGreaterThan(0);
        expect(lineStarts[0]).toBe(0);
        for (let index = 1; index < lineStarts.length; index++) {
            expect(lineStarts[index]).toBeGreaterThan(lineStarts[index - 1]);
        }
    });

    it.skipIf(addon === undefined)('reports no diagnostics for a clean project', () => {
        const scene = buildScene(addon!, projectDir);
        expect(scene.takeDiagnostics()).toEqual([]);
        expect(scene.takeDiagnostics()).toEqual([]);
    });

    it.skipIf(addon === undefined)('builds asynchronously with the same result as the sync entry', async () => {
        const scene = new addon!.NativeScene();
        await scene.buildSceneFromProjectDirAsync(arkUiProjectDir, null);
        const asyncNames = scene.projectFileNames();
        const syncScene = buildScene(addon!, arkUiProjectDir);
        expect(asyncNames).toEqual(syncScene.projectFileNames());
        scene.inferTypes(1);
        expect(scene.dumpProjectText().length).toBeGreaterThan(0);
    });
});

describe('native facade: model navigation', () => {
    const addon = nativeAddon();

    it.skipIf(addon === undefined)('walks from file to class to method to body and cfg', () => {
        const scene = buildScene(addon!, projectDir);
        const file = scene.getFiles()[0];
        const classes = file.getClasses();
        expect(classes.length).toBeGreaterThan(0);
        const defaultClass = file.getDefaultClass();
        expect(defaultClass).not.toBeNull();
        expect(defaultClass!.isDefaultArkClass()).toBe(true);
        expect(file.getClassWithName(defaultClass!.name)).not.toBeNull();

        let method: NativeMethod | null = null;
        for (const cls of classes) {
            const candidate = cls.getMethods().find(item => item.hasBody());
            if (candidate !== undefined) {
                method = candidate;
                break;
            }
        }
        expect(method).not.toBeNull();
        if (method === null) {
            throw new Error('expected at least one method with a body');
        }
        const signature = method.getSignature();
        expect(signature.name).toBe(method.name);
        expect(typeof method.getSignatureText()).toBe('string');
        expect(Array.isArray(method.getParameters())).toBe(true);
        expect(method.getReturnType().text.length).toBeGreaterThan(0);
        expect(method.getPosition().firstLine).toBeGreaterThanOrEqual(0);

        const body = method.getBody();
        expect(body).not.toBeNull();
        if (body === null) {
            throw new Error('expected a method body');
        }
        expect(body.getLocalNames().length).toBe(body.getLocals().length);
        expect(Array.isArray(body.getUsedGlobals())).toBe(true);

        const cfg = method.getCfg();
        expect(cfg).not.toBeNull();
        if (cfg === null) {
            throw new Error('expected a method cfg');
        }
        const blocks = cfg.getBlocks();
        expect(blocks.length).toBeGreaterThan(0);
        expect(cfg.getBlockSummaries().length).toBe(blocks.length);
        expect(cfg.getStartingBlock()).not.toBeNull();
        const stmts = cfg.getStmts();
        expect(stmts.length).toBeGreaterThan(0);
        for (const block of blocks) {
            expect(Array.isArray(block.getPredecessors())).toBe(true);
            expect(Array.isArray(block.getSuccessors())).toBe(true);
        }
    });

    it.skipIf(addon === undefined)('describes statements and values', () => {
        const scene = buildScene(addon!, projectDir);
        const stmt = scene
            .getFiles()
            .flatMap(file => file.getClasses())
            .flatMap(cls => cls.getMethods())
            .filter(method => method.hasBody())
            .flatMap(method => method.getCfg()!.getStmts())[0];
        expect(stmt).toBeDefined();
        expect(typeof stmt.kind).toBe('string');
        expect(typeof stmt.getText()).toBe('string');
        expect(stmt.getText().length).toBeGreaterThan(0);
        const values = stmt.getValues();
        expect(Array.isArray(values)).toBe(true);
        for (const value of values) {
            expect(typeof value.getText()).toBe('string');
            expect(value.isLocal() || value.isConstant() || typeof value.kind === 'string').toBe(true);
            expect(typeof value.getTypeText()).toBe('string');
        }
    });

    it.skipIf(addon === undefined)('describes classes, fields and declared signatures', () => {
        const scene = buildScene(addon!, arkUiProjectDir);
        const allClasses = scene.getClasses();
        expect(allClasses.length).toBeGreaterThan(0);
        const klass = allClasses.find(item => item.getFields().length > 0) ?? allClasses[0];
        expect(typeof klass.getSignatureText()).toBe('string');
        expect(klass.getSignatureText().length).toBeGreaterThan(0);
        expect(typeof klass.getCategory()).toBe('number');
        expect(Array.isArray(klass.getImplementedInterfaceNames())).toBe(true);
        expect(typeof klass.getSuperClassName()).toBe('string');
        for (const field of klass.getFields()) {
            expect(typeof field.name).toBe('string');
            expect(typeof field.getType().text).toBe('string');
            expect(typeof field.isStatic()).toBe('boolean');
            expect(field.getSignatureText().length).toBeGreaterThan(0);
        }
        const withDeclare = allClasses
            .flatMap(item => item.getMethods())
            .find(method => method.getDeclareSignatures().length > 0);
        if (withDeclare !== undefined) {
            for (const declared of withDeclare.getDeclareSignatures()) {
                expect(typeof declared.text).toBe('string');
            }
        }
    });

    it.skipIf(addon === undefined)('exposes namespaces with their classes and exports', () => {
        const scene = buildScene(addon!, namespaceProjectDir);
        const namespaces = scene.getNamespaces();
        expect(namespaces.length).toBeGreaterThan(0);
        for (const namespace of namespaces) {
            expect(typeof namespace.name).toBe('string');
            expect(typeof namespace.getSignatureText()).toBe('string');
            expect(Array.isArray(namespace.getClasses())).toBe(true);
            expect(Array.isArray(namespace.getNamespaces())).toBe(true);
            expect(Array.isArray(namespace.getExports())).toBe(true);
        }
        const [first] = namespaces;
        expect(scene.getNamespaceWithName(first.name)).not.toBeNull();
        const fileWithNamespace = scene.getFiles().find(file => file.getNamespaces().length > 0);
        if (fileWithNamespace !== undefined) {
            expect(fileWithNamespace.getNamespaceWithName(first.name)).not.toBeNull();
        }
    });

    it.skipIf(addon === undefined)('resolves types by id and through value objects', () => {
        const scene = buildScene(addon!, projectDir);
        const file = scene.getFiles()[0];
        const dto = scene.getType(0);
        expect(dto.kind.length).toBeGreaterThan(0);
        expect(typeof dto.text).toBe('string');
        const values = file
            .getClasses()
            .flatMap(cls => cls.getMethods())
            .filter(method => method.hasBody())
            .flatMap(method => method.getLocals());
        expect(values.length).toBeGreaterThan(0);
        for (const value of values.slice(0, 20)) {
            const typeDto = value.getType();
            expect(typeof typeDto.text).toBe('string');
            expect(value.getClassName()).toBeDefined();
        }
    });

    it.skipIf(addon === undefined)('clears the scene state', () => {
        const scene = buildScene(addon!, projectDir);
        expect(scene.fileCount).toBeGreaterThan(0);
        scene.clear();
        expect(scene.projectFileNames()).toEqual([]);
        expect(scene.getFiles()).toEqual([]);
        expect(() => scene.getFileById(0)).not.toThrow();
    });
});
