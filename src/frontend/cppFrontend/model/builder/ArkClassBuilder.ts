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

import { ArkFile } from '../../../../core/model/ArkFile';
import { ArkMethod } from '../../../../core/model/ArkMethod';
import { ArkNamespace } from '../../../../core/model/ArkNamespace';
import Logger, { LOG_MODULE_TYPE } from '../../../../utils/logger';
import { ArkClass, ClassCategory, heritageClassWithInfo } from '../../../../core/model/ArkClass';
import { buildArkMethodFromArkClass, buildDefaultArkMethodFromArkClass, buildInitMethod } from './ArkMethodBuilder';
import { buildDecorators, buildModifiers, buildModifiersForCxxClass, buildTypeParameters } from './builderUtils';
import { buildProperty2ArkField } from './ArkFieldBuilder';
import { ArkAliasTypeDefineStmt, ArkAssignStmt, Stmt } from '../../../../core/base/Stmt';
import { BasicBlock } from '../../../../core/graph/BasicBlock';
import { Cfg } from '../../../../core/graph/Cfg';
import { ANONYMOUS_CLASS_DELIMITER, ANONYMOUS_CLASS_PREFIX, DEFAULT_ARK_CLASS_NAME } from '../../../../core/common/Const';
import { IRUtils } from '../../common/IRUtils';
import { ClassSignature } from '../../../../core/model/ArkSignature';
import { init4InstanceInitMethod, init4StaticInitMethod } from '../../../../core/model/builder/ArkClassBuilder';
import { ArkCxxIRTransformer } from '../../common/ArkIRTransformer';
import { CxxAstNode, CxxTranslationUnit, AstKind, CxxAccess, CxxTagUsed, CxxBaseFlag, CxxNodeFlag } from '../../utils/ArkCxxAstNode';
import { cxxAccessToString, hasBaseFlag, hasNodeFlag } from '../../utils/cppUtils';
import { ArkField } from '../../../../core/model/ArkField';
import { Value } from '../../../../core/base/Value';
import { NumberConstant } from '../../../../core/base/Constant';
import { ValueUtil } from '../../../../core/common/ValueUtil';
import { ArkNormalBinopExpr, NormalBinaryOperator } from '../../../../core/base/Expr';
import { Local } from '../../../../core/base/Local';
import { FullPosition } from '../../../../core/base/Position';
import { ArkMetadataKind, EnumInitTypeUserMetadata } from '../../../../core/model/ArkMetadata';
import { ArkInstanceFieldRef } from '../../../../core/base/Ref';
import { UnknownType } from '../../../../core/base/Type';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ArkClassBuilder');

export function buildNormalArkClassFromArkMethod(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode, declaring?: ArkMethod | ArkClass): void {
    const namespace = cls.getDeclaringArkNamespace();
    if (namespace) {
        buildNormalArkClassFromArkNamespace(clsNode, namespace, cls, sourceFile, declaring);
    } else {
        buildNormalArkClassFromArkFile(clsNode, cls.getDeclaringArkFile(), cls, sourceFile, declaring);
    }
}

export function buildNormalArkClassFromArkFile(
    clsNode: CxxAstNode,
    arkFile: ArkFile,
    cls: ArkClass,
    sourceFile: CxxAstNode,
    declaring?: ArkMethod | ArkClass
): void {
    cls.setOriginFullPosition(FullPosition.cxxBuildFromNode(clsNode, sourceFile));
    buildNormalArkClass(clsNode, cls, sourceFile, declaring);
    arkFile.addArkClass(cls);
}

export function buildNormalArkClassFromArkNamespace(
    clsNode: CxxAstNode,
    arkNamespace: ArkNamespace,
    cls: ArkClass,
    sourceFile: CxxAstNode,
    declaring?: ArkMethod | ArkClass
): void {
    cls.setOriginFullPosition(FullPosition.cxxBuildFromNode(clsNode, sourceFile));
    buildNormalArkClass(clsNode, cls, sourceFile, declaring);
    arkNamespace.addArkClass(cls);
}

export function buildNormalArkClass(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode, declaring?: ArkMethod | ArkClass): void {
    if (clsNode.kind === AstKind.CXXRecordDecl || clsNode.kind === AstKind.RecordDecl) {
        switch (clsNode.tagUsed) {
            case CxxTagUsed.Struct:
                buildStruct2ArkClass(clsNode, cls, sourceFile, declaring);
                break;
            case CxxTagUsed.Class:
                buildClass2ArkClass(clsNode, cls, sourceFile, declaring);
                break;
            case CxxTagUsed.Enum:
                buildEnum2ArkClass(clsNode, cls, sourceFile, declaring);
                break;
            case CxxTagUsed.Union:
                buildUnion2ArkClass(clsNode, cls, sourceFile, declaring);
                break;
            default:
        }
    }
    if (clsNode.kind === AstKind.ClassTemplateDecl) {
        buildTemplateClass(clsNode, cls, sourceFile); // The kind attribute of template classes will not be automatically classified as 'class' in tagUsed
    } else if (clsNode.kind === AstKind.EnumDecl) {
        buildEnum2ArkClass(clsNode, cls, sourceFile, declaring);
    }
    IRUtils.setComments(cls, clsNode, sourceFile, cls.getDeclaringArkFile().getScene().getOptions());
}

function buildUnion2ArkClass(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode, declaring?: ArkMethod | ArkClass): void {
    const className = genClassName(clsNode.name ? clsNode.name : '', cls, declaring);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);
    cls.setCategory(ClassCategory.UNION);

    init4InstanceInitMethod(cls);
    init4StaticInitMethod(cls);
    buildArkClassMembers(clsNode, cls, sourceFile);
}

function buildStruct2ArkClass(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode, declaring?: ArkMethod | ArkClass): void {
    const className = genClassName(clsNode.name ? clsNode.name : '', cls, declaring);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    if (clsNode.inner) {
        processCXXHeritage(clsNode, cls);
    }

    cls.setModifiers(buildModifiers(clsNode));
    cls.setDecorators(buildDecorators(clsNode, sourceFile));

    cls.setCategory(ClassCategory.STRUCT);
    init4InstanceInitMethod(cls);
    init4StaticInitMethod(cls);
    buildArkClassMembers(clsNode, cls, sourceFile);
}

function buildClass2ArkClass(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode, declaring?: ArkMethod | ArkClass): void {
    const className = genClassName(clsNode.name ? clsNode.name : '', cls, declaring);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    if (clsNode.inner) {
        processCXXHeritage(clsNode, cls);
    }

    if (clsNode.kind === AstKind.ClassTemplateDecl) {
        cls.setGenericsTypes(buildTypeParameters(clsNode, sourceFile, cls));
    }
    cls.setCategory(clsNode.tagUsed === CxxTagUsed.Struct ? ClassCategory.STRUCT : ClassCategory.CLASS);
    init4InstanceInitMethod(cls);
    init4StaticInitMethod(cls);
    buildArkClassMembers(clsNode, cls, sourceFile);
    cls.setModifiers(buildModifiersForCxxClass(cls));
}

function buildTemplateClass(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode, declaring?: ArkMethod | ArkClass): void {
    const className = genClassName(clsNode.name ? clsNode.name : '', cls, declaring);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    if (clsNode.inner) {
        processCXXHeritage(clsNode, cls);
    }
    cls.setGenericsTypes(buildTypeParameters(clsNode, sourceFile, cls));
    let classBody: CxxAstNode = clsNode.inner[clsNode.inner.length - 1];
    cls.setCategory(clsNode.tagUsed === CxxTagUsed.Struct ? ClassCategory.STRUCT : ClassCategory.CLASS);
    init4InstanceInitMethod(cls);
    init4StaticInitMethod(cls);
    buildArkClassMembers(classBody, cls, sourceFile);
    cls.setModifiers(buildModifiersForCxxClass(cls));
}

function genClassName(declaringName: string, cls: ArkClass, declaring?: ArkMethod | ArkClass): string {
    if (!declaringName) {
        const declaringArkNamespace = cls.getDeclaringArkNamespace();
        const num = declaringArkNamespace ? declaringArkNamespace.getAnonymousClassNumber() : cls.getDeclaringArkFile().getAnonymousClassNumber();
        declaringName = ANONYMOUS_CLASS_PREFIX + num;
    }
    let suffix: string = '';
    if (declaring instanceof ArkClass) {
        suffix = ANONYMOUS_CLASS_DELIMITER + declaring.getName();
    } else {
        suffix = declaring ? ANONYMOUS_CLASS_DELIMITER + declaring.getDeclaringArkClass().getName() + '.' + declaring.getName() : '';
    }
    return declaringName + suffix;
}

function processCXXHeritage(clsNode: CxxAstNode, cls: ArkClass): void {
    if (clsNode.bases) {
        for (let i = 0; i < clsNode.bases.length; i++) {
            let classInfo: heritageClassWithInfo = {
                baseClass: undefined,
                isVirtual: hasBaseFlag(clsNode.bases[i], CxxBaseFlag.Virtual),
                access: cxxAccessToString(clsNode.bases[i].access ?? CxxAccess.Private),
            };
            cls.addHeritageClassNameWithInfo(clsNode.bases[i].type.qualType, classInfo);
        }
    }
}

function buildEnum2ArkClass(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode, declaring?: ArkMethod | ArkClass): void {
    const className = genClassName(clsNode.name ? clsNode.name : '', cls, declaring);
    const classSignature = new ClassSignature(className, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(classSignature);

    cls.setCategory(ClassCategory.ENUM);

    init4StaticInitMethod(cls);
    buildArkClassMembers(clsNode, cls, sourceFile);
}

function buildInitMethodsForClassTag(
    tag: CxxTagUsed | undefined,
    cls: ArkClass,
    sourceFile: CxxAstNode,
    instanceInitStmts: Stmt[],
    staticInitStmts: Stmt[],
    instanceInitBlock: BasicBlock,
    staticInitBlock: BasicBlock
): void {
    if (tag === CxxTagUsed.Class) {
        const tu = sourceFile as CxxTranslationUnit;
        const instanceIRTransformer = new ArkCxxIRTransformer(tu, cls.getInstanceInitMethodOrNull()!);
        const staticIRTransformer = new ArkCxxIRTransformer(tu, cls.getStaticInitMethodOrNull()!);
        buildInitMethod(cls.getInstanceInitMethodOrNull()!, instanceInitStmts, instanceIRTransformer.getThisLocal(), instanceInitBlock);
        buildInitMethod(cls.getStaticInitMethodOrNull()!, staticInitStmts, staticIRTransformer.getThisLocal(), staticInitBlock);
    } else if (tag === CxxTagUsed.Enum) {
        const tu = sourceFile as CxxTranslationUnit;
        const staticIRTransformer = new ArkCxxIRTransformer(tu, cls.getStaticInitMethodOrNull()!);
        buildInitMethod(cls.getStaticInitMethodOrNull()!, staticInitStmts, staticIRTransformer.getThisLocal(), staticInitBlock);
    }
}

function buildArkClassMembers(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode): void {
    buildMethodsForClass(clsNode, cls, sourceFile);
    const staticInitStmts: Stmt[] = [];
    const instanceInitStmts: Stmt[] = [];
    const instanceInitBlock = new BasicBlock(0, new Cfg());
    const staticInitBlock = new BasicBlock(0, new Cfg());
    const enumFieldInfo = { lastFieldName: '', curValue: 0, isCurValueValid: true };
    for (let i = 0; i < clsNode.inner.length; i++) {
        let member = clsNode.inner[i];
        switch (member.kind) {
            case AstKind.FieldDecl:
            case AstKind.VarDecl: {
                const arkField = buildProperty2ArkField(member, sourceFile, cls);
                // If the parameter inner is not empty, it means it contains initialization information
                if (member.inner.length > 0 && hasNodeFlag(member, CxxNodeFlag.HasInClassInitializer)) {
                    const staticIRTransformer = new ArkCxxIRTransformer(sourceFile as CxxTranslationUnit, cls.getStaticInitMethodOrNull()!);
                    staticIRTransformer.withBlock(staticInitBlock, () => getInitStmts(staticIRTransformer, arkField, member.inner[member.inner.length - 1]));
                }
                arkField.getInitializer().forEach(stmt => instanceInitStmts.push(stmt));
                break;
            }
            case AstKind.EnumConstantDecl: {
                const arkField = buildProperty2ArkField(member, sourceFile, cls);
                const staticIRTransformer = new ArkCxxIRTransformer(sourceFile as CxxTranslationUnit, cls.getStaticInitMethodOrNull()!);
                staticIRTransformer.withBlock(staticInitBlock, () => getInitStmts(staticIRTransformer, arkField, member.inner[0], enumFieldInfo));
                arkField.getInitializer().forEach(stmt => staticInitStmts.push(stmt));
                break;
            }
            case AstKind.CXXMethodDecl:
            case AstKind.CXXConstructorDecl:
            case AstKind.CXXAccessSpecifier:
            case AstKind.CXXDestructorDecl:
                // ignore
                break;
            case AstKind.EnumDecl:
            case AstKind.CXXRecordDecl:
                processClassDeclInClass(member, cls, sourceFile);
                break;
            case AstKind.UsingDecl:
                processUsingDeclInClass(member, cls);
                break;
            case AstKind.TypeAliasDecl:
                processTypeAliasDeclInClass(member, cls, sourceFile, instanceInitStmts, instanceInitBlock);
                break;
            default:
                logger.warn('Please contact developers to support new member type: ', member.kind);
                break;
        }
    }
    buildInitMethodsForClassTag(clsNode.tagUsed, cls, sourceFile, instanceInitStmts, staticInitStmts, instanceInitBlock, staticInitBlock);
    cls.compactOccupiedMemory();
}

function processClassDeclInClass(classDeclNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode): void {
    const namespace = cls.getDeclaringArkNamespace();
    const newCls = new ArkClass(cls.getDeclaringFileID(), namespace?.getNamespaceSigID());
    if (namespace) {
        buildNormalArkClassFromArkNamespace(classDeclNode, namespace, newCls, sourceFile, cls);
    } else {
        buildNormalArkClassFromArkFile(classDeclNode, cls.getDeclaringArkFile(), newCls, sourceFile, cls);
    }
}

function processUsingDeclInClass(usingDecl: CxxAstNode, cls: ArkClass): void {
    if (usingDecl.inner.length !== 2) {
        return;
    }
    const curFile = cls.getDeclaringArkFile();
    const usingClass = curFile.getClassWithName(usingDecl.inner[0].name.replace(/struct |class /g, ''));
    if (!usingClass) {
        return;
    }
    const usingMemberName = usingDecl.inner[1].name;
    const member = usingClass.getMethodWithName(usingMemberName) ?? usingClass.getStaticFieldWithName(usingMemberName);
    // CXXTodo: classSignature belongs to the base class and needs special handling during the inferType process.
    if (member instanceof ArkMethod) {
        cls.addMethod(member);
    }
    if (member instanceof ArkField) {
        cls.addField(member);
    }
}

function processTypeAliasDeclInClass(
    typeAliasDecl: CxxAstNode,
    cls: ArkClass,
    sourceFile: CxxAstNode,
    instanceInitStmts: Stmt[],
    instanceInitBlock: BasicBlock
): void {
    const arkField = buildProperty2ArkField(typeAliasDecl, sourceFile, cls);
    //  it's a  type alias declaration
    const staticIRTransformer = new ArkCxxIRTransformer(sourceFile as CxxTranslationUnit, cls.getStaticInitMethodOrNull()!);
    const stmts = staticIRTransformer.withBlock(instanceInitBlock, () => staticIRTransformer.cxxNodeToStmts(typeAliasDecl));
    if (stmts.length === 0) {
        return;
    }
    stmts.forEach(stmt => instanceInitStmts.push(stmt));
    arkField.setInitializer([...arkField.getInitializer(), ...stmts]);
    if (stmts[0] instanceof ArkAliasTypeDefineStmt) {
        arkField.getSignature().setType(stmts[0].getAliasType());
    }
}

function buildMethodsForClass(clsNode: CxxAstNode, cls: ArkClass, sourceFile: CxxAstNode): void {
    clsNode.inner.forEach((member: CxxAstNode) => {
        if (
            member.kind === AstKind.CXXMethodDecl ||
            member.kind === AstKind.CXXConstructorDecl ||
            member.kind === AstKind.CXXDestructorDecl ||
            member.kind === AstKind.FriendDecl
        ) {
            let method: ArkMethod = new ArkMethod(cls.getClassSigID());
            buildArkMethodFromArkClass(member, cls, method, sourceFile);
        }
    });
}

export function buildDefaultArkClassFromArkFile(arkFile: ArkFile, defaultClass: ArkClass, astRoot: CxxAstNode): void {
    defaultClass.setCategory(ClassCategory.CLASS);
    buildDefaultArkClass(defaultClass, astRoot);
}

function buildDefaultArkClass(cls: ArkClass, sourceFile: CxxAstNode, node?: CxxAstNode): void {
    const defaultArkClassSignature = new ClassSignature(DEFAULT_ARK_CLASS_NAME, cls.getDeclaringFileID(), cls.getDeclaringArkNamespaceID());
    cls.setSignature(defaultArkClassSignature);

    genDefaultArkMethod(cls, sourceFile, node);
}

function genDefaultArkMethod(cls: ArkClass, sourceFile: CxxAstNode, node?: CxxAstNode): void {
    let defaultMethod = new ArkMethod(cls.getClassSigID());
    buildDefaultArkMethodFromArkClass(cls, defaultMethod, sourceFile, node);
    cls.setDefaultArkMethod(defaultMethod);
}
// Get initialization statement when member variables contain default values
function getInitStmts(
    transformer: ArkCxxIRTransformer | undefined,
    field: ArkField,
    initNode?: CxxAstNode,
    enumFieldInfo?: {
        lastFieldName: string;
        curValue: number;
        isCurValueValid: boolean;
    }
): void {
    let initValue: Value;
    let initPositions;
    const stmts: Stmt[] = [];
    if (!transformer) {
        return;
    }
    if (initNode) {
        let initStmts: Stmt[] = [];
        ({ value: initValue, valueOriginalPositions: initPositions, stmts: initStmts } = transformer.cxxNodeToValueAndStmts(initNode));
        initStmts.forEach(stmt => stmts.push(stmt));
        if (enumFieldInfo !== undefined) {
            if (initValue instanceof NumberConstant) {
                enumFieldInfo.curValue = parseFloat(initValue.getValue()) + 1;
                enumFieldInfo.isCurValueValid = true;
            } else {
                enumFieldInfo.lastFieldName = field.getName();
                enumFieldInfo.isCurValueValid = false;
            }
        }
    } else if (enumFieldInfo !== undefined) {
        if (enumFieldInfo.isCurValueValid) {
            initValue = ValueUtil.getOrCreateNumberConst(enumFieldInfo.curValue);
            enumFieldInfo.curValue += 1;
        } else {
            initValue = new ArkNormalBinopExpr(new Local(enumFieldInfo.lastFieldName), ValueUtil.getOrCreateNumberConst(1), NormalBinaryOperator.Addition);
            enumFieldInfo.lastFieldName = field.getName();
        }
        initPositions = [FullPosition.DEFAULT];
        field.setMetadata(ArkMetadataKind.ENUM_INIT_TYPE_USER, new EnumInitTypeUserMetadata(false));
    } else {
        return;
    }
    const fieldRef = new ArkInstanceFieldRef(transformer.getThisLocal(), field.getSignature());
    const fieldRefPositions = [FullPosition.DEFAULT, FullPosition.DEFAULT];
    const assignStmt = new ArkAssignStmt(fieldRef, initValue, transformer.getCurrentBlock());
    assignStmt.setOperandOriginalPositions([...fieldRefPositions, ...initPositions]);
    stmts.push(assignStmt);

    const fieldOriginPosition = field.getOriginFullPosition();
    for (const stmt of stmts) {
        stmt.setOriginFullPosition(fieldOriginPosition);
    }
    field.setInitializer(stmts);
    if (field.getType() instanceof UnknownType) {
        field.getSignature().setType(initValue.getType());
    }
}
