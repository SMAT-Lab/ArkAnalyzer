/*
 * Copyright (c) 2024-2026 Huawei Device Co., Ltd.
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

import { ArkField, FieldCategory } from '../ArkField';
import { ArkFile } from '../ArkFile';
import { ArkMethod } from '../ArkMethod';
import { ArkNamespace } from '../ArkNamespace';
import Logger, { LOG_MODULE_TYPE } from '../../../utils/logger';
import ts, { ClassElement, EnumMember, ParameterDeclaration, TypeElement } from 'ohos-typescript';
import { ArkClass, ClassCategory } from '../ArkClass';
import {
    buildArkMethodFromArkClass,
    buildDefaultArkMethodFromArkClass,
    checkAndUpdateMethod,
    createInitMethodEntryBlock,
    finalizeInitMethod,
} from './ArkMethodBuilder';
import { buildDecorators, buildHeritageClauses, buildModifiers, buildTypeParameters, tsNode2Type, unifyDeclaredTypeWithInitializer } from './builderUtils';
import { cloneText } from '../../common/StringUtils';
import { buildIndexSignature2ArkField, buildProperty2ArkField } from './ArkFieldBuilder';
import { ArkIRTransformer, DummyStmt } from '../../common/ArkIRTransformer';
import { ArkAssignStmt, ArkInvokeStmt, Stmt } from '../../base/Stmt';
import { BasicBlock } from '../../graph/BasicBlock';
import { ArkInstanceFieldRef } from '../../base/Ref';
import {
    ANONYMOUS_CLASS_DELIMITER,
    ANONYMOUS_CLASS_PREFIX,
    DEFAULT_ARK_CLASS_NAME,
    INSTANCE_INIT_METHOD_NAME,
    NESTED_CLASS_METHOD_DELIMITER,
    STATIC_BLOCK_METHOD_NAME_PREFIX,
    STATIC_INIT_METHOD_NAME,
} from '../../common/Const';
import { IRUtils } from '../../common/IRUtils';
import { ClassSignature, EMPTY_METHOD_PARAMETERS, FieldSignature, MethodSignature, MethodSubSignature } from '../ArkSignature';
import { ArkSignatureBuilder } from './ArkSignatureBuilder';
import { FullPosition, setLineCol } from '../../base/Position';
import { resolveChild, UnknownType, VoidType } from '../../base/Type';
import { BodyBuilder } from './BodyBuilder';
import { ArkNormalBinopExpr, ArkStaticInvokeExpr, NormalBinaryOperator } from '../../base/Expr';
import { ModifierType } from '../ArkBaseModel';
import { Value } from '../../base/Value';
import { NumberConstant } from '../../base/Constant';
import { ValueUtil } from '../../common/ValueUtil';
import { Local } from '../../base/Local';
import { ArkMetadataKind, EnumInitTypeUserMetadata } from '../ArkMetadata';
import { SignatureCanonicalizerRegistry } from '../../common/SignatureCanonicalizerRegistry';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ArkClassBuilder');

export type ClassLikeNode =
    | ts.ClassDeclaration
    | ts.InterfaceDeclaration
    | ts.EnumDeclaration
    | ts.ClassExpression
    | ts.TypeLiteralNode
    | ts.StructDeclaration
    | ts.ObjectLiteralExpression;

type ClassLikeNodeWithMethod =
    | ts.ClassDeclaration
    | ts.InterfaceDeclaration
    | ts.EnumDeclaration
    | ts.ClassExpression
    | ts.TypeLiteralNode
    | ts.StructDeclaration;

function newGenClassName(declaringName: string, declaringInstance: ArkFile | ArkNamespace | ArkMethod): string {
    if (!declaringName) {
        let num: number;
        if (declaringInstance instanceof ArkFile) {
            num = declaringInstance.getAnonymousClassNumber();
        } else if (declaringInstance instanceof ArkNamespace) {
            num = declaringInstance.getAnonymousClassNumber();
        } else {
            num = declaringInstance.getDeclaringArkFile().getAnonymousClassNumber();
        }
        declaringName = ANONYMOUS_CLASS_PREFIX + num;
    }
    let suffix = '';
    if (declaringInstance instanceof ArkMethod) {
        const methodClass = declaringInstance.getDeclaringArkClass().getName();
        const methodName = declaringInstance.getName();
        suffix = `${ANONYMOUS_CLASS_DELIMITER}${methodClass}${NESTED_CLASS_METHOD_DELIMITER}${methodName}`;
    }
    return declaringName + suffix;
}

export function buildClassSignature(node: ClassLikeNode, declaringInstance: ArkFile | ArkNamespace | ArkMethod): ClassSignature {
    let className: string;
    if (ts.isTypeLiteralNode(node) || ts.isObjectLiteralExpression(node)) {
        className = '';
    } else {
        className = newGenClassName(node.name ? cloneText(node.name.text) : '', declaringInstance);
    }

    let declaringFileID: number;
    let declaringNsID: number | undefined;
    if (declaringInstance instanceof ArkFile) {
        declaringFileID = declaringInstance.getFileSigID();
    } else if (declaringInstance instanceof ArkNamespace) {
        declaringFileID = declaringInstance.getDeclaringFileID();
        declaringNsID = declaringInstance.getNamespaceSigID();
    } else {
        declaringFileID = declaringInstance.getDeclaringArkFileID();
    }
    return new ClassSignature(className, declaringFileID, declaringNsID);
}

export function buildDefaultArkClassFromArkFile(defaultClass: ArkClass, astRoot: ts.SourceFile): void {
    defaultClass.setCategory(ClassCategory.CLASS);
    buildDefaultArkClass(defaultClass, astRoot);
}

export function buildNormalArkClassFromArkMethod(clsNode: ClassLikeNode, cls: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): void {
    const namespace = cls.getDeclaringArkNamespace();
    if (namespace) {
        buildNormalArkClassFromArkNamespace(clsNode, cls, sourceFile, declaringMethod);
        namespace.addArkClass(cls);
    } else {
        buildNormalArkClassFromArkFile(clsNode, cls.getDeclaringArkFile(), cls, sourceFile, declaringMethod);
    }
}

export function buildNormalArkClassFromArkFile(
    clsNode: ClassLikeNode,
    arkFile: ArkFile,
    cls: ArkClass,
    sourceFile: ts.SourceFile,
    declaringMethod?: ArkMethod
): void {
    const { line, character } = ts.getLineAndCharacterOfPosition(sourceFile, clsNode.getStart(sourceFile));
    const endPos = ts.getLineAndCharacterOfPosition(sourceFile, clsNode.getEnd());
    cls.setOriginPositionPacked(setLineCol(line + 1, character + 1), setLineCol(endPos.line + 1, endPos.character + 1));

    buildNormalArkClass(clsNode, cls, sourceFile, declaringMethod);
    arkFile.addArkClass(cls);
}

export function buildNormalArkClassFromArkNamespace(
    clsNode: ClassLikeNode,
    cls: ArkClass,
    sourceFile: ts.SourceFile,
    declaringMethod?: ArkMethod
): void {
    const { line, character } = ts.getLineAndCharacterOfPosition(sourceFile, clsNode.getStart(sourceFile));
    const endPos = ts.getLineAndCharacterOfPosition(sourceFile, clsNode.getEnd());
    cls.setOriginPositionPacked(setLineCol(line + 1, character + 1), setLineCol(endPos.line + 1, endPos.character + 1));

    buildNormalArkClass(clsNode, cls, sourceFile, declaringMethod);
}

export function buildDefaultArkClass(cls: ArkClass, sourceFile: ts.SourceFile, node?: ts.ModuleDeclaration): void {
    const defaultArkClassSignature = new ClassSignature(DEFAULT_ARK_CLASS_NAME, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(defaultArkClassSignature);

    genDefaultArkMethod(cls, sourceFile, node);
}

function genDefaultArkMethod(cls: ArkClass, sourceFile: ts.SourceFile, node?: ts.ModuleDeclaration): void {
    let defaultMethod = new ArkMethod(cls.getClassSigID());
    buildDefaultArkMethodFromArkClass(defaultMethod, sourceFile, node);
    cls.setDefaultArkMethod(defaultMethod);
}

export function buildNormalArkClass(clsNode: ClassLikeNode, cls: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): void {
    switch (clsNode.kind) {
        case ts.SyntaxKind.StructDeclaration:
            buildStruct2ArkClass(clsNode, cls, sourceFile, declaringMethod);
            break;
        case ts.SyntaxKind.ClassDeclaration:
            buildClass2ArkClass(clsNode, cls, sourceFile, declaringMethod);
            break;
        case ts.SyntaxKind.ClassExpression:
            buildClass2ArkClass(clsNode, cls, sourceFile, declaringMethod);
            break;
        case ts.SyntaxKind.InterfaceDeclaration:
            buildInterface2ArkClass(clsNode, cls, sourceFile, declaringMethod);
            break;
        case ts.SyntaxKind.EnumDeclaration:
            buildEnum2ArkClass(clsNode, cls, sourceFile, declaringMethod);
            break;
        case ts.SyntaxKind.TypeLiteral:
            buildTypeLiteralNode2ArkClass(clsNode, cls, sourceFile, declaringMethod);
            break;
        case ts.SyntaxKind.ObjectLiteralExpression:
            buildObjectLiteralExpression2ArkClass(clsNode, cls, sourceFile, declaringMethod);
            break;
        default:
    }
    IRUtils.setComments(cls, clsNode, sourceFile, cls.getDeclaringArkFile().getScene().getOptions());
}

export function init4InstanceInitMethod(cls: ArkClass): void {
    const methodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(INSTANCE_INIT_METHOD_NAME);
    methodSubSignature.setReturnTypeID(VoidType.getInstanceID());
    const methodSignature = new MethodSignature(cls.getClassSigID(), methodSubSignature);
    const instanceInit = new ArkMethod(cls.getClassSigID(), methodSignature);
    instanceInit.setIsGeneratedFlag(true);
    instanceInit.setImplOriginPositionPacked(FullPosition.DEFAULT.getFirstPacked(), FullPosition.DEFAULT.getLastPacked());

    checkAndUpdateMethod(instanceInit, cls);
    cls.addMethod(instanceInit);
    cls.setInstanceInitMethod(instanceInit);
}

export function init4StaticInitMethod(cls: ArkClass): void {
    const methodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(STATIC_INIT_METHOD_NAME);
    methodSubSignature.setReturnTypeID(VoidType.getInstanceID());
    const methodSignature = new MethodSignature(cls.getClassSigID(), methodSubSignature);
    const staticInit = new ArkMethod(cls.getClassSigID(), methodSignature);
    staticInit.setIsGeneratedFlag(true);
    staticInit.setModifiers(ModifierType.STATIC);
    staticInit.setImplOriginPositionPacked(FullPosition.DEFAULT.getFirstPacked(), FullPosition.DEFAULT.getLastPacked());

    checkAndUpdateMethod(staticInit, cls);
    cls.addMethod(staticInit);
    cls.setStaticInitMethod(staticInit);
}

function buildStruct2ArkClass(clsNode: ts.StructDeclaration, cls: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): void {
    const className = genClassName(clsNode.name ? cloneText(clsNode.name.text) : '', cls, declaringMethod);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    if (clsNode.typeParameters) {
        cls.setGenericsTypes(buildTypeParameters(clsNode.typeParameters, sourceFile, cls));
    }

    initHeritage(buildHeritageClauses(clsNode.heritageClauses, sourceFile), cls);

    cls.setModifiers(buildModifiers(clsNode));
    cls.setDecorators(buildDecorators(clsNode, sourceFile));
    registerCustomComponentIfNeeded(cls);

    cls.setCategory(ClassCategory.STRUCT);
    init4InstanceInitMethod(cls);
    init4StaticInitMethod(cls);
    buildArkClassMembers(clsNode, cls, sourceFile);
}

function buildClass2ArkClass(clsNode: ts.ClassDeclaration | ts.ClassExpression, cls: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): void {
    if (!cls.getSignature()) {
        const className = genClassName(clsNode.name ? cloneText(clsNode.name.text) : '', cls, declaringMethod);
        const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
        cls.setSignature(classSignature);
    }

    if (clsNode.typeParameters) {
        cls.setGenericsTypes(buildTypeParameters(clsNode.typeParameters, sourceFile, cls));
    }

    initHeritage(buildHeritageClauses(clsNode.heritageClauses, sourceFile), cls);

    cls.setModifiers(buildModifiers(clsNode));
    cls.setDecorators(buildDecorators(clsNode, sourceFile));
    registerCustomComponentIfNeeded(cls);

    cls.setCategory(ClassCategory.CLASS);
    init4InstanceInitMethod(cls);
    init4StaticInitMethod(cls);
    buildArkClassMembers(clsNode, cls, sourceFile);
}

function initHeritage(heritageClauses: Map<string, string>, cls: ArkClass): void {
    let superName = '';
    for (let [key, value] of heritageClauses) {
        if (value === ts.SyntaxKind[ts.SyntaxKind.ExtendsKeyword]) {
            superName = key;
            break;
        }
    }
    cls.addHeritageClassName(superName);
    for (let key of heritageClauses.keys()) {
        cls.addHeritageClassName(key);
    }
}

/** Register @Component into customComponentMap while the class is being built. */
function registerCustomComponentIfNeeded(cls: ArkClass): void {
    SignatureCanonicalizerRegistry.getInstance().registerCustomComponent(cls);
}

function buildInterface2ArkClass(clsNode: ts.InterfaceDeclaration, cls: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): void {
    const className = genClassName(clsNode.name ? cloneText(clsNode.name.text) : '', cls, declaringMethod);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    if (clsNode.typeParameters) {
        cls.setGenericsTypes(buildTypeParameters(clsNode.typeParameters, sourceFile, cls));
    }

    initHeritage(buildHeritageClauses(clsNode.heritageClauses, sourceFile), cls);

    cls.setModifiers(buildModifiers(clsNode));
    cls.setDecorators(buildDecorators(clsNode, sourceFile));

    cls.setCategory(ClassCategory.INTERFACE);

    buildArkClassMembers(clsNode, cls, sourceFile);
}

function buildEnum2ArkClass(clsNode: ts.EnumDeclaration, cls: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): void {
    const className = genClassName(clsNode.name ? cloneText(clsNode.name.text) : '', cls, declaringMethod);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    cls.setModifiers(buildModifiers(clsNode));
    cls.setDecorators(buildDecorators(clsNode, sourceFile));

    cls.setCategory(ClassCategory.ENUM);

    init4StaticInitMethod(cls);
    buildArkClassMembers(clsNode, cls, sourceFile);
}

/**
 * The type alias a type literal is the direct type of, recorded where the declaration is met.
 * Signature building parses without parent pointers, so the relation cannot be read back off the
 * tree there; the body build keeps its pointers and falls back to `parent` below.
 */
const typeAliasOfTypeLiteral = new WeakMap<ts.TypeLiteralNode, ts.TypeAliasDeclaration>();

export function registerTypeAliasTypeLiteral(node: ts.TypeAliasDeclaration): void {
    if (ts.isTypeLiteralNode(node.type)) {
        typeAliasOfTypeLiteral.set(node.type, node);
    }
}

function buildTypeLiteralNode2ArkClass(clsNode: ts.TypeLiteralNode, cls: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): void {
    const className = genClassName('', cls, declaringMethod);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    cls.setCategory(ClassCategory.TYPE_LITERAL);
    const enclosingAlias =
        typeAliasOfTypeLiteral.get(clsNode) ?? (clsNode.parent !== undefined && ts.isTypeAliasDeclaration(clsNode.parent) ? clsNode.parent : undefined);
    if (enclosingAlias?.typeParameters) {
        cls.setGenericsTypes(buildTypeParameters(enclosingAlias.typeParameters, sourceFile, cls));
    }
    buildArkClassMembers(clsNode, cls, sourceFile);
}

function buildObjectLiteralExpression2ArkClass(
    clsNode: ts.ObjectLiteralExpression,
    cls: ArkClass,
    sourceFile: ts.SourceFile,
    declaringMethod?: ArkMethod
): void {
    const className = genClassName('', cls, declaringMethod);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    cls.setCategory(ClassCategory.OBJECT);

    let arkMethods: ArkMethod[] = [];

    init4InstanceInitMethod(cls);
    const instanceIRTransformer = new ArkIRTransformer(sourceFile, cls.getInstanceInitMethodOrNull()!);
    const instanceInitBlock = createInitMethodEntryBlock(cls.getInstanceInitMethodOrNull()!, instanceIRTransformer.getThisLocal());
    clsNode.properties.forEach(property => {
        if (ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property) || ts.isSpreadAssignment(property)) {
            buildProperty2ArkField(property, sourceFile, cls);
        } else {
            const arkMethod = new ArkMethod(cls.getClassSigID());
            buildArkMethodFromArkClass(property, cls, arkMethod, sourceFile);
            arkMethods.push(arkMethod);
        }
    });
    finalizeInitMethod(instanceInitBlock, instanceIRTransformer.getThisLocal(), instanceIRTransformer.getGlobals());
    arkMethods.forEach(mtd => {
        checkAndUpdateMethod(mtd, cls);
        cls.addMethod(mtd);
    });
}

function genClassName(declaringName: string, cls: ArkClass, declaringMethod?: ArkMethod): string {
    if (!declaringName) {
        const declaringArkNamespace = cls.getDeclaringArkNamespace();
        const num = declaringArkNamespace ? declaringArkNamespace.getAnonymousClassNumber() : cls.getDeclaringArkFile().getAnonymousClassNumber();
        declaringName = ANONYMOUS_CLASS_PREFIX + num;
    }
    let suffix = '';
    if (declaringMethod) {
        const methodClass = declaringMethod.getDeclaringArkClass().getName();
        const methodName = declaringMethod.getName();
        suffix = `${ANONYMOUS_CLASS_DELIMITER}${methodClass}${NESTED_CLASS_METHOD_DELIMITER}${methodName}`;
    }
    return declaringName + suffix;
}

function buildArkClassMembers(clsNode: ClassLikeNode, cls: ArkClass, sourceFile: ts.SourceFile): void {
    if (ts.isObjectLiteralExpression(clsNode)) {
        return;
    }
    const isClassLike = ts.isClassDeclaration(clsNode) || ts.isClassExpression(clsNode) || ts.isStructDeclaration(clsNode);
    const isEnum = ts.isEnumDeclaration(clsNode);
    let instanceIRTransformer: ArkIRTransformer | undefined;
    let staticIRTransformer: ArkIRTransformer | undefined;
    let instanceInitBlock: BasicBlock | undefined;
    let staticInitBlock: BasicBlock | undefined;
    if (isClassLike) {
        instanceIRTransformer = new ArkIRTransformer(sourceFile, cls.getInstanceInitMethodOrNull()!);
        staticIRTransformer = new ArkIRTransformer(sourceFile, cls.getStaticInitMethodOrNull()!);
        instanceInitBlock = createInitMethodEntryBlock(cls.getInstanceInitMethodOrNull()!, instanceIRTransformer.getThisLocal());
        staticInitBlock = createInitMethodEntryBlock(cls.getStaticInitMethodOrNull()!, staticIRTransformer.getThisLocal());
    }
    if (isEnum) {
        staticIRTransformer = new ArkIRTransformer(sourceFile, cls.getStaticInitMethodOrNull()!);
        staticInitBlock = createInitMethodEntryBlock(cls.getStaticInitMethodOrNull()!, staticIRTransformer.getThisLocal());
    }
    buildMethodsForClass(clsNode, cls, sourceFile);
    const staticBlockMethodSignatures = buildStaticBlocksForClass(clsNode, cls, sourceFile);
    let staticBlockId = 0;
    const enumFieldInfo = { lastFieldName: '', curValue: 0, isCurValueValid: true };
    clsNode.members.forEach(member => {
        if (isClassMethod(member)) {
            // these node types have been handled at the beginning of this function by calling buildMethodsForClass
            return;
        }
        if (ts.isPropertyDeclaration(member) || ts.isPropertySignature(member)) {
            const arkField = buildProperty2ArkField(member, sourceFile, cls);
            if (!isClassLike) {
                return;
            }
            if (arkField.isStatic()) {
                staticIRTransformer!.withBlock(staticInitBlock!, () => getInitStmts(staticIRTransformer!, arkField, member.initializer));
                return;
            }
            instanceIRTransformer!.withBlock(instanceInitBlock!, () => getInitStmts(instanceIRTransformer!, arkField, member.initializer));
            return;
        }
        if (isEnum && ts.isEnumMember(member)) {
            const arkField = buildProperty2ArkField(member, sourceFile, cls);
            staticIRTransformer!.withBlock(staticInitBlock!, () => getInitStmts(staticIRTransformer!, arkField, member.initializer, enumFieldInfo));
        } else if (ts.isIndexSignatureDeclaration(member)) {
            buildIndexSignature2ArkField(member, sourceFile, cls);
        } else if (isClassLike && ts.isClassStaticBlockDeclaration(member)) {
            const currStaticBlockMethodSig = staticBlockMethodSignatures[staticBlockId++];
            const staticBlockInvokeExpr = new ArkStaticInvokeExpr(currStaticBlockMethodSig, []);
            new ArkInvokeStmt(staticBlockInvokeExpr, staticInitBlock!);
        } else if (ts.isSemicolonClassElement(member)) {
            logger.trace('Skip these members.');
        } else {
            logger.warn(
                `Please contact developers to support new member in class: ${cls.getSignature().toString()}, member: ${cloneText(member.getText(sourceFile))}!`
            );
        }
    });
    if (isClassLike) {
        finalizeInitMethod(instanceInitBlock!, instanceIRTransformer!.getThisLocal(), instanceIRTransformer!.getGlobals());
        finalizeInitMethod(staticInitBlock!, staticIRTransformer!.getThisLocal(), staticIRTransformer!.getGlobals());
    }
    if (isEnum) {
        finalizeInitMethod(staticInitBlock!, staticIRTransformer!.getThisLocal(), staticIRTransformer!.getGlobals());
    }
    cls.compactOccupiedMemory();
}

function isClassMethod(member: ClassElement | TypeElement | EnumMember): boolean {
    return (
        ts.isMethodDeclaration(member) ||
        ts.isConstructorDeclaration(member) ||
        ts.isMethodSignature(member) ||
        ts.isConstructSignatureDeclaration(member) ||
        ts.isAccessor(member) ||
        ts.isCallSignatureDeclaration(member)
    );
}

function buildMethodsForClass(clsNode: ClassLikeNodeWithMethod, cls: ArkClass, sourceFile: ts.SourceFile): void {
    clsNode.members.forEach(member => {
        if (
            ts.isMethodDeclaration(member) ||
            ts.isConstructorDeclaration(member) ||
            ts.isMethodSignature(member) ||
            ts.isConstructSignatureDeclaration(member) ||
            ts.isAccessor(member) ||
            ts.isCallSignatureDeclaration(member)
        ) {
            let mthd: ArkMethod = new ArkMethod(cls.getClassSigID());
            buildArkMethodFromArkClass(member, cls, mthd, sourceFile);
            if (ts.isConstructorDeclaration(member)) {
                buildParameterProperty2ArkField(member.parameters, cls, sourceFile);
            }
        }
    });
}

// params of constructor method may have modifiers such as public or private to directly define class properties with constructor
function buildParameterProperty2ArkField(params: ts.NodeArray<ParameterDeclaration>, cls: ArkClass, sourceFile: ts.SourceFile): void {
    if (params.length === 0) {
        return;
    }
    params.forEach(parameter => {
        let fieldName: string;
        if (ts.isIdentifier(parameter.name)) {
            fieldName = cloneText(parameter.name.text);
        } else if (ts.isObjectBindingPattern(parameter.name)) {
            logger.warn(`Need to support param property with ObjectBindingPattern node type: ${cls.getSignature().toString()}!`);
            return;
        } else if (ts.isArrayBindingPattern(parameter.name)) {
            logger.warn(`Need to support param property with ArrayBindingPattern node type: ${cls.getSignature().toString()}!`);
            return;
        } else {
            logger.warn(`Need to support param property with new node type: ${cls.getSignature().toString()}!`);
            return;
        }
        if (parameter.modifiers === undefined || !ts.isIdentifier(parameter.name)) {
            return;
        }
        let field = new ArkField(cls.getClassSigID());

        field.setCategory(FieldCategory.PARAMETER_PROPERTY);
        field.setOriginPositionPacked(FullPosition.buildStartPackedFromNode(parameter, sourceFile), FullPosition.buildEndPackedFromNode(parameter, sourceFile));

        let fieldTypeID: number;
        if (parameter.type) {
            fieldTypeID = tsNode2Type(parameter.type, sourceFile, field);
        } else {
            fieldTypeID = UnknownType.getInstanceID();
        }
        const fieldSignature = new FieldSignature(fieldName, cls.getClassSigID(), fieldTypeID, false);
        field.setSignature(fieldSignature);
        field.setModifiers(buildModifiers(parameter));
        if (parameter.questionToken) {
            field.setQuestionToken(true);
        }
        cls.addField(field);
    });
}

function buildStaticBlocksForClass(clsNode: ClassLikeNodeWithMethod, cls: ArkClass, sourceFile: ts.SourceFile): MethodSignature[] {
    let staticInitBlockId = 0;
    const staticBlockMethodSignatures: MethodSignature[] = [];
    clsNode.members.forEach(member => {
        if (ts.isClassStaticBlockDeclaration(member)) {

            const methodName = STATIC_BLOCK_METHOD_NAME_PREFIX + staticInitBlockId++;
            const methodSubSignature = new MethodSubSignature(methodName, EMPTY_METHOD_PARAMETERS, VoidType.getInstanceID(), true);
            const methodSignature = new MethodSignature(cls.getClassSigID(), methodSubSignature);
            staticBlockMethodSignatures.push(methodSignature);
            const staticBlockMethod = new ArkMethod(cls.getClassSigID(), methodSignature);
            staticBlockMethod.setIsGeneratedFlag(true);
            staticBlockMethod.setImplOriginPositionPacked(
                FullPosition.buildStartPackedFromNode(member, sourceFile),
                FullPosition.buildEndPackedFromNode(member, sourceFile)
            );

            let bodyBuilder = new BodyBuilder(staticBlockMethod.getSignature(), member, staticBlockMethod, sourceFile);
            staticBlockMethod.setBodyBuilder(bodyBuilder);

            cls.addMethod(staticBlockMethod);
        }
    });
    return staticBlockMethodSignatures;
}

function getInitStmts(
    transformer: ArkIRTransformer,
    field: ArkField,
    initNode?: ts.Node,
    enumFieldInfo?: {
        lastFieldName: string;
        curValue: number;
        isCurValueValid: boolean;
    }
): void {
    const stmts: Stmt[] = [];
    const { initValue, initPositions } = processInitValue(transformer, field, initNode, enumFieldInfo, stmts);
    if (!initValue) {
        return;
    }

    const fieldRef = new ArkInstanceFieldRef(transformer.getThisLocal(), field.getSignature());
    const fieldRefPositions = [FullPosition.DEFAULT, FullPosition.DEFAULT];
    const assignStmt = new ArkAssignStmt(fieldRef, initValue, transformer.getCurrentBlock());
    assignStmt.setOperandOriginalPositions([...fieldRefPositions, ...initPositions]);
    stmts.push(assignStmt);

    const declaredTypeID = field.getSignature().getTypeID();
    const unifiedTypeID = unifyDeclaredTypeWithInitializer(resolveChild(declaredTypeID), initValue.getType());
    if (unifiedTypeID !== declaredTypeID) {
        field.getSignature().setTypeID(unifiedTypeID);
    }

    setFieldInitPositionInfo(field, stmts, initValue);
}

function processInitValue(
    transformer: ArkIRTransformer,
    field: ArkField,
    initNode?: ts.Node,
    enumFieldInfo?: {
        lastFieldName: string;
        curValue: number;
        isCurValueValid: boolean;
    },
    stmts?: Stmt[]
): { initValue: Value | undefined; initPositions: FullPosition[] } {
    let initValue: Value | undefined;
    let initPositions: FullPosition[] = [];

    if (initNode) {
        let initStmts: Stmt[] = [];
        ({ value: initValue, valueOriginalPositions: initPositions, stmts: initStmts } = transformer.tsNodeToValueAndStmts(initNode));
        initStmts.forEach(stmt => stmts?.push(stmt));
        if (IRUtils.moreThanOneAddress(initValue!)) {
            ({ value: initValue, valueOriginalPositions: initPositions, stmts: initStmts } = transformer.generateAssignStmtForValue(initValue!, initPositions));
            initStmts.forEach(stmt => stmts?.push(stmt));
        }
        if (enumFieldInfo !== undefined) {
            updateEnumFieldInfoFromValue(field, initValue!, enumFieldInfo);
        }
    } else if (enumFieldInfo !== undefined) {
        initValue = createEnumInitValue(field, enumFieldInfo);
        initPositions = [FullPosition.DEFAULT];
        field.setMetadata(ArkMetadataKind.ENUM_INIT_TYPE_USER, new EnumInitTypeUserMetadata(false));
    }

    return { initValue, initPositions };
}

function updateEnumFieldInfoFromValue(
    field: ArkField,
    initValue: Value,
    enumFieldInfo: { lastFieldName: string; curValue: number; isCurValueValid: boolean }
): void {
    if (initValue instanceof NumberConstant) {
        enumFieldInfo.curValue = parseFloat(initValue.getValue()) + 1;
        enumFieldInfo.isCurValueValid = true;
    } else {
        enumFieldInfo.lastFieldName = field.getName();
        enumFieldInfo.isCurValueValid = false;
    }
}

function createEnumInitValue(field: ArkField, enumFieldInfo: { lastFieldName: string; curValue: number; isCurValueValid: boolean }): Value {
    if (enumFieldInfo.isCurValueValid) {
        const initValue = ValueUtil.getOrCreateNumberConst(enumFieldInfo.curValue);
        enumFieldInfo.curValue += 1;
        return initValue;
    } else {
        const initValue = new ArkNormalBinopExpr(new Local(enumFieldInfo.lastFieldName), ValueUtil.getOrCreateNumberConst(1), NormalBinaryOperator.Addition);
        enumFieldInfo.lastFieldName = field.getName();
        return initValue;
    }
}

function setFieldInitPositionInfo(field: ArkField, stmts: Stmt[], initValue: Value): void {
    const originFirst = field.getStartPositionPacked() ?? FullPosition.DEFAULT.getFirstPacked();
    const originLast = field.getEndPositionPacked() ?? FullPosition.DEFAULT.getLastPacked();
    const fieldInitStmts: Stmt[] = [];
    for (const stmt of stmts) {
        if (stmt instanceof DummyStmt) {
            stmt.block?.remove(stmt);
            continue;
        }
        if (stmt.getStartPositionPacked() === undefined) {
            stmt.setOriginFullPositionPacked(originFirst, originLast);
        }
        fieldInitStmts.push(stmt);
    }
    field.setInitializer(fieldInitStmts);
    if (field.getTypeID() === UnknownType.getInstanceID()) {
        field.getSignature().setTypeID(initValue.getTypeID());
    }
}
