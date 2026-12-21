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
