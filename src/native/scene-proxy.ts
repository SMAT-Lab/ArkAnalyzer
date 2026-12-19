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
import { AbstractInvokeExpr } from '../core/base/Expr';
import { BasicBlock } from '../core/graph/BasicBlock';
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
import { ExportDto, ImportDto, NativeClass, NativeField, NativeFile, NativeMethod, NativeNamespace, NativeScene, StmtPositionDto, TypeDto } from './binding';
import { deserializeMethodSignature, deserializeStmtList, hydrateMethodBody, hydrateMethodBodyIfParsable } from '../save/json/JsonDeserialization';
import { FullPosition } from '../core/base/Position';
import { ModifierType } from '../core/model/ArkBaseModel';
import { Decorator } from '../core/base/Decorator';
import { buildViewTree } from '../core/graph/builder/ViewTreeBuilder';
import { ExportInfo } from '../core/model/ArkExport';
import { ImportInfo, ImportType } from '../core/model/ArkImport';
import { ArkFileDto, ClassDto, MethodBodyDto, MethodDto, NamespaceDto } from '../save/json/JsonDto';
import { SceneOptions } from '../Config';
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

const PRIMITIVE_TYPE_IDS: Record<string, () => number> = {
    AnyType: () => AnyType.getInstanceID(),
    BooleanType: () => BooleanType.getInstanceID(),
    NumberType: () => NumberType.getInstanceID(),
    BigIntType: () => BigIntType.getInstanceID(),
    StringType: () => StringType.getInstanceID(),
    NullType: () => NullType.getInstanceID(),
    UndefinedType: () => UndefinedType.getInstanceID(),
    VoidType: () => VoidType.getInstanceID(),
    NeverType: () => NeverType.getInstanceID(),
};

function internNamespacePath(registry: SignatureCanonicalizerRegistry, fileSig: FileSignature, namespacePath: string): NamespaceSignature {
    let parent: NamespaceSignature | undefined;
    for (const segment of namespacePath.split('.')) {
        const proposed = parent === undefined ? new NamespaceSignature(segment, fileSig) : new NamespaceSignature(segment, fileSig, parent);
        const namespaceSigId = registry.namespaceSigCanonicalizer.getOrCreateId(proposed);
        parent = registry.namespaceSigCanonicalizer.get(namespaceSigId) ?? proposed;
    }
    return parent!;
}

function classTypeIdFromDto(projectName: string, dto: TypeDto): number {
    if (dto.declaringFile === undefined || dto.declaringFile === '') {
        return dto.name === '' ? UnknownType.getInstanceID() : UnclearReferenceType.getOrCreate(dto.name);
    }
    const registry = SignatureCanonicalizerRegistry.getInstance();
    const fileSig = new FileSignature(dto.declaringProject ?? projectName, dto.declaringFile);
    const fileId = registry.fileSigCanonicalizer.getOrCreateId(fileSig);
    const classId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature(dto.name, fileId));
    const genericIds = dto.typeParameters?.map(member => typeIdFromDto(projectName, member));
    if (dto.declaringNamespace !== undefined && dto.declaringNamespace !== '') {
        const parent = internNamespacePath(registry, fileSig, dto.declaringNamespace);
        const nsClassId = registry.classSigCanonicalizer.getOrCreateId(new ClassSignature(dto.name, fileId, parent.getNamespaceSigID()));
        return ClassType.getOrCreate(registry.classSigCanonicalizer.get(nsClassId)!, genericIds);
    }
    const classSig = registry.classSigCanonicalizer.get(classId)!;
    return ClassType.getOrCreate(classSig, genericIds);
}

function functionTypeIdFromDto(projectName: string, dto: TypeDto): number {
    if (dto.functionSignature === undefined || dto.functionSignature === null) {
        return UnknownType.getInstanceID();
    }
    const signature = deserializeMethodSignature(JSON.parse(dto.functionSignature) as never);
    const genericIds = dto.typeParameters?.map(member => typeIdFromDto(projectName, member));
    return FunctionType.getOrCreate(signature, genericIds);
}

function arrayTypeIdFromDto(projectName: string, dto: TypeDto): number {
    const element = dto.elementTypes?.[0];
    const baseId = element === undefined ? UnknownType.getInstanceID() : typeIdFromDto(projectName, element);
    return ArrayType.getOrCreate(baseId, dto.dimensions ?? 1, dto.readonly ?? undefined);
}

function unionOrIntersectionTypeIdFromDto(projectName: string, dto: TypeDto): number {
    const ids = (dto.elementTypes ?? []).map(element => typeIdFromDto(projectName, element));
    if (ids.length === 0) {
        return UnknownType.getInstanceID();
    }
    return dto.kind === 'UnionType' ? UnionType.getOrCreate(ids) : IntersectionType.getOrCreate(ids);
}

function tupleTypeIdFromDto(projectName: string, dto: TypeDto): number {
    const ids = (dto.elementTypes ?? []).map(element => typeIdFromDto(projectName, element));
    return TupleType.getOrCreate(ids, dto.readonly ?? undefined);
}

function unclearReferenceTypeIdFromDto(projectName: string, dto: TypeDto): number {
    const genericIds = dto.typeParameters?.map(member => typeIdFromDto(projectName, member));
    return dto.name === '' ? UnknownType.getInstanceID() : UnclearReferenceType.getOrCreate(dto.name, genericIds);
}

function genericTypeIdFromDto(dto: TypeDto): number {
    return dto.name === '' ? UnknownType.getInstanceID() : GenericType.getOrCreate(dto.name);
}

function typeIdFromDto(projectName: string, dto: TypeDto): number {
    const primitive = PRIMITIVE_TYPE_IDS[dto.kind];
    if (primitive !== undefined) {
        return primitive();
    }
    switch (dto.kind) {
        case 'ClassType':
            return classTypeIdFromDto(projectName, dto);
        case 'FunctionType':
            return functionTypeIdFromDto(projectName, dto);
        case 'ArrayType':
            return arrayTypeIdFromDto(projectName, dto);
        case 'UnionType':
        case 'IntersectionType':
            return unionOrIntersectionTypeIdFromDto(projectName, dto);
        case 'TupleType':
            return tupleTypeIdFromDto(projectName, dto);
        case 'UnclearReferenceType':
            return unclearReferenceTypeIdFromDto(projectName, dto);
        case 'GenericType':
            return genericTypeIdFromDto(dto);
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
        arkMethod.setDeclareOriginFullPositions(
            declarePositions.map(position => new FullPosition(position.firstLine, position.firstCol, position.lastLine, position.lastCol))
        );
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
    const fieldSig = new FieldSignature(
        field.name,
        classSigId,
        typeIdFromDto(projectName, dto),
        callNative(() => field.isStatic())
    );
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
    const classSig =
        namespaceSignature === undefined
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

function groupPositionsByMethod(positions: StmtPositionDto[]): Map<string, StmtPositionDto[]> {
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
    return byMethod;
}

function indexStmtPositions(entries: StmtPositionDto[]): Map<string, StmtPositionDto> {
    const byIndex = new Map<string, StmtPositionDto>();
    for (const entry of entries) {
        byIndex.set(`${entry.blockIndex}:${entry.stmtIndex}`, entry);
    }
    return byIndex;
}

function applyMethodPositions(arkFile: ArkFile, method: ArkMethod, entries: StmtPositionDto[]): void {
    const cfg = method.getCfg();
    if (cfg === undefined) {
        return;
    }
    const byIndex = indexStmtPositions(entries);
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

function applyStmtPositions(arkFile: ArkFile, positions: StmtPositionDto[]): void {
    if (positions.length === 0) {
        return;
    }
    const byMethod = groupPositionsByMethod(positions);
    for (const arkClass of arkFile.getClasses()) {
        for (const method of arkClass.getMethods()) {
            const entries = byMethod.get(methodKey(arkClass.getName(), method.getName(), method.getParameters().length));
            if (entries === undefined) {
                continue;
            }
            applyMethodPositions(arkFile, method, entries);
        }
    }
}

const pendingExportLocalsByFile = new WeakMap<ArkFile, Array<{ info: ExportInfo; name: string }>>();

function collectClassMethodBodies(classDto: ClassDto, methodsByKey: Map<string, MethodBodyDto>): void {
    for (const methodDto of classDto.methods) {
        if (methodDto.body === undefined) {
            continue;
        }
        methodsByKey.set(methodKey(classDto.signature.name, methodDto.signature.name, methodDto.signature.parameters.length), methodDto.body);
    }
}

function collectNamespaceMethodBodies(namespaceDto: NamespaceDto, methodsByKey: Map<string, MethodBodyDto>): void {
    for (const classDto of namespaceDto.classes) {
        collectClassMethodBodies(classDto, methodsByKey);
    }
    for (const child of namespaceDto.namespaces ?? []) {
        collectNamespaceMethodBodies(child, methodsByKey);
    }
}

function collectMethodBodies(dto: ArkFileDto): Map<string, MethodBodyDto> {
    const methodsByKey = new Map<string, MethodBodyDto>();
    for (const classDto of dto.classes) {
        collectClassMethodBodies(classDto, methodsByKey);
    }
    for (const namespaceDto of dto.namespaces) {
        collectNamespaceMethodBodies(namespaceDto, methodsByKey);
    }
    return methodsByKey;
}

function hydrateMethod(method: ArkMethod, bodyDto: MethodBodyDto, overwriteBodies: boolean): boolean {
    if (overwriteBodies) {
        return hydrateMethodBodyIfParsable(method, bodyDto);
    }
    hydrateMethodBody(method, bodyDto);
    return true;
}

function hydrateClassBodies(arkFile: ArkFile, methodsByKey: Map<string, MethodBodyDto>, overwriteBodies: boolean): number {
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
            if (hydrateMethod(method, bodyDto, overwriteBodies)) {
                hydrated += 1;
            }
        }
    }
    return hydrated;
}

function resolvePendingExportLocals(arkFile: ArkFile): void {
    for (const pending of pendingExportLocalsByFile.get(arkFile) ?? []) {
        const local = arkFile.getDefaultClass().getMethodWithName('%dflt')?.getBody()?.getLocals().get(pending.name);
        if (local !== undefined) {
            pending.info.setArkExport(local);
        }
    }
}

function hydrateFileBodies(arkFile: ArkFile, rawJson: string | null, overwriteBodies: boolean = false, positions: StmtPositionDto[] = []): number {
    if (rawJson === null) {
        return 0;
    }
    const dto = JSON.parse(rawJson) as ArkFileDto;
    const methodsByKey = collectMethodBodies(dto);
    const hydrated = hydrateClassBodies(arkFile, methodsByKey, overwriteBodies);
    resolvePendingExportLocals(arkFile);
    applyStmtPositions(arkFile, positions);
    alignSdkInvokeSignatures(arkFile);
    return hydrated;
}

function alignInvokeSignature(invoke: AbstractInvokeExpr, scene: Scene): void {
    const signature = invoke.getMethodSignature();
    const declaringClass = scene.getClass(signature.getDeclaringClassSignature());
    if (declaringClass === null || declaringClass.getDeclaringArkFile()?.isProjectFile() !== false) {
        return;
    }
    if (declaringClass.getMethod(signature) !== null) {
        return;
    }
    const subSignature = signature.getMethodSubSignature();
    const parameterCount = subSignature.getParameters().length;
    const candidate = declaringClass
        .getMethods()
        .find(item => item.getName() === subSignature.getMethodName() && item.getParameters().length === parameterCount);
    if (candidate !== undefined) {
        invoke.setMethodSignature(candidate.getSignature());
    }
}

function alignMethodInvokeSignatures(method: ArkMethod, scene: Scene): void {
    const cfg = method.getCfg();
    if (cfg === undefined) {
        return;
    }
    for (const stmt of cfg.getStmts()) {
        const invoke = stmt.getInvokeExpr?.();
        if (invoke !== undefined) {
            alignInvokeSignature(invoke, scene);
        }
    }
}

function alignSdkInvokeSignatures(arkFile: ArkFile): void {
    const scene = arkFile.getScene();
    if (scene === undefined) {
        return;
    }
    for (const arkClass of arkFile.getClasses()) {
        for (const method of arkClass.getMethods()) {
            alignMethodInvokeSignatures(method, scene);
        }
    }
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
            const method = arkClass
                ?.getMethods()
                .find(candidate => candidate.getName() === entry.name && candidate.getParameters().length === (entry.parameterCount ?? 0));
            method?.setMetadata(ArkMetadataKind.JSDOC, metadata);
        }
    }
}

function lineStartOffsets(text: string): number[] {
    const offsets = [0];
    for (let index = 0; index < text.length; index++) {
        if (text.charCodeAt(index) === 10) {
            offsets.push(index + 1);
        }
    }
    return offsets;
}

function applyStmtComment(stmt: Stmt, previousEnd: number, sourceFile: ts.SourceFile, options: SceneOptions, text: string, offsets: number[]): number {
    const position = stmt.getOriginFullPosition();
    if (position === undefined || position.getFirstLine() <= 0) {
        return previousEnd;
    }
    const lineStart = offsets[position.getFirstLine() - 1] ?? 0;
    const lineEnd = offsets[position.getFirstLine()] ?? text.length;
    const semicolon = text.slice(lineStart, lineEnd).indexOf(';');
    const node = { pos: previousEnd, end: semicolon >= 0 ? lineStart + semicolon + 1 : lineEnd } as ohosTs.Node;
    IRUtils.setComments(stmt, node, sourceFile, options);
    return lineEnd;
}

function applyBlockComments(block: BasicBlock, sourceFile: ts.SourceFile, options: SceneOptions, text: string, offsets: number[]): void {
    let previousEnd = 0;
    for (const stmt of block.getStmts()) {
        previousEnd = applyStmtComment(stmt, previousEnd, sourceFile, options, text, offsets);
    }
}

function applyMethodComments(method: ArkMethod, sourceFile: ts.SourceFile, options: SceneOptions, text: string, offsets: number[]): void {
    const cfg = method.getCfg();
    if (cfg === undefined) {
        return;
    }
    for (const block of cfg.getBlocks()) {
        applyBlockComments(block, sourceFile, options, text, offsets);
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
    const offsets = lineStartOffsets(text);
    for (const arkClass of arkFile.getClasses()) {
        for (const method of arkClass.getMethods()) {
            applyMethodComments(method, sourceFile, options, text, offsets);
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

function createNativeArkFile(projectName: string, scene: Scene, file: NativeFile): NativeArkFile {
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
    return arkFile;
}

function buildExportInfo(arkFile: ArkFile, dto: ExportDto): ExportInfo {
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
    return builder.build();
}

function applyFileExports(arkFile: ArkFile, file: NativeFile): void {
    const pendingExportLocals: Array<{ info: ExportInfo; name: string }> = [];
    pendingExportLocalsByFile.set(arkFile, pendingExportLocals);
    for (const dto of callNative(() => file.getExports())) {
        const info = buildExportInfo(arkFile, dto);
        arkFile.addExportInfo(info);
        if (dto.arkExportKind === 'local' && dto.arkExportName !== '') {
            pendingExportLocals.push({ info, name: dto.arkExportName });
        }
    }
}

function importTypeOf(dto: ImportDto): ImportType {
    if (dto.isNamespace) {
        return ImportType.NAMESPACE_IMPORT;
    }
    return dto.isDefault ? ImportType.IDENTIFIER_IMPORT : ImportType.NAMED_IMPORTS_IMPORT;
}

function applyFileImports(arkFile: ArkFile, file: NativeFile): void {
    for (const dto of callNative(() => file.getImports())) {
        const info = new ImportInfo();
        info.build(
            dto.name,
            importTypeOf(dto),
            dto.from ?? '',
            new FullPosition(dto.position.firstLine, dto.position.firstCol, dto.position.lastLine, dto.position.lastCol),
            0,
            dto.isDefault ? 'default' : dto.originName
        );
        info.setDeclaringArkFile(arkFile);
        arkFile.addImportInfo(info);
    }
}

function buildDirectClasses(projectName: string, arkFile: ArkFile, file: NativeFile): Map<number, ArkClass> {
    const builtClasses = new Map<number, ArkClass>();
    for (const cls of callNative(() => file.getClassesDirectly())) {
        builtClasses.set(cls.id, buildClass(projectName, arkFile, cls));
    }
    return builtClasses;
}

function collectNamespaceByPath(namespace: NativeNamespace, namespaceByPath: Map<string, NativeNamespace>): void {
    const signature = callNative(() => namespace.getSignatureText());
    const path = signature.includes(': ') ? signature.slice(signature.indexOf(': ') + 2) : namespace.name;
    if (!namespaceByPath.has(path)) {
        namespaceByPath.set(path, namespace);
    }
    for (const child of callNative(() => namespace.getNamespaces())) {
        collectNamespaceByPath(child, namespaceByPath);
    }
}

function collectNamespaces(file: NativeFile): Map<string, NativeNamespace> {
    const namespaceByPath = new Map<string, NativeNamespace>();
    for (const namespace of callNative(() => file.getNamespaces())) {
        collectNamespaceByPath(namespace, namespaceByPath);
    }
    return namespaceByPath;
}

function createArkNamespace(arkFile: ArkFile, path: string, parent: ArkNamespace | undefined): ArkNamespace {
    const segments = path.split('.');
    const name = segments[segments.length - 1];
    const proposed =
        parent === undefined
            ? new NamespaceSignature(name, arkFile.getFileSignature())
            : new NamespaceSignature(name, arkFile.getFileSignature(), parent.getSignature());
    const registry = SignatureCanonicalizerRegistry.getInstance();
    const namespaceSigId = registry.namespaceSigCanonicalizer.getOrCreateId(proposed);
    const signature = registry.namespaceSigCanonicalizer.get(namespaceSigId) ?? proposed;
    return new ArkNamespace(arkFile.getFileSigID(), parent?.getNamespaceSigID(), signature);
}

function applyNamespacePositions(arkNamespace: ArkNamespace, namespace: NativeNamespace): void {
    const namespacePositions = callNative(() => namespace.getOriginFullPositions());
    if (namespacePositions.length > 0) {
        arkNamespace.setOriginFullPositions(
            namespacePositions.map(position => new FullPosition(position.firstLine, position.firstCol, position.lastLine, position.lastCol))
        );
    }
}

function addNamespaceClasses(
    projectName: string,
    arkFile: ArkFile,
    arkNamespace: ArkNamespace,
    namespace: NativeNamespace,
    signature: NamespaceSignature,
    builtClasses: Map<number, ArkClass>
): void {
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

function buildNamespaces(projectName: string, arkFile: ArkFile, file: NativeFile, builtClasses: Map<number, ArkClass>): void {
    const namespaceByPath = collectNamespaces(file);
    const namespaceObjects = new Map<string, ArkNamespace>();
    const orderedPaths = Array.from(namespaceByPath.keys()).sort((left, right) => left.split('.').length - right.split('.').length);
    for (const path of orderedPaths) {
        const namespace = namespaceByPath.get(path)!;
        const parentPath = path.split('.').slice(0, -1).join('.');
        const parent = parentPath === '' ? undefined : namespaceObjects.get(parentPath);
        const arkNamespace = createArkNamespace(arkFile, path, parent);
        applyNamespacePositions(arkNamespace, namespace);
        if (parent === undefined) {
            arkFile.addNamespace(arkNamespace);
        } else {
            parent.addNamespace(arkNamespace);
        }
        namespaceObjects.set(path, arkNamespace);
        addNamespaceClasses(projectName, arkFile, arkNamespace, namespace, arkNamespace.getSignature(), builtClasses);
    }
}

function buildFile(projectName: string, scene: Scene, file: NativeFile): ArkFile {
    const arkFile = createNativeArkFile(projectName, scene, file);
    applyFileExports(arkFile, file);
    applyFileImports(arkFile, file);
    const builtClasses = buildDirectClasses(projectName, arkFile, file);
    buildNamespaces(projectName, arkFile, file, builtClasses);
    const nativeDefaultClass = callNative(() => file.getDefaultClass());
    if (nativeDefaultClass) {
        const defaultClass = builtClasses.get(nativeDefaultClass.id) ?? buildClass(projectName, arkFile, nativeDefaultClass);
        arkFile.setDefaultClass(defaultClass);
    }
    return arkFile;
}

interface NativeSceneFiles {
    getFiles(): NativeFile[];
    getFileJson(id: number): string | null;
    getFileStmtPositions(id: number): StmtPositionDto[];
}

function refreshMirrorMethodSignature(arkClass: ArkClass, methodDto: MethodDto, used: Set<string>): boolean {
    const key = `${methodDto.signature.name}#${methodDto.signature.parameters.length}`;
    if (used.has(key)) {
        return false;
    }
    const method = arkClass
        .getMethods()
        .find(
            candidate =>
                candidate.getName() === methodDto.signature.name &&
                candidate.getParameters().length === methodDto.signature.parameters.length &&
                !used.has(`${candidate.getName()}#${candidate.getParameters().length}`)
        );
    if (method === undefined) {
        return false;
    }
    let refreshedSignature = deserializeMethodSignature(methodDto.signature);
    if (method.getSignature().getMethodSubSignature().isStatic()) {
        const sub = refreshedSignature.getMethodSubSignature();
        const classId = SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.getOrCreateId(refreshedSignature.getDeclaringClassSignature());
        refreshedSignature = new MethodSignature(classId, new MethodSubSignature(sub.getMethodName(), sub.getParameters(), sub.getReturnTypeID(), true));
    }
    if (method.getSignature().equals(refreshedSignature)) {
        return false;
    }
    used.add(key);
    method.setImplementationSignature(refreshedSignature);
    arkClass.addMethod(method);
    return true;
}

function refreshClassMirrorSignatures(arkFile: ArkFile, classDto: ClassDto): number {
    const arkClass = arkFile.getClassWithName(classDto.signature.name);
    if (arkClass === null) {
        return 0;
    }
    const used = new Set<string>();
    let refreshed = 0;
    for (const methodDto of classDto.methods) {
        if (refreshMirrorMethodSignature(arkClass, methodDto, used)) {
            refreshed += 1;
        }
    }
    return refreshed;
}

function refreshFileMirrorSignatures(scene: Scene, nativeScene: NativeSceneFiles, file: NativeFile): number {
    const raw = callNative(() => nativeScene.getFileJson(file.id));
    if (raw === null) {
        return 0;
    }
    const arkFile = scene.getFiles().find(candidate => candidate.getName() === file.name);
    if (arkFile === undefined) {
        return 0;
    }
    const dto = JSON.parse(raw) as ArkFileDto;
    let refreshed = 0;
    for (const classDto of dto.classes) {
        refreshed += refreshClassMirrorSignatures(arkFile, classDto);
    }
    for (const namespaceDto of dto.namespaces) {
        for (const classDto of namespaceDto.classes) {
            refreshed += refreshClassMirrorSignatures(arkFile, classDto);
        }
    }
    return refreshed;
}

export function refreshMirrorSignatures(scene: Scene, nativeScene: NativeSceneFiles): number {
    let refreshed = 0;
    for (const file of callNative(() => nativeScene.getFiles())) {
        refreshed += refreshFileMirrorSignatures(scene, nativeScene, file);
    }
    return refreshed;
}

export function refreshHydratedBodies(scene: Scene, nativeScene: NativeSceneFiles): number {
    let hydrated = 0;
    for (const file of callNative(() => nativeScene.getFiles())) {
        const arkFile = scene.getFiles().find(candidate => candidate.getName() === file.name);
        if (arkFile === undefined) {
            continue;
        }
        const positions = callNative(() => nativeScene.getFileStmtPositions(file.id));
        hydrated += hydrateFileBodies(
            arkFile,
            callNative(() => nativeScene.getFileJson(file.id)),
            true,
            positions
        );
        if (typeof file.getFileJsDoc === 'function') {
            applyJsDoc(
                arkFile,
                callNative(() => file.getFileJsDoc())
            );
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
        (scene as unknown as { builtFileOrder: number[] }).builtFileOrder = orderedIds.slice();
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

function nativeSceneOptionsJson(scene: Scene, options?: { sdkGlobalFolders?: string[] }): string {
    const sceneOptions = scene.getOptions();
    return JSON.stringify({
        sdkGlobalFolders: options?.sdkGlobalFolders ?? [],
        enableJSDoc: sceneOptions.enableJSDoc ?? false,
        enableLeadingComments: sceneOptions.enableLeadingComments ?? false,
        enableTrailingComments: sceneOptions.enableTrailingComments ?? false,
        blockOrder: true,
    });
}

function mergeGlobalFolders(scene: Scene, options?: { sdkGlobalFolders?: string[] }): void {
    const globalFolders = options?.sdkGlobalFolders ?? [];
    const sceneOptions = scene.getOptions();
    for (const folder of globalFolders) {
        if (sceneOptions.sdkGlobalFolders !== undefined && !sceneOptions.sdkGlobalFolders.includes(folder)) {
            sceneOptions.sdkGlobalFolders.push(folder);
        }
    }
}

function loadSdkFile(projectName: string, scene: Scene, sdkFile: NativeFile): void {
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

function collectUnhandledFilePaths(scene: Scene, nativeScene: NativeScene): void {
    const unhandledFilePaths = scene.getUnhandledFileSet();
    if (typeof nativeScene.getUnhandledFilePaths === 'function') {
        for (const filePath of callNative(() => nativeScene.getUnhandledFilePaths())) {
            unhandledFilePaths.add(filePath);
        }
    }
    if (typeof nativeScene.getSyntaxErrorFilePaths === 'function') {
        for (const filePath of callNative(() => nativeScene.getSyntaxErrorFilePaths())) {
            unhandledFilePaths.add(filePath);
        }
    }
}

function buildProjectFile(projectName: string, scene: Scene, nativeScene: NativeScene, projectFile: NativeFile): void {
    const arkFile = buildFile(projectName, scene, projectFile);
    const positions = callNative(() => nativeScene.getFileStmtPositions(projectFile.id));
    hydrateFileBodies(
        arkFile,
        callNative(() => nativeScene.getFileJson(projectFile.id)),
        false,
        positions
    );
    if (typeof projectFile.getFileJsDoc === 'function') {
        applyJsDoc(
            arkFile,
            callNative(() => projectFile.getFileJsDoc())
        );
    }
    applyStmtComments(arkFile);
    scene.setFile(arkFile);
}

export function buildSceneFromNative(
    scene: Scene,
    projectName: string,
    projectDir: string,
    ohosSdkHome?: string,
    sdks?: Array<{ moduleName?: string; name: string; path: string }>,
    options?: { sdkGlobalFolders?: string[] }
): NativeScene {
    const addon = loadNativeAddon();
    const nativeScene = new addon.NativeScene();
    const sdkInputs = sdks?.map(sdk => ({ name: sdk.name, path: sdk.path, moduleName: sdk.moduleName ?? null }));
    callNative(() => nativeScene.buildSceneFromProjectDir(projectDir, ohosSdkHome ?? null, sdkInputs ?? null, nativeSceneOptionsJson(scene, options)));
    mergeGlobalFolders(scene, options);
    for (const sdkFile of callNative(() => nativeScene.getSdkFiles())) {
        loadSdkFile(projectName, scene, sdkFile);
    }
    SignatureCanonicalizerRegistry.getInstance().markProjectFileBoundary();
    collectUnhandledFilePaths(scene, nativeScene);
    for (const projectFile of callNative(() => nativeScene.getFiles())) {
        buildProjectFile(projectName, scene, nativeScene, projectFile);
    }
    applyTopologicalFileOrder(scene, nativeScene, projectName);
    linkClassHeritage(scene);
    attachComponentViewTrees(scene);
    return nativeScene;
}
