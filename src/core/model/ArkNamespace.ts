/*
 * Copyright (c) 2024-2025 Huawei Device Co., Ltd.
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

import { ArkExport, ExportInfo, ExportType } from './ArkExport';
import { ArkClass } from './ArkClass';
import { ArkFile, Language } from './ArkFile';
import { ArkMethod } from './ArkMethod';
import { AliasClassSignature, ClassSignature, NamespaceSignature } from './ArkSignature';
import { ALL } from '../common/TSConst';
import { FullPosition } from '../base/Position';
import { ArkBaseModel } from './ArkBaseModel';
import { ArkError } from '../common/ArkError';
import { NAME_DELIMITER } from '../common/Const';
import { SdkUtils } from '../common/SdkUtils';

/**
 * @category core/model
 */
export class ArkNamespace extends ArkBaseModel implements ArkExport {
    private sourceCodes?: string[];
    /** The full positions of this namespace (can have multiple positions for merged namespaces). */
    private originFullPositions!: FullPosition[];

    private declaringArkFile!: ArkFile;
    private declaringArkNamespace: ArkNamespace | null = null;

    private declaringInstance!: ArkFile | ArkNamespace;

    private exportInfos: Map<string, ExportInfo> = new Map<string, ExportInfo>();

    private defaultClass!: ArkClass;

    // name to model
    private namespaces: Map<string, ArkNamespace> = new Map<string, ArkNamespace>(); // don't contain nested namespace
    private classes: Map<string, ArkClass> = new Map<string, ArkClass>();

    private namespaceSignature!: NamespaceSignature;

    private anonymousClassNumber: number = 0;

    private anonymousNamespaceNumber: number = 0;

    constructor() {
        super();
    }

    /**
     * Returns the program language of the file where this namespace defined.
     */
    public getLanguage(): Language {
        return this.getDeclaringArkFile().getLanguage();
    }

    public addNamespace(namespace: ArkNamespace): void {
        if (namespace === this) {
            return;
        }
        const existing = this.namespaces.get(namespace.getName());
        if (existing) {
            if (existing === namespace) {
                return;
            }
            // Merge content of namespaces with the same name
            namespace.getClasses().forEach(cls => existing.addArkClass(cls));
            namespace.getNamespaces().forEach(ns => existing.addNamespace(ns));
            return;
        }
        this.namespaces.set(namespace.getName(), namespace);
    }

    public getNamespace(namespaceSignature: NamespaceSignature): ArkNamespace | null {
        const namespaceName = namespaceSignature.getNamespaceName();
        return this.getNamespaceWithName(namespaceName);
    }

    public getNamespaceWithName(namespaceName: string): ArkNamespace | null {
        return this.namespaces.get(namespaceName) || null;
    }

    public getNamespaces(): ArkNamespace[] {
        return Array.from(this.namespaces.values());
    }

    public setSignature(namespaceSignature: NamespaceSignature): void {
        this.namespaceSignature = namespaceSignature;
    }

    public getSignature(): NamespaceSignature {
        return this.namespaceSignature;
    }

    public getNamespaceSignature(): NamespaceSignature {
        return this.namespaceSignature;
    }

    public getName(): string {
        return this.namespaceSignature.getNamespaceName();
    }

    public getCode(): string {
        const codes = this.getCodes();
        return codes.length > 0 ? codes[0] : '';
    }

    /**
     * @deprecated Source text is now stored on ArkFile only. This method has no effect.
     * @param _sourceCode - The source code (ignored).
     */
    public setCode(_sourceCode: string): void {
        
    }

    /**
     * Returns the source texts of this namespace extracted from the declaring ArkFile
     * using the namespace's origin positions. Implements lazy loading with caching.
     * A namespace may have multiple source segments (for merged namespaces).
     * @returns An array of source texts extracted from each origin position.
     */
    public getCodes(): string[] {
        if (this.sourceCodes !== undefined) {
            return this.sourceCodes;
        }
        const file = this.getDeclaringArkFile();
        const codes = this.originFullPositions
            .map(position => file.getSourceTextByFullPosition(position))
            .filter((code): code is string => code !== undefined);
        this.sourceCodes = codes;
        return codes;
    }

    /**
     * @deprecated Source text is now stored on ArkFile only. This method has no effect.
     * @param _sourceCodes - The source codes array (ignored).
     */
    public setCodes(_sourceCodes: string[]): void {
        
    }

    /**
     * @deprecated Source text is now stored on ArkFile only. This method has no effect.
     * @param _sourceCode - The source code (ignored).
     */
    public addCode(_sourceCode: string): void {
        
    }

    /**
     * @deprecated Use getOriginFullPositions()[0]?.getFirstLine() instead.
     * @returns The line number of the first namespace position.
     */
    public getLine(): number {
        return this.originFullPositions[0]?.getFirstLine() ?? 0;
    }

    /**
     * @deprecated Use setOriginFullPositions() instead.
     * @param line - The line number to set.
     */
    public setLine(line: number): void {
        if (this.originFullPositions && this.originFullPositions.length > 0) {
            const firstCol = this.originFullPositions[0].getFirstCol();
            const lastLine = this.originFullPositions[0].getLastLine();
            const lastCol = this.originFullPositions[0].getLastCol();
            this.originFullPositions[0] = new FullPosition(line, firstCol, lastLine, lastCol);
        }
    }

    /**
     * @deprecated Use getOriginFullPositions()[0]?.getFirstCol() instead.
     * @returns The column number of the first namespace position.
     */
    public getColumn(): number {
        return this.originFullPositions[0]?.getFirstCol() ?? 0;
    }

    /**
     * @deprecated Use setOriginFullPositions() instead.
     * @param column - The column number to set.
     */
    public setColumn(column: number): void {
        if (this.originFullPositions && this.originFullPositions.length > 0) {
            const firstLine = this.originFullPositions[0].getFirstLine();
            const lastLine = this.originFullPositions[0].getLastLine();
            const lastCol = this.originFullPositions[0].getLastCol();
            this.originFullPositions[0] = new FullPosition(firstLine, column, lastLine, lastCol);
        }
    }

    /**
     * @deprecated Use getOriginFullPositions().map() instead.
     * @returns The line/column pairs of all namespace positions.
     */
    public getLineColPairs(): [number, number][] {
        const lineColPairs: [number, number][] = [];
        this.originFullPositions?.forEach(position => {
            lineColPairs.push([position.getFirstLine(), position.getFirstCol()]);
        });
        return lineColPairs;
    }

    /**
     * @deprecated Use setOriginFullPositions() instead.
     * @param lineColPairs - The line/column pairs to set.
     */
    public setLineCols(lineColPairs: [number, number][]): void {
        this.originFullPositions = [];
        lineColPairs.forEach(lineColPair => {
            this.originFullPositions.push(new FullPosition(lineColPair[0], lineColPair[1], lineColPair[0], lineColPair[1]));
        });
    }

    /**
     * Returns the full positions of this namespace in the source file.
     * A namespace can have multiple positions when merged from multiple namespaces with the same name.
     * @returns An array of full positions in the source code.
     */
    public getOriginFullPositions(): FullPosition[] {
        return this.originFullPositions ?? [];
    }

    /**
     * Sets the full positions of this namespace in the source file.
     * @param positions - An array of full positions in the source code to set.
     */
    public setOriginFullPositions(positions: FullPosition[]): void {
        this.originFullPositions = [...positions];
    }

    public getDeclaringInstance(): ArkNamespace | ArkFile {
        return this.declaringInstance;
    }

    public setDeclaringInstance(declaringInstance: ArkFile | ArkNamespace): void {
        this.declaringInstance = declaringInstance;
    }

    public getDeclaringArkFile(): ArkFile {
        return this.declaringArkFile;
    }

    public setDeclaringArkFile(declaringArkFile: ArkFile): void {
        this.declaringArkFile = declaringArkFile;
    }

    public getDeclaringArkNamespace(): ArkNamespace | null {
        return this.declaringArkNamespace;
    }

    public setDeclaringArkNamespace(declaringArkNamespace: ArkNamespace): void {
        this.declaringArkNamespace = declaringArkNamespace;
    }

    public getClass(classSignature: ClassSignature): ArkClass | null {
        const className = classSignature instanceof AliasClassSignature ? classSignature.getOriginName() : classSignature.getClassName();
        return this.getClassWithName(className);
    }

    public getClassWithName(Class: string): ArkClass | null {
        return this.classes.get(Class) || null;
    }

    public getClasses(): ArkClass[] {
        return Array.from(new Set(this.classes.values()));
    }

    public addArkClass(arkClass: ArkClass, originName?: string): void {
        const name = originName ?? arkClass.getName();
        const cls = this.classes.get(name);
        if (!cls) {
            this.classes.set(name, arkClass);
        } else if (cls !== arkClass) {
            SdkUtils.copyMembers(arkClass, cls);
        }
        if (!originName && !arkClass.isAnonymousClass()) {
            const index = name.indexOf(NAME_DELIMITER);
            if (index > 0) {
                const originName = name.substring(0, index);
                this.addArkClass(arkClass, originName);
            }
        }
    }

    public getExportInfos(): ExportInfo[] {
        const exportInfos: ExportInfo[] = [];
        this.exportInfos.forEach((value, key) => {
            if (key !== ALL || value.getFrom()) {
                exportInfos.push(value);
            }
        });
        return exportInfos;
    }

    public getExportInfoBy(name: string): ExportInfo | undefined {
        return this.exportInfos.get(name);
    }

    public addExportInfo(exportInfo: ExportInfo): void {
        this.exportInfos.set(exportInfo.getExportClauseName(), exportInfo);
    }

    public getDefaultClass(): ArkClass {
        return this.defaultClass;
    }

    public setDefaultClass(defaultClass: ArkClass): void {
        this.defaultClass = defaultClass;
    }

    public getAllMethodsUnderThisNamespace(): ArkMethod[] {
        let methods: ArkMethod[] = [];
        this.classes.forEach(cls => {
            methods.push(...cls.getMethods());
        });
        this.namespaces.forEach(ns => {
            methods.push(...ns.getAllMethodsUnderThisNamespace());
        });
        return methods;
    }

    public getAllClassesUnderThisNamespace(): ArkClass[] {
        let classes: ArkClass[] = [];
        classes.push(...this.classes.values());
        this.namespaces.forEach(ns => {
            classes.push(...ns.getAllClassesUnderThisNamespace());
        });
        return classes;
    }

    public getAllNamespacesUnderThisNamespace(): ArkNamespace[] {
        let namespaces: ArkNamespace[] = [];
        namespaces.push(...this.namespaces.values());
        this.namespaces.forEach(ns => {
            namespaces.push(...ns.getAllNamespacesUnderThisNamespace());
        });
        return namespaces;
    }

    public getAnonymousClassNumber(): number {
        return this.anonymousClassNumber++;
    }

    public getAnonymousNamespaceNumber(): number {
        return this.anonymousNamespaceNumber++;
    }

    getExportType(): ExportType {
        return ExportType.NAME_SPACE;
    }

    public removeArkClass(arkClass: ArkClass): boolean {
        let rtn = this.classes.delete(arkClass.getName());
        rtn &&= this.getDeclaringArkFile().getScene().removeClass(arkClass);
        return rtn;
    }

    public removeNamespace(namespace: ArkNamespace): boolean {
        let rtn = this.namespaces.delete(namespace.getName());
        rtn &&= this.getDeclaringArkFile().getScene().removeNamespace(namespace);
        return rtn;
    }

    public validate(): ArkError {
        return this.validateFields(['declaringArkFile', 'declaringInstance', 'namespaceSignature', 'defaultClass']);
    }

    public clearAllReferences(): void {
        for (const cls of this.classes.values()) { cls.clearAllReferences(); }
        for (const ns of this.namespaces.values()) { ns.clearAllReferences(); }
        for (const exp of this.exportInfos.values()) { exp.clearAllReferences(); }
        this.classes.clear();
        this.namespaces.clear();
        this.exportInfos.clear();
        this.defaultClass = undefined as unknown as ArkClass;
        this.declaringArkFile = undefined as unknown as ArkFile;
        this.declaringArkNamespace = null;
        this.declaringInstance = undefined as unknown as ArkFile | ArkNamespace;
    }
}
