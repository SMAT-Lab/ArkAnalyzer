import * as path from 'path';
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

import { ArkClass } from '../core/model/ArkClass';
import { ArkField } from '../core/model/ArkField';
import { ArkFile, Language } from '../core/model/ArkFile';
import { ArkNamespace } from '../core/model/ArkNamespace';
import { ArkMetadataKind, JSDocMetadata } from '../core/model/ArkMetadata';
import { IRUtils } from '../core/common/IRUtils';
import { ArkAssignStmt, Stmt } from '../core/base/Stmt';
import * as ohosTs from 'ohos-typescript';
import { NamespaceSignature } from '../core/model/ArkSignature';
import ts from 'ohos-typescript';
import { ArkMethod } from '../core/model/ArkMethod';
import { ClassSignature, FieldSignature, FileSignature, MethodSignature, MethodSubSignature } from '../core/model/ArkSignature';
import { MethodParameter } from '../core/model/builder/ArkMethodBuilder';
import { ClassCategory } from '../core/model/ArkClass';
import {
    AnyType,
    ArrayType,
    BigIntType,
    BooleanType,
    ClassType,
    FunctionType,
    GenericType,
    IntersectionType,
    NeverType,
    NullType,
    NumberType,
    StringType,
    TupleType,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    VoidType,
} from '../core/base/Type';
import { SignatureCanonicalizerRegistry } from '../core/common/SignatureCanonicalizerRegistry';
import { SdkUtils } from '../core/common/SdkUtils';
import { Local } from '../core/base/Local';
import { Scene } from '../Scene';
import { NativeClass, NativeField, NativeFile, NativeMethod, NativeScene, StmtPositionDto, TypeDto } from './binding';
import { deserializeMethodSignature, deserializeStmtList, hydrateMethodBody, hydrateMethodBodyIfParsable } from '../save/json/JsonDeserialization';
import { FullPosition } from '../core/base/Position';
import { ModifierType } from '../core/model/ArkBaseModel';
import { Decorator } from '../core/base/Decorator';
import { buildViewTree } from '../core/graph/builder/ViewTreeBuilder';
import { ExportInfo } from '../core/model/ArkExport';
import { ImportInfo, ImportType } from '../core/model/ArkImport';
import { ArkFileDto, ClassDto, MethodBodyDto, NamespaceDto } from '../save/json/JsonDto';
import { callNative } from './errors';
import { NATIVE_ENABLE_ENV, legacyTsForced } from './protocol';
import { loadNativeAddon } from './loader';

function languageOf(value: number): Language {
    switch (value) {
        case Language.TYPESCRIPT:
            return Language.TYPESCRIPT;
        case Language.ARKTS1_1:
            return Language.ARKTS1_1;
        case Language.ARKTS1_2:
            return Language.ARKTS1_2;
        case Language.JAVASCRIPT:
            return Language.JAVASCRIPT;
        case Language.CXX:
            return Language.CXX;
        case Language.ABC:
            return Language.ABC;
        default:
            return Language.UNKNOWN;
    }
}

function classCategoryOf(value: number): ClassCategory {
    return value as ClassCategory;
}

function typeIdFromDto(projectName: string, dto: TypeDto): number {
    switch (dto.kind) {
        case 'AnyType':
            return AnyType.getInstanceID();
        case 'BooleanType':
            return BooleanType.getInstanceID();
        case 'NumberType':
            return NumberType.getInstanceID();
        case 'BigIntType':
            return BigIntType.getInstanceID();
        case 'StringType':
            return StringType.getInstanceID();
        case 'NullType':
            return NullType.getInstanceID();
        case 'UndefinedType':
            return UndefinedType.getInstanceID();
        case 'VoidType':
            return VoidType.getInstanceID();
        case 'NeverType':
            return NeverType.getInstanceID();
        case 'ClassType': {
            if (dto.declaringFile === undefined || dto.declaringFile === '') {
                return dto.name === '' ? UnknownType.getInstanceID() : UnclearReferenceType.getOrCreate(dto.name);
            }
            const registry = SignatureCanonicalizerRegistry.getInstance();
            const fileSig = new FileSignature(dto.declaringProject ?? projectName, dto.declaringFile);
            const fileId = registry.fileSigCanonicalizer.getOrCreateId(fileSig);
            const classId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature(dto.name, fileId));
            const genericIds = dto.typeParameters?.map(member => typeIdFromDto(projectName, member));
            if (dto.declaringNamespace !== undefined && dto.declaringNamespace !== '') {
                let parent: NamespaceSignature | undefined;
                for (const segment of dto.declaringNamespace.split('.')) {
                    const proposed = parent === undefined
                        ? new NamespaceSignature(segment, fileSig)
                        : new NamespaceSignature(segment, fileSig, parent);
                    const namespaceSigId = registry.namespaceSigCanonicalizer.getOrCreateId(proposed);
                    parent = registry.namespaceSigCanonicalizer.get(namespaceSigId) ?? proposed;
                }
                if (parent !== undefined) {
                    const nsClassId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature(dto.name, fileId, parent.getNamespaceSigID()));
                    return ClassType.getOrCreate(registry.classSigCanonicalizer.get(nsClassId)!, genericIds);
                }
            }
            const classSig = registry.classSigCanonicalizer.get(classId)!;
            return ClassType.getOrCreate(classSig, genericIds);
        }
        case 'FunctionType': {
            if (dto.functionSignature === undefined || dto.functionSignature === null) {
                return UnknownType.getInstanceID();
            }
            const signature = deserializeMethodSignature(JSON.parse(dto.functionSignature) as never);
            const genericIds = dto.typeParameters?.map(member => typeIdFromDto(projectName, member));
            return FunctionType.getOrCreate(signature, genericIds);
        }
        case 'ArrayType': {
            const element = dto.elementTypes?.[0];
            const baseId = element === undefined ? UnknownType.getInstanceID() : typeIdFromDto(projectName, element);
            return ArrayType.getOrCreate(baseId, dto.dimensions ?? 1, dto.readonly ?? undefined);
        }
        case 'UnionType':
        case 'IntersectionType': {
            const ids = (dto.elementTypes ?? []).map(element => typeIdFromDto(projectName, element));
            if (ids.length === 0) {
                return UnknownType.getInstanceID();
            }
            return dto.kind === 'UnionType' ? UnionType.getOrCreate(ids) : IntersectionType.getOrCreate(ids);
        }
        case 'TupleType': {
            const ids = (dto.elementTypes ?? []).map(element => typeIdFromDto(projectName, element));
            return TupleType.getOrCreate(ids, dto.readonly ?? undefined);
        }
        case 'UnclearReferenceType':
            return dto.name === '' ? UnknownType.getInstanceID() : UnclearReferenceType.getOrCreate(dto.name);
        case 'GenericType':
            return dto.name === '' ? UnknownType.getInstanceID() : GenericType.getOrCreate(dto.name);
        default:
            return UnknownType.getInstanceID();
    }
}

function methodParametersOf(projectName: string, method: NativeMethod): MethodParameter[] {
    return callNative(() => method.getParameters()).map(parameter => {
        const methodParameter = new MethodParameter();
        methodParameter.setName(parameter.name);
        methodParameter.setTypeID(typeIdFromDto(projectName, parameter.type));
        methodParameter.setOptional(parameter.optional);
        methodParameter.setRestFlag(parameter.rest);
        return methodParameter;
    });
}

function buildMethod(projectName: string, classSigId: number, method: NativeMethod): ArkMethod {
    const dto = callNative(() => method.getSignature());
    const modifiers = callNative(() => method.getModifiers());
    const returnTypeId = typeIdFromDto(projectName, dto.returnType);
    const generated = callNative(() => method.isGenerated());
    const staticFlag = dto.staticFlag || (!generated && (modifiers & ModifierType.STATIC) === ModifierType.STATIC);
    const subSignature = new MethodSubSignature(dto.name, methodParametersOf(projectName, method), returnTypeId, staticFlag);
    const signature = new MethodSignature(classSigId, subSignature);
    const declareSignatures = callNative(() => method.getDeclareSignatures()).map(declare => {
        const parameters: MethodParameter[] = declare.parameters.map(parameter => {
            const methodParameter = new MethodParameter();
            methodParameter.setName(parameter.name);
            methodParameter.setTypeID(typeIdFromDto(projectName, parameter.type));
            methodParameter.setOptional(parameter.optional);
            methodParameter.setRestFlag(parameter.rest);
            return methodParameter;
        });
        const declareSub = new MethodSubSignature(declare.name, parameters, typeIdFromDto(projectName, declare.returnType), declare.staticFlag);
        return new MethodSignature(classSigId, declareSub);
    });
    const arkMethod = new ArkMethod(classSigId, signature, declareSignatures);
    const declarePositions = callNative(() => method.getDeclareOriginFullPositions());
    if (declarePositions.length > 0) {
        arkMethod.setDeclareOriginFullPositions(declarePositions.map(position => new FullPosition(position.firstLine, position.firstCol, position.lastLine, position.lastCol)));
    }
    arkMethod.setModifiers(modifiers);
    const position = callNative(() => method.getPosition());
    arkMethod.setImplOriginFullPosition(new FullPosition(position.firstLine, position.firstCol, position.lastLine, position.lastCol));
    if (generated) {
        arkMethod.setIsGeneratedFlag(true);
    }
    return arkMethod;
}

function buildField(projectName: string, classSigId: number, field: NativeField): ArkField {
    const dto = callNative(() => field.getType());
    const fieldSig = new FieldSignature(field.name, classSigId, typeIdFromDto(projectName, dto), callNative(() => field.isStatic()));
    const arkField = new ArkField(classSigId, fieldSig);
    const initializerJson = callNative(() => field.getInitializerJson());
    if (initializerJson !== null) {
        const stmts = deserializeStmtList(initializerJson).stmts;
        arkField.setInitializer(stmts);
    }
    arkField.setCategory(callNative(() => field.getCategory()) as never);
    arkField.setModifiers(callNative(() => field.getModifiers()));
    return arkField;
}

function buildClass(projectName: string, arkFile: ArkFile, cls: NativeClass, namespaceSignature?: NamespaceSignature): ArkClass {
    const classSig = namespaceSignature === undefined
        ? new ClassSignature(cls.name, arkFile.getFileSignature())
        : new ClassSignature(cls.name, arkFile.getFileSignature(), namespaceSignature);
    const namespaceId = callNative(() => arkFile.isProjectFile()) ? namespaceSignature?.getNamespaceSigID() : undefined;
    const arkClass = new ArkClass(arkFile.getFileSigID(), namespaceId, classSig);
    arkClass.setCategory(classCategoryOf(callNative(() => cls.getCategory())));
    arkClass.setModifiers(callNative(() => cls.getModifiers()));
    for (const decorator of callNative(() => cls.getDecorators())) {
        arkClass.addDecorator(new Decorator(decorator.kind));
    }
    const superName = callNative(() => cls.getSuperClassName());
    if (superName !== '') {
        arkClass.addHeritageClassName(superName);
    }
    for (const interfaceName of callNative(() => cls.getImplementedInterfaceNames())) {
        arkClass.addHeritageClassName(interfaceName);
    }
    for (const field of callNative(() => cls.getFields())) {
        arkClass.addField(buildField(projectName, arkClass.getClassSigID(), field));
    }
    for (const method of callNative(() => cls.getMethods())) {
        arkClass.addMethod(buildMethod(projectName, arkClass.getClassSigID(), method));
    }
    arkFile.addArkClass(arkClass);
    return arkClass;
}

function scriptKindOf(language: Language): ts.ScriptKind {
    switch (language) {
        case Language.ARKTS1_1:
        case Language.ARKTS1_2:
            return ts.ScriptKind.ETS;
        case Language.JAVASCRIPT:
            return ts.ScriptKind.JS;
        case Language.CXX:
            return ts.ScriptKind.TS;
        default:
            return ts.ScriptKind.TS;
    }
}

class NativeArkFile extends ArkFile {
    private sourceText?: string;
    private parsedAst?: ts.SourceFile | null;

    public primeSourceText(text: string): void {
        this.sourceText = text;
    }

    public override getAST(): ts.SourceFile | null {
        if (this.parsedAst !== undefined) {
            return this.parsedAst;
        }
        const text = this.sourceText ?? this.getCode();
        this.parsedAst = text === '' ? null : ts.createSourceFile(this.getName(), text, ts.ScriptTarget.ES2017, true, scriptKindOf(this.getLanguage()));
        return this.parsedAst;
    }
}

function applyStmtPositions(arkFile: ArkFile, positions: StmtPositionDto[]): void {
    if (positions.length === 0) {
        return;
    }
    const byMethod = new Map<string, StmtPositionDto[]>();
    for (const position of positions) {
        const key = methodKey(position.className, position.methodName, position.parameterCount);
        const group = byMethod.get(key);
        if (group === undefined) {
            byMethod.set(key, [position]);
        } else {
            group.push(position);
        }
    }
    for (const arkClass of arkFile.getClasses()) {
        for (const method of arkClass.getMethods()) {
            const entries = byMethod.get(methodKey(arkClass.getName(), method.getName(), method.getParameters().length));
            const cfg = method.getCfg();
            if (entries === undefined || cfg === undefined) {
                continue;
            }
            const byIndex = new Map<string, StmtPositionDto>();
            for (const entry of entries) {
                byIndex.set(`${entry.blockIndex}:${entry.stmtIndex}`, entry);
            }
            for (const block of cfg.getBlocks()) {
                const stmts = block.getStmts();
                for (let stmtIndex = 0; stmtIndex < stmts.length; stmtIndex++) {
                    const entry = byIndex.get(`${block.getId()}:${stmtIndex}`);
                    if (entry !== undefined) {
                        stmts[stmtIndex].setOriginFullPosition(new FullPosition(entry.firstLine, entry.firstCol, entry.lastLine, entry.lastCol));
                    }
                    applyOperandPositions(arkFile, stmts[stmtIndex]);
                }
            }
        }
    }
}

const pendingExportLocalsByFile = new WeakMap<ArkFile, Array<{ info: ExportInfo; name: string }>>();

function hydrateFileBodies(arkFile: ArkFile, rawJson: string | null, overwriteBodies: boolean = false, positions: StmtPositionDto[] = []): number {
    if (rawJson === null) {
        return 0;
    }
    const dto = JSON.parse(rawJson) as ArkFileDto;
    const methodsByKey = new Map<string, MethodBodyDto>();
    const collect = (classDto: ClassDto): void => {
        for (const methodDto of classDto.methods) {
            if (methodDto.body === undefined) {
                continue;
            }
            methodsByKey.set(methodKey(classDto.signature.name, methodDto.signature.name, methodDto.signature.parameters.length), methodDto.body);
        }
    };
    for (const classDto of dto.classes) {
        collect(classDto);
    }
    const collectNamespace = (namespaceDto: NamespaceDto): void => {
        for (const classDto of namespaceDto.classes) {
            collect(classDto);
        }
        for (const child of namespaceDto.namespaces ?? []) {
            collectNamespace(child);
        }
    };
    for (const namespaceDto of dto.namespaces) {
        collectNamespace(namespaceDto);
    }
    let hydrated = 0;
    for (const arkClass of arkFile.getClasses()) {
        for (const method of arkClass.getMethods()) {
            if (!overwriteBodies && method.getBody() !== undefined) {
                continue;
            }
            const bodyDto = methodsByKey.get(methodKey(arkClass.getName(), method.getName(), method.getParameters().length));
            if (bodyDto === undefined) {
                continue;
            }
            if (overwriteBodies) {
                if (!hydrateMethodBodyIfParsable(method, bodyDto)) {
                    continue;
                }
            } else {
                hydrateMethodBody(method, bodyDto);
            }
            hydrated += 1;
        }
    }
    for (const pending of pendingExportLocalsByFile.get(arkFile) ?? []) {
        const local = arkFile.getDefaultClass().getMethodWithName('%dflt')?.getBody()?.getLocals().get(pending.name);
        if (local !== undefined) {
            pending.info.setArkExport(local);
        }
    }
    applyStmtPositions(arkFile, positions);
    return hydrated;
}

interface JsDocEntry {
    kind: 'namespace' | 'class' | 'method';
    name: string;
    namespace?: string | null;
    className?: string;
    parameterCount?: number;
    jsdoc: Array<{ description: string; params?: never[]; tags?: never[]; returns?: never[]; throws?: never[] }>;
}

function findNamespaceByPath(arkFile: ArkFile, path: string): ArkNamespace | undefined {
    let current: ArkNamespace | undefined;
    for (const segment of path.split('.')) {
        const pool = current === undefined ? arkFile.getNamespaces() : current.getNamespaces();
        current = pool.find(candidate => candidate.getName() === segment);
        if (current === undefined) {
            return undefined;
        }
    }
    return current;
}

function findClassInFile(arkFile: ArkFile, namespace: string | null | undefined, className: string): ArkClass | null {
    if (namespace !== undefined && namespace !== null && namespace !== '') {
        return findNamespaceByPath(arkFile, namespace)?.getClassWithName(className) ?? null;
    }
    return arkFile.getClassWithName(className);
}

function buildJsDocMetadata(blocks: JsDocEntry['jsdoc']): JSDocMetadata[] {
    return blocks.map(block => new JSDocMetadata(block.description, block.params ?? [], block.tags ?? [], block.returns ?? [], block.throws ?? []));
}

function applyJsDoc(arkFile: ArkFile, raw: string): void {
    let entries: JsDocEntry[];
    try {
        entries = JSON.parse(raw) as JsDocEntry[];
    } catch {
        return;
    }
    for (const entry of entries) {
        const metadata = buildJsDocMetadata(entry.jsdoc);
        if (entry.kind === 'namespace') {
            findNamespaceByPath(arkFile, entry.name)?.setMetadata(ArkMetadataKind.JSDOC, metadata);
        } else if (entry.kind === 'class') {
            findClassInFile(arkFile, entry.namespace, entry.name)?.setMetadata(ArkMetadataKind.JSDOC, metadata);
        } else {
            const arkClass = findClassInFile(arkFile, entry.namespace, entry.className ?? '');
            const method = arkClass?.getMethods().find(candidate => candidate.getName() === entry.name && candidate.getParameters().length === (entry.parameterCount ?? 0));
            method?.setMetadata(ArkMetadataKind.JSDOC, metadata);
        }
    }
}

function applyStmtComments(arkFile: ArkFile): void {
    const options = arkFile.getScene()?.getOptions();
    if (options === undefined || (!options.enableLeadingComments && !options.enableTrailingComments)) {
        return;
    }
    const text = arkFile.getCode();
    if (text === '') {
        return;
    }
    const sourceFile = ohosTs.createSourceFile(arkFile.getName(), text, ohosTs.ScriptTarget.Latest, true);
    const offsets = [0];
    for (let index = 0; index < text.length; index++) {
        if (text.charCodeAt(index) === 10) {
            offsets.push(index + 1);
        }
    }
    for (const arkClass of arkFile.getClasses()) {
        for (const method of arkClass.getMethods()) {
            const cfg = method.getCfg();
            if (cfg === undefined) {
                continue;
            }
            for (const block of cfg.getBlocks()) {
                let previousEnd = 0;
                for (const stmt of block.getStmts()) {
                    const position = stmt.getOriginFullPosition();
                    if (position === undefined || position.getFirstLine() <= 0) {
                        continue;
                    }
                    const lineStart = offsets[position.getFirstLine() - 1] ?? 0;
                    const lineEnd = offsets[position.getFirstLine()] ?? text.length;
                    const semicolon = text.slice(lineStart, lineEnd).indexOf(';');
                    const node = { pos: previousEnd, end: semicolon >= 0 ? lineStart + semicolon + 1 : lineEnd } as ohosTs.Node;
                    IRUtils.setComments(stmt, node, sourceFile, options);
                    previousEnd = lineEnd;
                }
            }
        }
    }
}

function applyOperandPositions(arkFile: ArkFile, stmt: Stmt): void {
    if (!(stmt instanceof ArkAssignStmt)) {
        return;
    }
    const text = arkFile.getCode();
    if (text === '') {
        return;
    }
    const left = stmt.getLeftOp().toString();
    if (left === '') {
        return;
    }
    let line = stmt.getOriginFullPosition()?.getFirstLine() ?? 0;
    if (line <= 0) {
        const declaration = text.indexOf(`let ${left}`);
        if (declaration < 0) {
            return;
        }
        line = text.slice(0, declaration).split('\n').length;
    }
    let lineStart = 0;
    for (let current = 1; current < line; current++) {
        lineStart = text.indexOf('\n', lineStart) + 1;
        if (lineStart <= 0) {
            return;
        }
    }
    const lineEnd = text.indexOf('\n', lineStart);
    const lineText = text.slice(lineStart, lineEnd < 0 ? text.length : lineEnd);
    const index = lineText.indexOf(left);
    if (index < 0) {
        return;
    }
    stmt.setOperandOriginalPositions([new FullPosition(line, index + 1, line, index + left.length + 1)]);
}

function methodKey(className: string, methodName: string, parameterCount: number): string {
    return `${className}#${methodName}#${parameterCount}`;
}

function buildFile(projectName: string, scene: Scene, file: NativeFile): ArkFile {
    const arkFile = new NativeArkFile(languageOf(file.language));
    arkFile.primeSourceText(callNative(() => file.getCode()));
    arkFile.setScene(scene);
    const builtInPath = SdkUtils.getBuiltInSdk().path;
    const filePath = file.path !== '' ? file.path : path.join(builtInPath, file.name);
    arkFile.setFilePath(filePath);
    arkFile.setProjectDir(file.projectDir);
    arkFile.setProjectFile(file.isProjectFile());
    const nativeProject = callNative(() => file.getProjectName());
    const fileProject = nativeProject !== '' ? nativeProject : filePath.includes(builtInPath) ? SdkUtils.BUILT_IN_NAME : projectName;
    arkFile.setFileSignature(new FileSignature(fileProject, file.name));
    const pendingExportLocals: Array<{ info: ExportInfo; name: string }> = [];
    pendingExportLocalsByFile.set(arkFile, pendingExportLocals);
    for (const dto of callNative(() => file.getExports())) {
        const builder = new ExportInfo.Builder()
            .exportClauseName(dto.name)
            .exportClauseType(dto.exportType as never)
            .modifiers(dto.modifiers)
            .originFullPosition(new FullPosition(dto.position.firstLine, dto.position.firstCol, dto.position.lastLine, dto.position.lastCol))
            .declaringArkFile(arkFile);
        if (dto.originName !== dto.name) {
            builder.nameBeforeAs(dto.originName);
        }
        if (dto.from !== undefined) {
            builder.exportFrom(dto.from);
        }
        const info = builder.build();
        arkFile.addExportInfo(info);
        if (dto.arkExportKind === 'local' && dto.arkExportName !== '') {
            pendingExportLocals.push({ info, name: dto.arkExportName });
        }
    }
    for (const dto of callNative(() => file.getImports())) {
        const importType = dto.isNamespace ? ImportType.NAMESPACE_IMPORT : dto.isDefault ? ImportType.IDENTIFIER_IMPORT : ImportType.NAMED_IMPORTS_IMPORT;
        const info = new ImportInfo();
        info.build(dto.name, importType, dto.from ?? '', new FullPosition(dto.position.firstLine, dto.position.firstCol, dto.position.lastLine, dto.position.lastCol), 0, dto.isDefault ? 'default' : dto.originName);
        info.setDeclaringArkFile(arkFile);
        arkFile.addImportInfo(info);
    }
    const builtClasses = new Map<number, ArkClass>();
    for (const cls of callNative(() => file.getClassesDirectly())) {
        builtClasses.set(cls.id, buildClass(projectName, arkFile, cls));
    }
    const namespaceByPath = new Map<string, import('./binding').NativeNamespace>();
    const collectNamespaces = (namespace: import('./binding').NativeNamespace): void => {
        const signature = callNative(() => namespace.getSignatureText());
        const path = signature.includes(': ') ? signature.slice(signature.indexOf(': ') + 2) : namespace.name;
        if (!namespaceByPath.has(path)) {
            namespaceByPath.set(path, namespace);
        }
        for (const child of callNative(() => namespace.getNamespaces())) {
            collectNamespaces(child);
        }
    };
    for (const namespace of callNative(() => file.getNamespaces())) {
        collectNamespaces(namespace);
    }
    const namespaceObjects = new Map<string, ArkNamespace>();
    const orderedPaths = Array.from(namespaceByPath.keys()).sort((left, right) => left.split('.').length - right.split('.').length);
    for (const path of orderedPaths) {
        const namespace = namespaceByPath.get(path)!;
        const segments = path.split('.');
        const name = segments[segments.length - 1];
        const parentPath = segments.slice(0, -1).join('.');
        const parent = parentPath === '' ? undefined : namespaceObjects.get(parentPath);
        const proposed = parent === undefined
            ? new NamespaceSignature(name, arkFile.getFileSignature())
            : new NamespaceSignature(name, arkFile.getFileSignature(), parent.getSignature());
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const namespaceSigId = registry.namespaceSigCanonicalizer.getOrCreateId(proposed);
        const signature = registry.namespaceSigCanonicalizer.get(namespaceSigId) ?? proposed;
        const arkNamespace = new ArkNamespace(arkFile.getFileSigID(), parent?.getNamespaceSigID(), signature);
        const namespacePositions = callNative(() => namespace.getOriginFullPositions());
        if (namespacePositions.length > 0) {
            arkNamespace.setOriginFullPositions(
                namespacePositions.map(position => new FullPosition(position.firstLine, position.firstCol, position.lastLine, position.lastCol)),
            );
        }
        if (parent === undefined) {
            arkFile.addNamespace(arkNamespace);
        } else {
            parent.addNamespace(arkNamespace);
        }
        namespaceObjects.set(path, arkNamespace);
        for (const cls of callNative(() => namespace.getClasses())) {
            const arkClass = buildClass(projectName, arkFile, cls, signature);
            builtClasses.set(cls.id, arkClass);
            arkNamespace.addArkClass(arkClass);
        }
        const namespaceDefault = callNative(() => namespace.getDefaultClass());
        if (namespaceDefault !== null && !builtClasses.has(namespaceDefault.id)) {
            const arkClass = buildClass(projectName, arkFile, namespaceDefault, signature);
            builtClasses.set(namespaceDefault.id, arkClass);
            arkNamespace.addArkClass(arkClass);
            arkNamespace.setDefaultClass(arkClass);
        }
    }
    const nativeDefaultClass = callNative(() => file.getDefaultClass());
    if (nativeDefaultClass) {
        const defaultClass = builtClasses.get(nativeDefaultClass.id) ?? buildClass(projectName, arkFile, nativeDefaultClass);
        arkFile.setDefaultClass(defaultClass);
    }
    return arkFile;
}

export function refreshMirrorSignatures(scene: Scene, nativeScene: { getFiles(): NativeFile[]; getFileJson(id: number): string | null; getFileStmtPositions(id: number): StmtPositionDto[] }): number {
    let refreshed = 0;
    for (const file of callNative(() => nativeScene.getFiles())) {
        const raw = callNative(() => nativeScene.getFileJson(file.id));
        if (raw === null) {
            continue;
        }
        const arkFile = scene.getFiles().find(candidate => candidate.getName() === file.name);
        if (arkFile === undefined) {
            continue;
        }
        const dto = JSON.parse(raw) as ArkFileDto;
        const visit = (classDto: ClassDto): void => {
            const arkClass = arkFile.getClassWithName(classDto.signature.name);
            if (arkClass === null) {
                return;
            }
            const used = new Set<string>();
            for (const methodDto of classDto.methods) {
                const key = `${methodDto.signature.name}#${methodDto.signature.parameters.length}`;
                if (used.has(key)) {
                    continue;
                }
                const method = arkClass.getMethods().find(candidate =>
                    candidate.getName() === methodDto.signature.name && candidate.getParameters().length === methodDto.signature.parameters.length && !used.has(`${candidate.getName()}#${candidate.getParameters().length}`)
                );
                if (method === undefined) {
                    continue;
                }
                let refreshedSignature = deserializeMethodSignature(methodDto.signature);
                if (method.getSignature().getMethodSubSignature().isStatic()) {
                    const sub = refreshedSignature.getMethodSubSignature();
                    const classId = SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.getOrCreateId(refreshedSignature.getDeclaringClassSignature());
                    refreshedSignature = new MethodSignature(classId, new MethodSubSignature(sub.getMethodName(), sub.getParameters(), sub.getReturnTypeID(), true));
                }
                if (method.getSignature().equals(refreshedSignature)) {
                    continue;
                }
                used.add(key);
                method.setImplementationSignature(refreshedSignature);
                arkClass.addMethod(method);
                refreshed += 1;
            }
        };
        for (const classDto of dto.classes) {
            visit(classDto);
        }
        for (const namespaceDto of dto.namespaces) {
            for (const classDto of namespaceDto.classes) {
                visit(classDto);
            }
        }
    }
    return refreshed;
}

export function refreshHydratedBodies(scene: Scene, nativeScene: { getFiles(): NativeFile[]; getFileJson(id: number): string | null; getFileStmtPositions(id: number): StmtPositionDto[] }): number {
    let hydrated = 0;
    for (const file of callNative(() => nativeScene.getFiles())) {
        const arkFile = scene.getFiles().find(candidate => candidate.getName() === file.name);
        if (arkFile === undefined) {
            continue;
        }
        const positions = callNative(() => nativeScene.getFileStmtPositions(file.id));
        hydrated += hydrateFileBodies(arkFile, callNative(() => nativeScene.getFileJson(file.id)), true, positions);
        if (typeof file.getFileJsDoc === 'function') {
            applyJsDoc(arkFile, callNative(() => file.getFileJsDoc()));
        }
    }
    return hydrated;
}

function applyTopologicalFileOrder(scene: Scene, nativeScene: { getFiles(): NativeFile[] }, projectName: string): void {
    const files = callNative(() => nativeScene.getFiles());
    const byName = new Map<string, NativeFile>();
    for (const file of files) {
        byName.set(file.name, file);
    }
    const orderedIds: number[] = [];
    const visited = new Set<number>();
    const visit = (file: NativeFile): void => {
        if (visited.has(file.id)) {
            return;
        }
        visited.add(file.id);
        for (const importDto of callNative(() => file.getImports())) {
            const from = importDto.from;
            if (from === undefined || !from.startsWith('.')) {
                continue;
            }
            const base = path.posix.basename(from);
            for (const suffix of ['.ets', '.ts', '.js']) {
                const name = base.endsWith(suffix) ? base : `${base}${suffix}`;
                const target = byName.get(name);
                if (target !== undefined) {
                    visit(target);
                }
            }
        }
        const arkFile = scene.getFiles().find(candidate => candidate.getName() === file.name);
        if (arkFile !== undefined) {
            orderedIds.push(arkFile.getFileSigID());
        }
    };
    for (const file of files) {
        visit(file);
    }
    if (orderedIds.length === files.length) {
        scene.setBuiltFileOrderForNative(orderedIds);
    }
}

function attachComponentViewTrees(scene: Scene): void {
    for (const arkClass of scene.getClasses()) {
        if (!arkClass.hasComponentDecorator() || arkClass.hasViewTree()) {
            continue;
        }
        const build = arkClass.getMethodWithName('build');
        if (build !== null && build !== undefined && build.getCfg() !== undefined) {
            arkClass.setViewTree(buildViewTree(build));
        }
    }
}

function linkClassHeritage(scene: Scene): void {
    for (const arkClass of scene.getClasses()) {
        const namespace = arkClass.getDeclaringArkNamespace();
        const superName = arkClass.getSuperClassName();
        const names = [superName, ...arkClass.getImplementedInterfaceNames()].filter(name => name !== '');
        for (const name of names) {
            const local = namespace?.getClassWithName(name) ?? null;
            if (local !== null && local !== undefined) {
                arkClass.addHeritageClassNameWithInfo(name, { baseClass: local, isVirtual: false, access: 'private' });
                local.addExtendedClass(arkClass);
                continue;
            }
            arkClass.getHeritageClass(name);
        }
    }
}

export function nativeCoreEnabled(): boolean {
    return !legacyTsForced() && process.env[NATIVE_ENABLE_ENV] === '1';
}

export function buildSceneFromNative(
    scene: Scene,
    projectName: string,
    projectDir: string,
    ohosSdkHome?: string,
    sdks?: Array<{ moduleName?: string; name: string; path: string }>,
    options?: { sdkGlobalFolders?: string[] },
): NativeScene {
    const addon = loadNativeAddon();
    const nativeScene = new addon.NativeScene();
    const sdkInputs = sdks?.map(sdk => ({ name: sdk.name, path: sdk.path, moduleName: sdk.moduleName ?? null }));
    const sceneOptionsForNative = scene.getOptions();
    const optionsJson = JSON.stringify({
        sdkGlobalFolders: options?.sdkGlobalFolders ?? [],
        enableJSDoc: sceneOptionsForNative.enableJSDoc ?? false,
        enableLeadingComments: sceneOptionsForNative.enableLeadingComments ?? false,
        enableTrailingComments: sceneOptionsForNative.enableTrailingComments ?? false,
        blockOrder: true,
    });
    callNative(() => nativeScene.buildSceneFromProjectDir(projectDir, ohosSdkHome ?? null, sdkInputs ?? null, optionsJson));
    const globalFolders = options?.sdkGlobalFolders ?? [];
    const sceneOptions = scene.getOptions();
    for (const folder of globalFolders) {
        if (sceneOptions.sdkGlobalFolders !== undefined && !sceneOptions.sdkGlobalFolders.includes(folder)) {
            sceneOptions.sdkGlobalFolders.push(folder);
        }
    }
    for (const sdkFile of callNative(() => nativeScene.getSdkFiles())) {
        const arkFile = buildFile(projectName, scene, sdkFile);
        scene.addSdkArkFile(arkFile);
        SdkUtils.loadGlobalAPI(arkFile, SignatureCanonicalizerRegistry.getInstance().sdkGlobalMap);
        for (const field of arkFile.getDefaultClass().getFields()) {
            if (!field.getType() || field.getName().startsWith('#') || field.getName().startsWith('%')) {
                continue;
            }
            SdkUtils.loadAPI(new Local(field.getName(), field.getType()), SignatureCanonicalizerRegistry.getInstance().sdkGlobalMap);
        }
    }
    SignatureCanonicalizerRegistry.getInstance().markProjectFileBoundary();

    if (typeof nativeScene.getUnhandledFilePaths === 'function') {
        scene.addNativeUnhandledFilePaths(callNative(() => nativeScene.getUnhandledFilePaths()));
    }
    if (typeof nativeScene.getSyntaxErrorFilePaths === 'function') {
        scene.addNativeUnhandledFilePaths(callNative(() => nativeScene.getSyntaxErrorFilePaths()));
    }
    for (const projectFile of callNative(() => nativeScene.getFiles())) {
        const arkFile = buildFile(projectName, scene, projectFile);
        const positions = callNative(() => nativeScene.getFileStmtPositions(projectFile.id));
        hydrateFileBodies(arkFile, callNative(() => nativeScene.getFileJson(projectFile.id)), false, positions);
        if (typeof projectFile.getFileJsDoc === 'function') {
            applyJsDoc(arkFile, callNative(() => projectFile.getFileJsDoc()));
        }
        applyStmtComments(arkFile);
        scene.setFile(arkFile);
    }
    applyTopologicalFileOrder(scene, nativeScene, projectName);
    linkClassHeritage(scene);
    attachComponentViewTrees(scene);
    return nativeScene;
}
