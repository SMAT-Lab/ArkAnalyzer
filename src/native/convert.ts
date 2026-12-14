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

import { BlockDto, DiagnosticDto, ExportDto, ImportDto, NativeClass, NativeFile, NativeMethod, NativeNamespace, NativeScene, SignatureDto } from './binding';
import { callNative } from './errors';
import { HandleKind } from './protocol';

export interface FileSnapshot {
    id: number;
    name: string;
    path: string;
    language: number;
    isProjectFile: boolean;
    classNames: string[];
    namespaceNames: string[];
    imports: ImportDto[];
    exports: ExportDto[];
}

export interface ClassSnapshot {
    id: number;
    name: string;
    category: number;
    isDefault: boolean;
    superClassName: string;
    interfaceNames: string[];
    fieldNames: string[];
    methodNames: string[];
}

export interface MethodSnapshot {
    id: number;
    name: string;
    isStatic: boolean;
    isGenerated: boolean;
    hasBody: boolean;
    signature: SignatureDto;
    localNames: string[];
    blockCount: number;
}

export class NativeSceneFacade {
    private readonly scene: NativeScene;

    constructor(scene: NativeScene) {
        this.scene = scene;
    }

    public build(project: string, ohosSdkHome?: string): void {
        callNative(() => this.scene.buildSceneFromProjectDir(project, ohosSdkHome ?? null));
    }

    public async buildAsync(project: string, ohosSdkHome?: string): Promise<void> {
        await callNative(() => this.scene.buildSceneFromProjectDirAsync(project, ohosSdkHome ?? null));
    }

    public inferTypes(times: number = 1): void {
        callNative(() => this.scene.inferTypes(times));
    }

    public fileCount(): number {
        return this.scene.fileCount;
    }

    public projectFiles(): FileSnapshot[] {
        return callNative(() => this.scene.getFiles().map(file => this.snapshotFile(file)));
    }

    public classSnapshot(name: string): ClassSnapshot | null {
        const cls = callNative(() => this.scene.getClassWithName(name));
        return cls === null ? null : this.snapshotClass(cls);
    }

    public methodSnapshot(name: string): MethodSnapshot | null {
        const method = callNative(() => this.scene.getMethodWithName(name));
        return method === null ? null : this.snapshotMethod(method);
    }

    public fileIr(name: string): string | null {
        const file = callNative(() => this.scene.getFileByName(name));
        if (file === null) {
            return null;
        }
        return callNative(() => this.scene.dumpFileToIr(file.id));
    }

    public diagnostics(): DiagnosticDto[] {
        return callNative(() => this.scene.takeDiagnostics());
    }

    public clear(): void {
        callNative(() => this.scene.clear());
    }

    public file(name: string): NativeFile | null {
        return callNative(() => this.scene.getFileByName(name));
    }

    public classHandle(name: string): NativeClass | null {
        return callNative(() => this.scene.getClassWithName(name));
    }

    public static fileKind(): HandleKind {
        return HandleKind.FILE;
    }

    private snapshotFile(file: NativeFile): FileSnapshot {
        const classes = file.getClassesDirectly();
        const namespaces = file.getNamespaces();
        return {
            id: file.id,
            name: file.name,
            path: file.path,
            language: file.language,
            isProjectFile: file.isProjectFile(),
            classNames: classes.map(cls => cls.name),
            namespaceNames: namespaces.map((ns: NativeNamespace) => ns.name),
            imports: file.getImports(),
            exports: file.getExports(),
        };
    }

    private snapshotClass(cls: NativeClass): ClassSnapshot {
        return {
            id: cls.id,
            name: cls.name,
            category: cls.getCategory(),
            isDefault: cls.isDefaultArkClass(),
            superClassName: cls.getSuperClassName(),
            interfaceNames: cls.getImplementedInterfaceNames(),
            fieldNames: cls.getFields().map(field => field.name),
            methodNames: cls.getMethods().map(method => method.name),
        };
    }

    private snapshotMethod(method: NativeMethod): MethodSnapshot {
        const cfg = method.getCfg();
        const blocks: BlockDto[] = cfg === null ? [] : cfg.getBlockSummaries();
        return {
            id: method.id,
            name: method.name,
            isStatic: method.isStatic(),
            isGenerated: method.isGenerated(),
            hasBody: method.hasBody(),
            signature: method.getSignature(),
            localNames: method.getLocalDtos().map(local => local.text),
            blockCount: blocks.length,
        };
    }
}
