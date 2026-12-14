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
}

export interface DiagnosticDto {
    filePath: string;
    start: number;
    end: number;
    code: string;
    message: string;
}

export declare class NativeScene {
    constructor();
    buildSceneFromProjectDir(project: string, ohosSdkHome?: string | null): void;
    buildSceneFromProjectDirAsync(project: string, ohosSdkHome?: string | null): Promise<void>;
    buildSceneFromConfig(configPath: string): void;
    inferTypes(times?: number): void;
    readonly fileCount: number;
    projectFileNames(): string[];
    sdkFileNames(): string[];
    getFiles(): unknown[];
    getSdkFiles(): unknown[];
    getFileById(id: number): unknown | null;
    getFileByPath(path: string): unknown | null;
    getFileByName(name: string): unknown | null;
    getClasses(): unknown[];
    getNamespaces(): unknown[];
    getClassWithName(name: string): unknown | null;
    getNamespaceWithName(name: string): unknown | null;
    getMethodWithName(name: string): unknown | null;
    getType(typeId: number): TypeDto;
    dumpFileToIr(id: number): string;
    dumpProjectText(): string;
    dumpProjectJson(): string;
    takeDiagnostics(): DiagnosticDto[];
    clear(): void;
}

export declare function nativeApiVersion(): number;
export declare function assertNativeApiVersion(expected: number): void;
