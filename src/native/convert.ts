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

import {
    BlockDto,
    CommentDto,
    DiagnosticDto,
    ExportDto,
    ImportDto,
    IrReleaseStatsDto,
    JsDocDto,
    MemoryUsageDto,
    ModuleBuildStatsDto,
    ModuleDto,
    NativeClass,
    NativeFile,
    NativeMethod,
    NativeNamespace,
    NativeScene,
    SceneBuildReportDto,
    SignatureDto,
} from './binding';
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

export interface SceneSnapshot {
    version: number;
    includeSdk: boolean;
    counts: { files: number; classes: number; methods: number; fields: number; imports: number; exports: number };
    files: Record<string, unknown[]>;
    classes: Record<string, unknown[]>;
    methods: Record<string, unknown[]>;
    fields: Record<string, unknown[]>;
    imports: Record<string, unknown[]>;
    exports: Record<string, unknown[]>;
}

export interface CallGraphSnapshot {
    nodes: { id: number[]; signature: string[]; kind: string[]; is_sdk: boolean[]; name: string[]; class: string[]; file: string[]; is_project: boolean[] };
    edges: { caller: number[]; callee: number[]; stmt: number[]; kind: string[] };
    counts: { nodes: number; edges: number; entries: number; sdk_nodes: number; project_nodes: number };
}

export interface PtaSnapshot {
    methods: { id: number[]; name: string[]; class: string[]; file: string[]; is_project: boolean[] };
    locals: { method: number[]; name: string[]; id: number[]; pts_count: number[] };
    points_to: { offsets: number[]; nodes: number[] };
    counts: {
        methods: number;
        locals: number;
        points_to: number;
        pag_nodes: number;
        pag_edges: number;
        iterations: number;
        processed_addr: number;
        processed_copy: number;
        processed_this: number;
        processed_load: number;
        processed_write: number;
    };
}

export interface ViewTreeSnapshot {
    root: unknown;
    stateValues: Record<string, string[]>;
    containsBuilderParam: boolean;
}

export interface PointerAnalysisOptions {
    k?: number;
    context?: 'callsite' | 'obj' | 'func';
    format?: 'json' | 'text';
    outputDirectory?: string;
}

/** Options forwarded to `buildSceneStreaming` as JSON (same names as the native DTO fields). */
export interface StreamingBuildOptions {
    /** Dispose each module's files/IR after it has been reported (default false). */
    disposeModules?: boolean;
    /** RSS-increment budget in bytes; absent means no budget. */
    memoryBudgetBytes?: number;
    /** Fraction of the budget at which oldest modules are evicted (default 0.8). */
    evictAt?: number;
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

    public setCommentOptions(leading: boolean = true, trailing: boolean = false, jsdoc: boolean = true): void {
        callNative(() => this.scene.setCommentOptions(leading, trailing, jsdoc));
    }

    public classComments(name: string): CommentDto[] {
        const handle = this.classHandle(name);
        return handle === null ? [] : callNative(() => handle.getComments());
    }

    public methodComments(name: string): CommentDto[] {
        const handle = this.scene.getMethodWithName(name);
        return handle === null ? [] : callNative(() => handle.getComments());
    }

    public methodJsDoc(name: string): JsDocDto[] {
        const handle = this.scene.getMethodWithName(name);
        return handle === null ? [] : callNative(() => handle.getJsDoc());
    }

    public enableStatistics(enabled: boolean = true): void {
        callNative(() => this.scene.setStatisticsEnabled(enabled));
    }

    public statisticsReport(): string | null {
        return callNative(() => this.scene.getStatisticsReport());
    }

    public sceneSnapshot(includeSdk: boolean = false, fileIds?: number[], classIds?: number[]): SceneSnapshot {
        return JSON.parse(callNative(() => this.scene.getSceneSnapshot(includeSdk, fileIds ?? null, classIds ?? null))) as SceneSnapshot;
    }

    public sceneSnapshotDelta(includeSdk: boolean = false, knownFileIds?: number[], knownClassIds?: number[]): SceneSnapshot {
        return JSON.parse(callNative(() => this.scene.getSceneSnapshotDelta(includeSdk, knownFileIds ?? null, knownClassIds ?? null))) as SceneSnapshot;
    }

    public sceneSnapshotDeltaBinary(includeSdk: boolean = false, knownFileIds?: number[], knownClassIds?: number[]): Uint8Array {
        return callNative(() => this.scene.getSceneSnapshotDeltaBinary(includeSdk, knownFileIds ?? null, knownClassIds ?? null));
    }

    public sceneSnapshotBinary(includeSdk: boolean = false, fileIds?: number[], classIds?: number[]): Uint8Array {
        return callNative(() => this.scene.getSceneSnapshotBinary(includeSdk, fileIds ?? null, classIds ?? null));
    }

    public namespaceSceneSnapshot(namespaceId: number): SceneSnapshot | null {
        const raw = callNative(() => this.scene.getNamespaceSnapshot(namespaceId));
        return raw === null ? null : (JSON.parse(raw) as SceneSnapshot);
    }

    public namespaceSceneSnapshotBinary(namespaceId: number): Uint8Array | null {
        return callNative(() => this.scene.getNamespaceSnapshotBinary(namespaceId));
    }

    public methodSceneSnapshot(methodId: number): SceneSnapshot | null {
        const raw = callNative(() => this.scene.getMethodSnapshot(methodId));
        return raw === null ? null : (JSON.parse(raw) as SceneSnapshot);
    }

    public methodSceneSnapshotBinary(methodId: number): Uint8Array | null {
        return callNative(() => this.scene.getMethodSnapshotBinary(methodId));
    }

    public classSceneSnapshotBinary(classId: number): Uint8Array | null {
        return callNative(() => this.scene.getClassSnapshotBinary(classId));
    }

    public classSceneSnapshot(classId: number): SceneSnapshot | null {
        const raw = callNative(() => this.scene.getClassSnapshot(classId));
        return raw === null ? null : (JSON.parse(raw) as SceneSnapshot);
    }

    public moduleSnapshotBinary(moduleId: number, includeSdk: boolean = false): Uint8Array | null {
        return callNative(() => this.scene.getModuleSnapshotBinary(moduleId, includeSdk));
    }

    public moduleSnapshot(moduleId: number, includeSdk: boolean = false): SceneSnapshot | null {
        const raw = callNative(() => this.scene.getModuleSnapshot(moduleId, includeSdk));
        return raw === null ? null : (JSON.parse(raw) as SceneSnapshot);
    }

    public fileSnapshotBinary(fileId: number): Uint8Array | null {
        return callNative(() => this.scene.getFileSnapshotBinary(fileId));
    }

    public fileJson(fileId: number): string | null {
        return callNative(() => this.scene.getFileJson(fileId));
    }

    public fileSnapshot(fileId: number): SceneSnapshot | null {
        const raw = callNative(() => this.scene.getFileSnapshot(fileId));
        return raw === null ? null : (JSON.parse(raw) as SceneSnapshot);
    }

    public viewTree(classId: number): ViewTreeSnapshot {
        return JSON.parse(callNative(() => this.scene.buildViewTree(classId))) as ViewTreeSnapshot;
    }

    public viewTreeDot(classId: number): string {
        return callNative(() => this.scene.dumpViewTreeDot(classId));
    }

    public projectSource(): string {
        return callNative(() => this.scene.dumpProjectSource());
    }

    public fileSource(name: string): string | null {
        const file = callNative(() => this.scene.getFileByName(name));
        return file === null ? null : callNative(() => this.scene.dumpFileToSource(file.id));
    }

    public modules(): ModuleDto[] {
        return callNative(() => this.scene.getModules());
    }

    public moduleGraphDot(): string {
        return callNative(() => this.scene.dumpModuleDepGraphDot());
    }

    public buildByModule(project: string, ohosSdkHome?: string, disposeModules: boolean = false): ModuleBuildStatsDto[] {
        return callNative(() => this.scene.buildSceneByModule(project, ohosSdkHome ?? null, disposeModules));
    }

    public disposeModule(moduleId: number): number {
        return callNative(() => this.scene.disposeModule(moduleId));
    }

    public disposeAllModules(): number {
        return callNative(() => this.scene.disposeAllModules());
    }

    public memoryUsage(): MemoryUsageDto {
        return callNative(() => this.scene.getMemoryUsage());
    }

    public buildStreaming(project: string, ohosSdkHome?: string, options: StreamingBuildOptions = {}): SceneBuildReportDto {
        const payload: Record<string, unknown> = {};
        if (options.disposeModules !== undefined) {
            payload.disposeModules = options.disposeModules;
        }
        if (options.memoryBudgetBytes !== undefined) {
            payload.memoryBudgetBytes = options.memoryBudgetBytes;
        }
        if (options.evictAt !== undefined) {
            payload.evictAt = options.evictAt;
        }
        const optionsJson = Object.keys(payload).length === 0 ? null : JSON.stringify(payload);
        return callNative(() => this.scene.buildSceneStreaming(project, ohosSdkHome ?? null, optionsJson));
    }

    public releaseModuleIr(moduleId: number): IrReleaseStatsDto {
        return callNative(() => this.scene.releaseModuleIr(moduleId));
    }

    public archivedClasses(): ClassSnapshot[] {
        return callNative(() => this.scene.getArchivedClasses().map(cls => this.snapshotClass(cls)));
    }

    public callGraph(algorithm: 'cha' | 'rta' = 'rta', wholeProject: boolean = true, entries: number[] = []): string {
        return callNative(() => this.scene.buildCallGraph(algorithm, wholeProject, entries));
    }

    public callGraphDot(algorithm: 'cha' | 'rta' = 'rta', wholeProject: boolean = true, entries: number[] = []): string {
        return callNative(() => this.scene.buildCallGraphDot(algorithm, wholeProject, entries));
    }

    public callGraphSnapshot(
        algorithm: 'cha' | 'rta' = 'rta',
        wholeProject: boolean = true,
        entries: number[] = [],
        includeSdk: boolean = false
    ): CallGraphSnapshot {
        return JSON.parse(callNative(() => this.scene.getCallGraphSnapshot(algorithm, wholeProject, entries, includeSdk))) as CallGraphSnapshot;
    }

    public callGraphSnapshotBinary(
        algorithm: 'cha' | 'rta' = 'rta',
        wholeProject: boolean = true,
        entries: number[] = [],
        includeSdk: boolean = false
    ): Uint8Array {
        return callNative(() => this.scene.getCallGraphSnapshotBinary(algorithm, wholeProject, entries, includeSdk));
    }

    public ptaSnapshotBinary(methodId: number | null = null, options: PointerAnalysisOptions = {}, includeSdk: boolean = false): Uint8Array {
        return callNative(() => this.scene.getPtaSnapshotBinary(methodId, options.k ?? null, options.context ?? null, includeSdk));
    }

    public ptaSnapshot(methodId: number | null = null, options: PointerAnalysisOptions = {}, includeSdk: boolean = false): PtaSnapshot {
        const raw = callNative(() => this.scene.getPtaSnapshot(methodId, options.k ?? null, options.context ?? null, includeSdk));
        return JSON.parse(raw) as PtaSnapshot;
    }

    public pointerAnalysis(methodId: number | null = null, options: PointerAnalysisOptions = {}): string {
        return callNative(() =>
            this.scene.pointerAnalysis(methodId, options.k ?? null, options.context ?? null, options.format ?? null, options.outputDirectory ?? null)
        );
    }

    public removeFile(fileId: number): boolean {
        return callNative(() => this.scene.removeFile(fileId));
    }

    public removeClass(classId: number): boolean {
        return callNative(() => this.scene.removeClass(classId));
    }

    public removeMethod(methodId: number): boolean {
        return callNative(() => this.scene.removeMethod(methodId));
    }

    public removeField(fieldId: number): boolean {
        return callNative(() => this.scene.removeField(fieldId));
    }

    public compactMemory(): void {
        callNative(() => this.scene.compactOccupiedMemory());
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
