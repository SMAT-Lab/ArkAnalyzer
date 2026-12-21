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

export interface PositionDto {
    firstLine: number;
    firstCol: number;
    lastLine: number;
    lastCol: number;
}

export interface TypeDto {
    id: number;
    kind: string;
    text: string;
    name: string;
    classSigId?: number;
    elementTypeId?: number;
    dimensions?: number;
    declaringProject?: string;
    declaringFile?: string;
    elementTypes?: TypeDto[] | null;
    typeParameters?: TypeDto[] | null;
    declaringNamespace?: string;
    functionSignature?: string | null;
    readonly?: boolean | null;
}

export interface StmtPositionDto {
    className: string;
    methodName: string;
    parameterCount: number;
    blockIndex: number;
    stmtIndex: number;
    firstLine: number;
    firstCol: number;
    lastLine: number;
    lastCol: number;
}

export interface ParameterDto {
    name: string;
    type: TypeDto;
    optional: boolean;
    rest: boolean;
}

export interface SignatureDto {
    text: string;
    name: string;
    declaringClass: string;
    declaringFile: string;
    parameters: ParameterDto[];
    returnType: TypeDto;
    staticFlag: boolean;
}

export interface ImportDto {
    name: string;
    originName: string;
    from?: string;
    isDefault: boolean;
    isNamespace: boolean;
    kind: string;
    position: PositionDto;
}

export interface ExportDto {
    name: string;
    originName: string;
    from?: string;
    exportType: number;
    isDefault: boolean;
    modifiers: number;
    arkExportKind: string;
    arkExportName: string;
    position: PositionDto;
}

export interface DiagnosticDto {
    filePath: string;
    start: number;
    end: number;
    code: string;
    message: string;
}

export interface DecoratorDto {
    kind: string;
}

export interface ValueDto {
    id: number;
    kind: string;
    text: string;
    type: TypeDto;
}

export interface BlockDto {
    id: number;
    stmts: number[];
    predecessors: number[];
    successors: number[];
}

export interface NativeFile {
    readonly id: number;
    readonly name: string;
    getProjectName(): string;
    getFileJsDoc(): string;
    readonly path: string;
    readonly projectDir: string;
    readonly language: number;
    isProjectFile(): boolean;
    getCode(): string;
    getLineStarts(): number[];
    getClasses(): NativeClass[];
    getClassesDirectly(): NativeClass[];
    getNamespaces(): NativeNamespace[];
    getDefaultClass(): NativeClass | null;
    getClassWithName(name: string): NativeClass | null;
    getNamespaceWithName(name: string): NativeNamespace | null;
    getMethodWithName(name: string): NativeMethod | null;
    setCommentOptions(leading: boolean, trailing: boolean, jsdoc: boolean): void;
    getImports(): ImportDto[];
    getExports(): ExportDto[];
    getImportInfoBy(name: string): ImportDto | null;
    getExportInfoBy(name: string): ExportDto | null;
}

export interface NativeClass {
    readonly id: number;
    readonly name: string;
    getCategory(): number;
    getModifiers(): number;
    getDecorators(): DecoratorDto[];
    isDefaultArkClass(): boolean;
    getSuperClassName(): string;
    getImplementedInterfaceNames(): string[];
    getSignatureText(): string;
    getPosition(): PositionDto;
    getFields(): NativeField[];
    getMethods(): NativeMethod[];
    getFieldWithName(name: string): NativeField | null;
    getMethodWithName(name: string): NativeMethod | null;
    getComments(): CommentDto[];
}

export interface NativeMethod {
    readonly id: number;
    readonly name: string;
    getSignature(): SignatureDto;
    getSignatureText(): string;
    getParameters(): ParameterDto[];
    getReturnType(): TypeDto;
    getModifiers(): number;
    isStatic(): boolean;
    isGenerated(): boolean;
    hasBody(): boolean;
    getPosition(): PositionDto;
    getDeclareSignatures(): SignatureDto[];
    getDeclareOriginFullPositions(): PositionDto[];
    getBody(): NativeBody | null;
    getCfg(): NativeCfg | null;
    getLocals(): NativeValue[];
    getLocalDtos(): ValueDto[];
    getComments(): CommentDto[];
    getJsDoc(): JsDocDto[];
}

export interface NativeField {
    readonly id: number;
    readonly name: string;
    getType(): TypeDto;
    getCategory(): number;
    isStatic(): boolean;
    getModifiers(): number;
    getSignatureText(): string;
    getComments(): CommentDto[];
    getInitializerJson(): string | null;
}

export interface NativeNamespace {
    readonly id: number;
    readonly name: string;
    getClasses(): NativeClass[];
    getNamespaces(): NativeNamespace[];
    getDefaultClass(): NativeClass | null;
    getExports(): ExportDto[];
    getModifiers(): number;
    getSignatureText(): string;
    getOriginFullPositions(): PositionDto[];
    getComments(): CommentDto[];
}

export interface NativeBody {
    getLocals(): NativeValue[];
    getLocalNames(): string[];
    getCfg(): NativeCfg | null;
    getUsedGlobals(): string[];
}

export interface NativeCfg {
    readonly id: number;
    getBlocks(): NativeBlock[];
    getBlockSummaries(): BlockDto[];
    getStmts(): NativeStmt[];
    getStartingBlock(): number | null;
}

export interface NativeBlock {
    readonly id: number;
    getStmts(): NativeStmt[];
    getPredecessors(): number[];
    getSuccessors(): number[];
}

export interface NativeStmt {
    readonly id: number;
    readonly kind: string;
    getText(): string;
    getPosition(): PositionDto;
    getValues(): NativeValue[];
}

export interface NativeValue {
    readonly id: number;
    readonly kind: string;
    getText(): string;
    getName(): string;
    getType(): TypeDto;
    getTypeText(): string;
    getClassName(): string;
    isLocal(): boolean;
    isConstant(): boolean;
    getConstFlag(): boolean;
    getDeclaringStmt(): NativeStmt | null;
    getUsedStmts(): NativeStmt[];
}

export interface NativeType {
    readonly id: number;
    getText(): string;
    toDto(): TypeDto;
}

export interface CommentDto {
    content: string;
    position: PositionDto;
}

export interface JsDocDto {
    description: string;
    params: { name: string; typeName?: string; description: string }[];
    tags: { name: string; description: string }[];
    returns: { typeName?: string; description: string }[];
    throws: { typeName?: string; description: string }[];
}

export interface ModuleDto {
    id: number;
    modulePath: string;
    moduleName: string;
    packageName: string;
    loadState: number;
    moduleType: number;
    fileCount: number;
}

export interface ModuleBuildStatsDto {
    moduleId: number;
    moduleName: string;
    filesBuilt: number;
    filesDisposed: number;
}

/**
 * Live size of the native scene: process RSS plus arena and model counts.
 * Byte fields are plain numbers; `rssMb` is `rssBytes / 1048576`.
 * Counts cover live models only, including SDK/global declarations; bindings archived by
 * dispose are excluded. `strings` is a coarse estimate of class and method name lengths.
 */
export interface MemoryUsageDto {
    rssBytes: number;
    rssMb: number;
    values: number;
    stmts: number;
    cfgs: number;
    models: number;
    strings: number;
}

/** What `releaseModuleIr` removed: method bodies, CFG slots and arena entries. */
export interface IrReleaseStatsDto {
    methods: number;
    cfgs: number;
    values: number;
    stmts: number;
}

/** One module row of a streaming build report. */
export interface ModuleBuildReportDto {
    moduleId: number;
    moduleName: string;
    filesBuilt: number;
    filesDisposed: number;
    irReleased: number;
    values: number;
    stmts: number;
    cfgs: number;
    models: number;
    rssBytes: number;
    peakRssBytes: number;
    /** `Within`, `Evicted(n)` (n = cumulative budget evictions) or `Exceeded`. */
    budgetOutcome: string;
    /** Whether this module's IR was released (budget eviction) or its files were disposed. */
    evicted: boolean;
    elapsedMs: number;
}

/**
 * Streaming (module-by-module) build report: the native `SceneBuildReport` as a DTO.
 * `budgetBytes` is absent when no memory budget was requested.
 */
export interface SceneBuildReportDto {
    modules: number;
    skippedModules: number;
    filesBuilt: number;
    filesDisposed: number;
    irReleased: number;
    baselineRssBytes: number;
    peakRssBytes: number;
    budgetBytes?: number;
    /** `Within`, `Evicted(n)` (n = number of budget evictions) or `Exceeded`. */
    budgetOutcome: string;
    /** Number of modules whose IR was released or whose files were disposed. */
    evicted: number;
    elapsedMs: number;
    /** Final live memory usage of the scene after the build. */
    live: MemoryUsageDto;
    perModule: ModuleBuildReportDto[];
}

export interface NativeScene {
    buildSceneFromProjectDir(
        project: string,
        ohosSdkHome?: string | null,
        sdks?: Array<{ name: string; path: string; moduleName?: string | null }> | null,
        optionsJson?: string | null,
    ): void;
    buildSceneFromProjectDirAsync(project: string, ohosSdkHome?: string | null): Promise<void>;
    buildSceneFromConfig(configPath: string): void;
    inferTypes(times?: number): void;
    readonly fileCount: number;
    projectFileNames(): string[];
    sdkFileNames(): string[];
    getFiles(): NativeFile[];
    getSdkFiles(): NativeFile[];
    getUnhandledFilePaths(): string[];
    getSyntaxErrorFilePaths(): string[];
    getFileById(id: number): NativeFile | null;
    getFileByPath(path: string): NativeFile | null;
    getFileByName(name: string): NativeFile | null;
    getClasses(): NativeClass[];
    getNamespaces(): NativeNamespace[];
    getClassWithName(name: string): NativeClass | null;
    getNamespaceWithName(name: string): NativeNamespace | null;
    getMethodWithName(name: string): NativeMethod | null;
    setCommentOptions(leading: boolean, trailing: boolean, jsdoc: boolean): void;
    getType(typeId: number): TypeDto;
    getStaticMethodWithName(name: string): NativeMethod | null;
    dumpFileToIr(id: number): string;
    dumpProjectText(): string;
    dumpProjectJson(): string;
    dumpFileToSource(id: number): string;
    dumpProjectSource(): string;
    buildViewTree(classId: number): string;
    dumpViewTreeDot(classId: number): string;
    getSceneSnapshot(includeSdk?: boolean | null, fileIds?: number[] | null, classIds?: number[] | null): string;
    getSceneSnapshotDelta(includeSdk?: boolean | null, knownFileIds?: number[] | null, knownClassIds?: number[] | null): string;
    getSceneSnapshotDeltaBinary(includeSdk?: boolean | null, knownFileIds?: number[] | null, knownClassIds?: number[] | null): Uint8Array;
    getSceneSnapshotBinary(includeSdk?: boolean | null, fileIds?: number[] | null, classIds?: number[] | null): Uint8Array;
    getFileSnapshot(fileId: number): string | null;
    getFileSnapshotBinary(fileId: number): Uint8Array | null;
    getFileJson(fileId: number): string | null;
    getModuleSnapshot(moduleId: number, includeSdk?: boolean | null): string | null;
    getModuleSnapshotBinary(moduleId: number, includeSdk?: boolean | null): Uint8Array | null;
    getClassSnapshot(classId: number): string | null;
    getFileStmtPositions(fileId: number): StmtPositionDto[];
    getNamespaceSnapshot(namespaceId: number): string | null;
    getNamespaceSnapshotBinary(namespaceId: number): Uint8Array | null;
    getMethodSnapshot(methodId: number): string | null;
    getMethodSnapshotBinary(methodId: number): Uint8Array | null;
    getClassSnapshotBinary(classId: number): Uint8Array | null;
    getModules(): ModuleDto[];
    dumpModuleDepGraphDot(): string;
    disposeModule(moduleId: number): number;
    disposeAllModules(): number;
    buildSceneByModule(project: string, ohosSdkHome?: string | null, disposeModules?: boolean | null): ModuleBuildStatsDto[];
    /** Live RSS/arena/model counts of the scene (see `MemoryUsageDto`). */
    getMemoryUsage(): MemoryUsageDto;
    /**
     * Builds module by module and returns the streaming budget report.
     * `optionsJson` is optional JSON: `{ disposeModules?: boolean; memoryBudgetBytes?: number; evictAt?: number }`.
     * The Rust per-module callback is not exposed; the same rows arrive in `perModule`.
     */
    buildSceneStreaming(project: string, ohosSdkHome?: string | null, optionsJson?: string | null): SceneBuildReportDto;
    /**
     * Releases a module's IR (method bodies, CFG slabs, unreferenced arena entries) while keeping
     * its file/class/method models. Value/statement ids taken before the call become stale.
     */
    releaseModuleIr(moduleId: number): IrReleaseStatsDto;
    /**
     * Lightweight class bindings archived by `disposeModule`/`disposeAllModules`: signatures,
     * heritage and method indexes survive; IR, source, positions and comments do not.
     */
    getArchivedClasses(): NativeClass[];
    buildCallGraph(algorithm?: string | null, wholeProject?: boolean | null, entries?: number[] | null): string;
    buildCallGraphDot(algorithm?: string | null, wholeProject?: boolean | null, entries?: number[] | null): string;
    getCallGraphSnapshot(algorithm?: string | null, wholeProject?: boolean | null, entries?: number[] | null, includeSdk?: boolean | null): string;
    getCallGraphSnapshotBinary(algorithm?: string | null, wholeProject?: boolean | null, entries?: number[] | null, includeSdk?: boolean | null): Uint8Array;
    pointerAnalysis(
        methodId?: number | null,
        k?: number | null,
        context?: string | null,
        format?: string | null,
        outputDirectory?: string | null
    ): string;
    getPtaSnapshot(methodId?: number | null, k?: number | null, context?: string | null, includeSdk?: boolean | null): string;
    getPtaSnapshotBinary(methodId?: number | null, k?: number | null, context?: string | null, includeSdk?: boolean | null): Uint8Array;
    setStatisticsEnabled(enabled: boolean): void;
    getStatisticsReport(): string | null;
    removeFile(fileId: number): boolean;
    removeClass(classId: number): boolean;
    removeMethod(methodId: number): boolean;
    removeField(fieldId: number): boolean;
    compactOccupiedMemory(): void;
    takeDiagnostics(): DiagnosticDto[];
    clear(): void;
}

export interface NativeAddon {
    nativeApiVersion(): number;
    assertNativeApiVersion(expected: number): void;
    NativeScene: new () => NativeScene;
    NativeFile: unknown;
    NativeClass: unknown;
    NativeMethod: unknown;
    NativeField: unknown;
    NativeNamespace: unknown;
    NativeBody: unknown;
    NativeCfg: unknown;
    NativeBlock: unknown;
    NativeStmt: unknown;
    NativeValue: unknown;
    NativeType: unknown;
}
