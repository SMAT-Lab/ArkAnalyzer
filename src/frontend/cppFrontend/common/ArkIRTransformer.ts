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

import {
    AbstractExpr,
    AbstractInvokeExpr,
    AliasTypeExpr,
    ArkCastExpr,
    ArkConditionExpr,
    ArkInstanceInvokeExpr,
    ArkNormalBinopExpr,
    ArkStaticInvokeExpr,
    ArkUnopExpr,
    NormalBinaryOperator,
    RelationalBinaryOperator,
    UnaryOperator,
} from '../../../core/base/Expr';
import { ArkArrayRef, ArkCaughtExceptionRef, ArkInstanceFieldRef, ArkParameterRef, ArkThisRef, GlobalRef } from '../../../core/base/Ref';
import { Value } from '../../../core/base/Value';
import { CompactMap } from '../../../utils/HighPerfUtils/CompactMap';
import * as ts from 'ohos-typescript';
import { Local } from '../../../core/base/Local';
import { ArkAliasTypeDefineStmt, ArkAssignStmt, ArkIfStmt, ArkInvokeStmt, ArkReturnStmt, ArkReturnVoidStmt, ArkThrowStmt, Stmt } from '../../../core/base/Stmt';
import {
    AliasType,
    BooleanType,
    ClassType,
    UnknownType,
    VoidType,
    Type,
    AnyType,
    ArrayType,
    StringType,
    internChild,
    resolveChild,
} from '../../../core/base/Type';
import { CxxValueUtil } from './ValueUtil';
import { IRUtils } from './IRUtils';
import { ArkMethod } from '../../../core/model/ArkMethod';
import { COMPONENT_CREATE_FUNCTION, COMPONENT_POP_FUNCTION, COMPONENT_REPEAT } from '../../../core/common/EtsConst';
import { FullPosition } from '../../../core/base/Position';
import { ArkCxxValueTransformer } from './ArkValueTransformer';
import { AliasTypeSignature, FieldSignature, MethodSignature, MethodSubSignature } from '../../../core/model/ArkSignature';
import { BuiltinCxx } from './Builtin';
import { ArkSignatureBuilder } from '../../../core/model/builder/ArkSignatureBuilder';
import { ArkIRTransformer, DummyStmt, ValueInfo } from '../../../core/common/ArkIRTransformer';
import { AbstractTypeExpr } from '../../../core/base/TypeExpr';
import { buildModifiers, buildTypeParameters, cxxNode2Type } from '../model/builder/builderUtils';
import { ModelUtils } from '../../../core/common/ModelUtils';
import { ArkClass } from '../../../core/model/ArkClass';
import { buildNormalArkClassFromArkMethod } from '../model/builder/ArkClassBuilder';
import { AstKind, CxxOpcode, CxxAstNode, CxxTranslationUnit } from '../utils/ArkCxxAstNode';
import { ValueUtil } from '../../../core/common/ValueUtil';
import { CxxCharType, CxxStdTypeName, CxxTypeBitWidth, CxxTypeSigned, PointerType } from '../base/Type';
import { buildGenericType } from '../../../core/model/builder/builderUtils';
import Logger, { LOG_MODULE_TYPE } from '../../../utils/logger';
import { classMap } from '../model/builder/ArkFileBuilder';
import { SignatureCanonicalizerRegistry } from '../../../core/common/SignatureCanonicalizerRegistry';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ArkIRTransformer');
export type ValueAndStmts = {
    value: Value;
    valueOriginalPositions: FullPosition[]; // original positions of value and its uses
    stmts: Stmt[];
};

function nodeInnerNode(node: CxxAstNode): CxxAstNode {
    if (node.inner && node.inner.length > 0) {
        return node.inner[0];
    }
    console.log('unsupported node !');
    return { kind: AstKind.UnsupportedKind } as CxxAstNode;
}

export class ArkCxxIRTransformer extends ArkIRTransformer {
    public static readonly DUMMY_IF_OPERATOR_AND_SIGNAL = 'If(&&)';
    public static readonly DUMMY_IF_OPERATOR_END = 'IfEnd';
    public static readonly DUMMY_IF_OPERATOR_OR_SIGNAL = 'If(||)';
    private readonly cxxSourceFile: CxxTranslationUnit;
    private ArkCxxValueTransformer: ArkCxxValueTransformer;
    private catchedExceptions: Value[] = [];

    constructor(sourceFile: CxxTranslationUnit, declaringMethod: ArkMethod) {
        super(sourceFile as unknown as ts.SourceFile, declaringMethod);
        this.cxxSourceFile = sourceFile;
        this.ArkCxxValueTransformer = new ArkCxxValueTransformer(this, this.cxxSourceFile, this.declaringMethod);
    }

    public getLocals(): Set<Local> {
        return this.ArkCxxValueTransformer.getLocals();
    }

    public getGlobals(): CompactMap<string, GlobalRef> | null {
        return this.ArkCxxValueTransformer.getGlobals();
    }

    public getThisLocal(): Local {
        return this.ArkCxxValueTransformer.getThisLocal();
    }

    public getAliasTypeMap(): Map<string, [AliasType, ArkAliasTypeDefineStmt]> {
        return this.ArkCxxValueTransformer.getAliasTypeMap();
    }

    public prebuildStmts(): Stmt[] {
        const stmts: Stmt[] = [];
        let index = 0;
        for (const methodParameter of this.declaringMethod.getParameters()) {
            const parameterRef = new ArkParameterRef(index, methodParameter.getType());
            stmts.push(new ArkAssignStmt(
                this.ArkCxxValueTransformer.addNewLocal(methodParameter.getName(), parameterRef.getTypeID()),
                parameterRef,
                this.getCurrentBlock())
            );
            index++;
        }

        const thisRef = new ArkThisRef(this.ArkCxxValueTransformer.getThisLocal().getType() as ClassType);
        stmts.push(new ArkAssignStmt(this.ArkCxxValueTransformer.getThisLocal(), thisRef, this.getCurrentBlock()));
        return stmts;
    }

    // Determine whether to generate temporary variable assignment statement based on operator
    private shouldGenerateCxxExtraAssignStmt(expression: CxxAstNode): boolean {
        if (expression.kind === AstKind.ParentExpr) {
            return this.shouldGenerateCxxExtraAssignStmt(expression.inner[0]);
        }
        return !(
            (expression.kind === AstKind.BinaryOperator && expression.opcode === CxxOpcode.Assign) ||
            ArkCxxValueTransformer.isCxxCompoundAssignmentOperator(expression.opcode) ||
            expression.kind === AstKind.CXXNewExpr ||
            expression.kind === AstKind.CallExpr ||
            (expression.kind === AstKind.UnaryOperator && (expression.opcode === CxxOpcode.Inc || expression.opcode === CxxOpcode.Dec)) ||
            expression.kind === AstKind.CXXOperatorCallExpr ||
            expression.kind === AstKind.CXXConstructExpr ||
            expression.kind === AstKind.CXXCtorInitializer
        );
    }

    /** The main function for converting C++ AST nodes to Stmts */
    public cxxNodeToStmts(node: CxxAstNode): Stmt[] {
        let stmts: Stmt[] = [];
        switch (node.kind) {
            case AstKind.ParmVarDecl:
                stmts = this.cxxParameterToStmts(node);
                break;
            case AstKind.BreakStmt:
            case AstKind.ContinueStmt:
            case AstKind.GotoStmt:
                stmts = [];
                break;
            case AstKind.CXXRewrittenBinaryOperator:
            case AstKind.BinaryOperator:
            case AstKind.CallExpr:
            case AstKind.CompoundAssignOperator:
            case AstKind.CXXConstructExpr:
            case AstKind.CXXOperatorCallExpr:
            case AstKind.UnaryOperator:
            case AstKind.RecoveryExpr:
            case AstKind.CXXDeleteExpr:
            case AstKind.AtomicCallExpr:
            case AstKind.CXXCtorInitializer:
                stmts = this.cxxExpressionStatementToStmts(node);
                break;
            case AstKind.DeclStmt:
                stmts = this.cxxDeclStatementToStmts(node);
                break;
            case AstKind.VarDecl:
                stmts = this.cxxVariableDeclarationListToStmts(node);
                break;
            case AstKind.CompoundStmt:
                stmts = this.compoundToStmts(node);
                break;
            case AstKind.CXXMemberCallExpr:
                stmts = this.memberCallExprToStmts(node);
                break;
            case AstKind.CXXCatchStmt:
                stmts = this.cxxCatchClauseToStmts(node);
                break;
            case AstKind.CXXThrowExpr:
                stmts = this.cxxThrowStatementToStmts(node);
                break;
            case AstKind.DoStmt:
                stmts = this.cxxDoStatementToStmts(node);
                break;
            case AstKind.ExprWithCleanups:
                stmts = this.expressionWithCleanup(node);
                break;
            case AstKind.ForStmt:
                stmts = this.cxxForStatementToStmts(node);
                break;
            case AstKind.IfStmt:
                stmts = this.cxxIfStatementToStmts(node);
                break;
            case AstKind.ReturnStmt:
                stmts = this.cxxReturnStatementToStmts(node);
                break;
            case AstKind.WhileStmt:
                stmts = this.cxxWhileStatementToStmts(node);
                break;
            case AstKind.CXXForRangeStmt:
                stmts = this.forRangeStatementToStmts(node);
                break;
            case AstKind.TypedefDecl:
            case AstKind.TypeAliasDecl:
                stmts = this.typeDefDeclToStmts(node);
                break;
            case AstKind.TypeAliasTemplateDecl:
                stmts = this.typeDefDeclToStmts(node);
                break;
            case AstKind.EnumDecl:
            case AstKind.CXXRecordDecl:
                stmts = this.cxxClassDeclarationToStmts(node);
                break;
            case AstKind.DecompositionDecl:
                stmts = this.decompositionDeclToStmts(node);
                break;
            default:
                logger.warn('this ' + node.kind + ' is not supported');
                break;
        }
        this.cxxMapStmtsToTsStmt(stmts, node);
        if (stmts.length > 0) {
            IRUtils.setComments(stmts[0], node, this.cxxSourceFile, this.declaringMethod.getDeclaringArkFile().getScene().getOptions());
        }
        return stmts;
    }

    private cxxClassDeclarationToStmts(node: CxxAstNode): Stmt[] {
        const declaringArkNamespace = this.declaringMethod.getDeclaringArkClass().getDeclaringArkNamespace();
        const cls = new ArkClass(this._declaringFile.getFileSigID(), declaringArkNamespace?.getNamespaceSigID());
        buildNormalArkClassFromArkMethod(node, cls, this.cxxSourceFile, this.declaringMethod);
        return [];
    }

    private typeDefDeclToStmts(typeAliasDeclaration: CxxAstNode): Stmt[] {
        // 1. Preprocess node to get the actual declaration and type string
        const { rightOp, typeNode } = this.preprocessTypeAlias(typeAliasDeclaration);

        // 2. Resolve the underlying type (handling anonymous types and AbstractTypeExpr)
        let rightType = this.resolveInitialRightType(typeAliasDeclaration);

        // 3. Compute declaration-body generics and 'typename' adjustments before canonicalization
        const aliasName = typeAliasDeclaration.name;
        const aliasSignature = new AliasTypeSignature(aliasName, this.declaringMethod.getSignature());
        const aliasModifiers = buildModifiers(typeAliasDeclaration);
        let originalTypeID = internChild(rightType);
        let genericTypeIDs: number[] | undefined;
        if (typeAliasDeclaration.kind === AstKind.TypeAliasTemplateDecl) {
            const genericTypes = buildTypeParameters(typeAliasDeclaration, this.cxxSourceFile, this.declaringMethod);
            genericTypeIDs = genericTypes.map(t => internChild(t));
            const preAliasType = resolveChild(AliasType.getOrCreate(aliasName, internChild(rightType), aliasSignature, genericTypeIDs)) as AliasType;
            originalTypeID = buildGenericType(internChild(rightType), preAliasType);
        }
        if (rightOp.startsWith(BuiltinCxx.TYPENAME_KEYWORD) && genericTypeIDs !== undefined && genericTypeIDs.length > 0) {
            originalTypeID = genericTypeIDs[0];
        }

        // 4. Create the canonical AliasType instance
        const aliasTypeID = AliasType.getOrCreate(aliasName, originalTypeID, aliasSignature, genericTypeIDs);
        const aliasType = resolveChild(aliasTypeID) as AliasType;
        aliasType.setModifiers(aliasModifiers);

        // 5. Generate the type expression
        const expr = this.cxxGenerateAliasTypeExpr(rightOp, aliasType);

        // 6. Populate real generic types if it is a template declaration
        this.populateRealGenericTypes(typeAliasDeclaration, expr);

        // 7. Create and return the statement
        const stmt = this.createAliasStmt(aliasTypeID, expr, typeAliasDeclaration, typeNode);

        this.getAliasTypeMap().set(aliasName, [aliasType, stmt]);
        return [stmt];
    }

    /**
     * Extracts the target declaration node and the type string (right operand).
     */
    private preprocessTypeAlias(node: CxxAstNode): {
        targetDecl: CxxAstNode;
        rightOp: string;
        typeNode: CxxAstNode | undefined;
    } {
        let targetDecl: CxxAstNode = node;
        if (node.kind === AstKind.TypeAliasTemplateDecl) {
            targetDecl = node.inner[node.inner.length - 1];
        }

        const typeNode: CxxAstNode | undefined = Array.isArray(targetDecl.inner) ? targetDecl.inner[0] : undefined;

        let rightOp = node.type?.desugaredQualType ?? 'unknown';
        if (rightOp === 'unknown') {
            logger.warn(`${node} is a new style that is not supported.`);
        }

        return { targetDecl, rightOp, typeNode };
    }

    /**
     * Resolves the basic right-hand side type, handling anonymous structs/unions/enums.
     */
    private resolveInitialRightType(node: CxxAstNode): Type {
        let rightType = this.getAnonymousInformation(node);
        if (rightType instanceof AbstractTypeExpr) {
            rightType = rightType.getType();
        }
        return rightType;
    }

    /**
     * Extracts real generic types from TemplateTypeParmDecl nodes and sets them on the expression.
     */
    private populateRealGenericTypes(node: CxxAstNode, expr: AliasTypeExpr): void {
        if (node.kind === AstKind.TypeAliasTemplateDecl) {
            let count = 0;
            for (const innerNode of node.inner) {
                if (innerNode.kind === AstKind.TemplateTypeParmDecl) {
                    count++;
                }
            }
            const realGenericTypes = new Array<Type>(count);
            let writeIdx = 0;
            for (const innerNode of node.inner) {
                if (innerNode.kind === AstKind.TemplateTypeParmDecl) {
                    realGenericTypes[writeIdx++] = cxxNode2Type(innerNode, this.declaringMethod);
                }
            }
            expr.setRealGenericTypes(realGenericTypes);
        }
    }

    /**
     * Constructs the final ArkAliasTypeDefineStmt and sets source positions.
     */
    private createAliasStmt(aliasTypeID: number, expr: AliasTypeExpr, node: CxxAstNode, typeNode: CxxAstNode | undefined): ArkAliasTypeDefineStmt {
        const stmt = new ArkAliasTypeDefineStmt(aliasTypeID, expr, this.getCurrentBlock());

        const leftPosition = FullPosition.cxxBuildFromNode(node, this.cxxSourceFile);
        const rightPosition = FullPosition.cxxBuildFromNode(typeNode, this.cxxSourceFile);

        stmt.setOperandOriginalPositions([leftPosition, rightPosition]);
        return stmt;
    }

    private getAnonymousInformation(node: CxxAstNode): Type {
        if (node.inner.length === 0 && node.originalId) {
            const classSigID = classMap.get(node.originalId);
            if (classSigID !== undefined) {
                const cls = SignatureCanonicalizerRegistry.getInstance().getClassById(classSigID);
                if (cls) {
                    return resolveChild(cls.getSignature().getClassTypeID());
                }
            }
        }
        return cxxNode2Type(node, this.declaringMethod);
    }

    // When there are default parameters, how to handle them
    private cxxParameterToStmts(parameter: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        let paramName: string = parameter.name;
        const paramLocal = Array.from(this.getLocals()).find(local => local.getName() === paramName);
        if (paramLocal === undefined) {
            return stmts;
        }
        // Inner contains only one element, indicating that no default value has been declared
        const length = parameter.inner.length;
        if (parameter.inner[0]?.name === 'maybe_unused' && length === 1) {
            return stmts;
        }
        // The last element is the default value
        const {
            value: paramInitValue,
            valueOriginalPositions: paramInitPositions,
            stmts: paramInitStmts,
        } = this.cxxNodeToValueAndStmts(parameter.inner[length - 1]);

        stmts.push(...paramInitStmts);

        const ifStmt = new ArkIfStmt(
            new ArkConditionExpr(paramLocal, ValueUtil.getUndefinedConst(), RelationalBinaryOperator.Equality),
            this.getCurrentBlock()
        );
        ifStmt.setOperandOriginalPositions([FullPosition.DEFAULT, FullPosition.DEFAULT]);
        stmts.push(ifStmt);

        const currConditionalOperatorIndex = this.arkValueTransformer.conditionalOperatorNo++;
        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));

        const assignStmt = new ArkAssignStmt(paramLocal, paramInitValue, this.getCurrentBlock());
        assignStmt.setOperandOriginalPositions([FullPosition.DEFAULT, ...paramInitPositions]);
        stmts.push(assignStmt);
        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));
        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_END_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));

        return stmts;
    }

    private cxxGenerateAliasTypeExpr(rightOp: String, aliasType: AliasType): AliasTypeExpr {
        let rightType = aliasType.getOriginalType();
        let expr: AliasTypeExpr;
        expr = new AliasTypeExpr(rightType, false);
        // For statements like type A = {x:1, y:2}, the ClassType can be accurately obtained at this stage,
        // and the corresponding ArkClass needs to be found as originalObject.
        // For other cases, this is UnclearReferenceType here and will be found and processed by type inference
        if (rightType instanceof ClassType) {
            // 签名直查优先（typedef 右侧 ClassType 的生成路径——classMap 命中 /
            // buildTypeFromDerivedType / 内建——均为真实归属签名）；miss 再按名兜底
            //（保守保留：CxxModelInference 推断回写可能引入非真实签名）
            const classObject =
                SignatureCanonicalizerRegistry.getInstance().getClassBySig(rightType.getClassSignature()) ??
                ModelUtils.getClassWithName(rightType.getClassSignature().getClassName(), this.declaringMethod.getDeclaringArkClass());
            if (classObject) {
                expr.setOriginalObject(classObject);
            }
        }
        return expr;
    }

    private forRangeStatementToStmts(forOfStatement: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        let entry = forOfStatement.inner[1];
        // Handle iterable initialization
        let { iterablePositions, iteratorInvokeExpr, iteratorInvokeExprPositions } = this.handleForRangeIterInit(entry, stmts);
        const base = iteratorInvokeExpr.getBase();
        // Handle iterable begin
        const { iterator, doneFieldRef, doneFieldRefPositions } = this.handleForRangeIterBegin(
            iteratorInvokeExpr,
            iteratorInvokeExprPositions,
            stmts,
            iterablePositions,
            base
        );
        // Handle iterable end
        const { iteratorNextInvokeExpr, iteratorNextInvokeExprPositions } = this.handleForRangeIterEnd(
            doneFieldRef,
            doneFieldRefPositions,
            stmts,
            iterator as Local
        );
        // Handle iterable result value
        const { valueFieldRef, valueFieldRefPositions } = this.handleForRangeIterResult(
            iteratorNextInvokeExpr,
            iteratorNextInvokeExprPositions,
            stmts,
            iterator as Local
        );

        // Handle whether iterable is finished
        const yieldResult = this.generateAssignStmtForValueInto(valueFieldRef, valueFieldRefPositions, stmts);
        const castExpr = new ArkCastExpr(yieldResult.value, UnknownType.getInstanceID());
        const castExprPositions = [yieldResult.positions[0], ...yieldResult.positions];
        let declStmts: CxxAstNode = forOfStatement.inner[0];
        declStmts = declStmts.kind === AstKind.DeclStmt ? declStmts.inner[0] : declStmts;
        if (declStmts.kind === AstKind.VarDecl) {
            const initResult = this.ArkCxxValueTransformer.cxxVariableDeclarationToValueAndStmts(declStmts, false);
            const assignStmt = new ArkAssignStmt(initResult.value, castExpr, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([...initResult.valueOriginalPositions, ...castExprPositions]);
            stmts.push(assignStmt);
            stmts.push(...initResult.stmts);
            // Processing structured binding under cyclic conditions
        } else if (declStmts.kind === AstKind.DecompositionDecl) {
            const { stmts: initStmts } = this.ArkCxxValueTransformer.bindingNodeToValueAndStmts(declStmts, yieldResult.value);
            stmts.push(...initStmts);
        } else {
            const initResult = this.cxxNodeToValueAndStmts(declStmts);
            const assignStmt = new ArkAssignStmt(initResult.value, castExpr, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([...initResult.valueOriginalPositions, ...castExprPositions]);
            stmts.push(...initResult.stmts);
            stmts.push(assignStmt);
        }
        return stmts;
    }

    private handleForRangeIterInit(
        entry: CxxAstNode,
        stmts: Stmt[]
    ): {
        iterablePositions: FullPosition[];
        iteratorInvokeExpr: ArkInstanceInvokeExpr;
        iteratorInvokeExprPositions: FullPosition[];
    } {
        let { value: iterableValue, valueOriginalPositions: iterablePositions, stmts: iterableStmts } = this.cxxNodeToValueAndStmts(entry);
        stmts.push(...iterableStmts);
        if (!(iterableValue instanceof Local)) {
            ({ value: iterableValue, positions: iterablePositions } =
                this.generateAssignStmtForValueInto(iterableValue, iterablePositions, stmts));
        }
        const iteratorMethodSubSignature = new MethodSubSignature(BuiltinCxx.ITERATOR_FUNCTION, [], BuiltinCxx.ITERATOR_CLASS_TYPE);
        const iteratorMethodSignature = new MethodSignature(0, iteratorMethodSubSignature);
        const iteratorInvokeExpr = new ArkInstanceInvokeExpr(iterableValue as Local, iteratorMethodSignature, []);
        const iteratorInvokeExprPositions = [iterablePositions[0], ...iterablePositions];
        return { iterablePositions, iteratorInvokeExpr, iteratorInvokeExprPositions };
    }

    private handleForRangeIterBegin(
        iteratorInvokeExpr: ArkInstanceInvokeExpr,
        iteratorInvokeExprPositions: FullPosition[],
        stmts: Stmt[],
        iterablePositions: FullPosition[],
        base: Local
    ): { iterator: Value; doneFieldRef: ArkInstanceFieldRef; doneFieldRefPositions: FullPosition[] } {
        const { value: iterator, positions: iteratorPositions } = this.generateAssignStmtForValueInto(
            iteratorInvokeExpr,
            iteratorInvokeExprPositions,
            stmts
        );
        if (iterator instanceof Local) {
            iterator.setType(BuiltinCxx.ITERATOR_CLASS_TYPE);
        } else {
            logger.error(LOG_MODULE_TYPE.DEFAULT, 'iterator is not a local');
        }

        const baseType = base.getType();
        const beginFieldSignature =
            baseType instanceof ClassType
                ? new FieldSignature(BuiltinCxx.ITERATOR_RESULT_BEGIN, baseType.getClassSignature(), UnknownType.getInstanceID(), false)
                : new FieldSignature(BuiltinCxx.ITERATOR_RESULT_BEGIN, BuiltinCxx.ITERATOR_RESULT_CLASS_SIGNATURE, UnknownType.getInstanceID(), false);
        const beginFieldRef = new ArkInstanceFieldRef(base, beginFieldSignature);
        const beginStmt = new ArkAssignStmt(iterator, beginFieldRef, this.getCurrentBlock());
        stmts.push(beginStmt);
        const dummyInitializerStmt = new DummyStmt(ArkIRTransformer.DUMMY_LOOP_INITIALIZER_STMT, this.getCurrentBlock());
        stmts.push(dummyInitializerStmt);
        const doneFieldSignature =
            baseType instanceof ClassType
                ? new FieldSignature(BuiltinCxx.ITERATOR_RESULT_END, baseType.getClassSignature(), UnknownType.getInstanceID(), false)
                : new FieldSignature(BuiltinCxx.ITERATOR_RESULT_END, BuiltinCxx.ITERATOR_RESULT_CLASS_SIGNATURE, UnknownType.getInstanceID(), false);
        const doneFieldRef = new ArkInstanceFieldRef(base, doneFieldSignature);
        const doneFieldRefPositions = [iteratorPositions[0], ...iterablePositions];
        return { iterator, doneFieldRef, doneFieldRefPositions };
    }

    private handleForRangeIterEnd(
        doneFieldRef: ArkInstanceFieldRef,
        doneFieldRefPositions: FullPosition[],
        stmts: Stmt[],
        iterator: Local
    ): { iteratorNextInvokeExpr: ArkInstanceInvokeExpr; iteratorNextInvokeExprPositions: FullPosition[] } {
        const { value: doneFlag, positions: doneFlagPositions } = this.generateAssignStmtForValueInto(
            doneFieldRef,
            doneFieldRefPositions,
            stmts
        );
        (doneFlag as Local).setTypeID(BooleanType.getInstanceID());
        const conditionExpr = new ArkConditionExpr(iterator, doneFlag, RelationalBinaryOperator.Equality);
        const conditionExprPositions = [doneFlagPositions[0], ...doneFlagPositions, FullPosition.DEFAULT];
        const ifStmt = new ArkIfStmt(conditionExpr, this.getCurrentBlock());
        ifStmt.setOperandOriginalPositions(conditionExprPositions);
        stmts.push(ifStmt);

        const nextMethodSubSignature = new MethodSubSignature(BuiltinCxx.ITERATOR_NEXT, [], BuiltinCxx.ITERATOR_RESULT_CLASS_TYPE);
        const nextMethodSignature = new MethodSignature(0, nextMethodSubSignature);
        const iteratorNextInvokeExpr = new ArkInstanceInvokeExpr(iterator as Local, nextMethodSignature, []);
        const iteratorNextInvokeExprPositions = [doneFieldRefPositions[0], ...doneFieldRefPositions];

        return { iteratorNextInvokeExpr, iteratorNextInvokeExprPositions };
    }

    private handleForRangeIterResult(
        iteratorNextInvokeExpr: ArkInstanceInvokeExpr,
        iteratorNextInvokeExprPositions: FullPosition[],
        stmts: Stmt[],
        iterator: Local
    ): { valueFieldRef: ArkInstanceFieldRef; valueFieldRefPositions: FullPosition[] } {
        const nextStmt = new ArkAssignStmt(iterator, iteratorNextInvokeExpr, this.getCurrentBlock());
        stmts.push(nextStmt);
        // Object path: the iterator stub is unclear and is routed to the temp canonicalizer
        // inside the constructor — no formal interning without a model.
        const valueFieldSignature = new FieldSignature(BuiltinCxx.ITERATOR_VALUE, BuiltinCxx.ITERATOR_CLASS_SIGNATURE, UnknownType.getInstanceID(), false);
        const valueFieldRef = new ArkInstanceFieldRef(iterator, valueFieldSignature);
        const valueFieldRefPositions = [iteratorNextInvokeExprPositions[0], ...iteratorNextInvokeExprPositions];
        return { valueFieldRef, valueFieldRefPositions };
    }

    private cxxCatchClauseToStmts(catchClause: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        // When the scenario is catch (...), inner [0] is the exception handling content, and in other cases, it is the exception type
        if (catchClause.inner && catchClause.inner.length > 1) {
            const {
                value: catchValue,
                valueOriginalPositions: catchOriPos,
                stmts: catchStmts,
            } = this.ArkCxxValueTransformer.cxxVariableDeclarationToValueAndStmts(catchClause.inner[0], false);
            this.catchedExceptions.push(catchValue);
            const caughtExceptionRef = new ArkCaughtExceptionRef(catchValue.getType());
            const assignStmt = new ArkAssignStmt(catchValue, caughtExceptionRef, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions(catchOriPos);
            stmts.push(assignStmt);
            stmts.push(...catchStmts);
        } else {
            // When the scenario is catch (...)
            const caughtExceptionRef = new ArkCaughtExceptionRef(AnyType.getInstanceID());
            const catchValue = new Local('error');
            this.catchedExceptions.push(catchValue);
            const assignStmt = new ArkAssignStmt(catchValue, caughtExceptionRef, this.getCurrentBlock());
            assignStmt.setOriginFullPosition(FullPosition.cxxBuildFromNode(catchClause, this.cxxSourceFile));
            stmts.push(assignStmt);
        }

        return stmts;
    }

    /** The main function for converting C++ AST nodes to ValueAndStmts */
    public cxxNodeToValueAndStmts(node: CxxAstNode): ValueAndStmts {
        return this.ArkCxxValueTransformer.cxxNodeToValueAndStmts(node);
    }

    private cxxReturnStatementToStmts(returnStatement: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        if (returnStatement.inner.length > 0) {
            let { value: exprValue, valueOriginalPositions: exprPositions, stmts: exprStmts } = this.cxxNodeToValueAndStmts(returnStatement.inner[0]);
            stmts.push(...exprStmts);
            if (IRUtils.moreThanOneAddress(exprValue)) {
                ({ value: exprValue, positions: exprPositions } = this.generateAssignStmtForValueInto(exprValue, exprPositions, stmts));
            }
            const returnStmt = new ArkReturnStmt(exprValue, this.getCurrentBlock());
            returnStmt.setOperandOriginalPositions(exprPositions);
            stmts.push(returnStmt);
            if (this.declaringMethod.getSubSignature().getReturnTypeID() === UnknownType.getInstanceID()) {
                this.declaringMethod.getSubSignature().setReturnTypeID(exprValue.getTypeID());
            }
            return stmts;
        }
        stmts.push(new ArkReturnVoidStmt(this.getCurrentBlock()));
        if (this.declaringMethod.getSubSignature().getReturnTypeID() === UnknownType.getInstanceID()) {
            this.declaringMethod.getSubSignature().setReturnTypeID(VoidType.getInstanceID());
        }
        return stmts;
    }

    private cxxExpressionStatementToStmts(expressionStatement: CxxAstNode): Stmt[] {
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: stmts } = this.cxxNodeToValueAndStmts(expressionStatement);
        if (exprValue instanceof AbstractInvokeExpr) {
            this.cxxAddInvokeStmts(exprValue, exprPositions, stmts);
        } else if (this.shouldGenerateCxxExtraAssignStmt(expressionStatement)) {
            this.generateAssignStmtForValueInto(exprValue, exprPositions, stmts);
        }
        return stmts;
    }

    private cxxAddInvokeStmts(invokeExpr: AbstractInvokeExpr, exprPositions: FullPosition[], stmts: Stmt[]): void {
        const invokeStmt = new ArkInvokeStmt(invokeExpr, this.getCurrentBlock());
        invokeStmt.setOperandOriginalPositions(exprPositions);
        stmts.push(invokeStmt);

        let hasRepeat: boolean = false;
        for (const stmt of stmts) {
            if (stmt instanceof ArkAssignStmt && stmt.getRightOp() instanceof ArkStaticInvokeExpr) {
                const rightOp = stmt.getRightOp() as ArkStaticInvokeExpr;
                if (rightOp.getMethodSignature().getMethodSubSignature().getMethodName() === COMPONENT_REPEAT) {
                    const createMethodSignature = ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(
                        COMPONENT_REPEAT,
                        COMPONENT_CREATE_FUNCTION
                    );
                    const createInvokeExpr = new ArkStaticInvokeExpr(createMethodSignature, rightOp.getArgs());
                    stmt.setRightOp(createInvokeExpr);
                    hasRepeat = true;
                }
            }
        }
        if (hasRepeat) {
            const popMethodSignature = ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(COMPONENT_REPEAT, COMPONENT_POP_FUNCTION);
            const popInvokeExpr = new ArkStaticInvokeExpr(popMethodSignature, []);
            const popInvokeStmt = new ArkInvokeStmt(popInvokeExpr, this.getCurrentBlock());
            stmts.push(popInvokeStmt);
        }
    }

    /** Convert C++ switch statements to ValueAndStmts */
    public cxxSwitchStatementToValueAndStmts(switchStatement: CxxAstNode): ValueAndStmts[] {
        // switchNode.inner[length - 2] is the value
        const valueAndStmtsOfSwitchAndCases: ValueAndStmts[] = [];
        const exprStmts: Stmt[] = [];
        for (let i = 0; i < switchStatement.inner.length - 2; i++) {
            exprStmts.push(...this.cxxNodeToValueAndStmts(switchStatement.inner[i]).stmts);
        }
        let {
            value: exprValue,
            valueOriginalPositions: exprPositions,
            stmts: exprTempStmts,
        } = this.cxxNodeToValueAndStmts(switchStatement.inner[switchStatement.inner.length - 2]);
        exprStmts.push(...exprTempStmts);
        if (IRUtils.moreThanOneAddress(exprValue)) {
            ({ value: exprValue, positions: exprPositions } = this.generateAssignStmtForValueInto(exprValue, exprPositions, exprStmts));
        }
        valueAndStmtsOfSwitchAndCases.push({
            value: exprValue,
            valueOriginalPositions: exprPositions,
            stmts: exprStmts,
        });
        // switchNode.inner[length - 1] is the cases
        for (const clause of switchStatement.inner[switchStatement.inner.length - 1].inner) {
            if (clause.kind === AstKind.CaseStmt) {
                const clauseStmts: Stmt[] = [];
                let { value: clauseValue, valueOriginalPositions: clausePositions, stmts: clauseTempStmts } = this.cxxNodeToValueAndStmts(clause.inner[0]);
                clauseStmts.push(...clauseTempStmts);
                if (IRUtils.moreThanOneAddress(clauseValue)) {
                    ({ value: clauseValue, positions: clausePositions } =
                        this.generateAssignStmtForValueInto(clauseValue, clausePositions, clauseStmts));
                }
                valueAndStmtsOfSwitchAndCases.push({
                    value: clauseValue,
                    valueOriginalPositions: clausePositions,
                    stmts: clauseStmts,
                });
            }
        }
        return valueAndStmtsOfSwitchAndCases;
    }
    /**
     * Convert C++for statement nodes to Ark IR statement arrays
     * Under forStmt, there will be 5 child nodes. Taking for (a ; b; c) as an example,
     * the content of block a is at node 0, if block b contains assignments, it will be at node 1,
     * the Boolean judgment of block b is at node 2, the successor operation of block c's loop body is at node 3,
     * and the loop body is at node 4
     * @param forStatement -The for statement node in C++AST
     * @returns Converted Ark IR statement array
     */
    private cxxForStatementToStmts(forStatement: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        let initNode: CxxAstNode[] | undefined;
        let conditionNoe: CxxAstNode | undefined;
        let incrementor: CxxAstNode | undefined;
        // The complete for structure allocates corresponding statements in order, so we need to process them in order.
        if (forStatement.inner.length === 5) {
            initNode = forStatement.inner.slice(0, 2);
            conditionNoe = forStatement.inner[2];
            incrementor = forStatement.inner[3];
        } else {
            logger.error('Current node syntax tree generation error');
            return stmts;
        }

        if (initNode) {
            initNode.forEach(node => this.cxxNodeToStmts(node).forEach(stmt => stmts.push(stmt)));
        }
        const dummyInitializerStmt = new DummyStmt(ArkIRTransformer.DUMMY_LOOP_INITIALIZER_STMT, this.getCurrentBlock());
        stmts.push(dummyInitializerStmt);
        if (conditionNoe.kind === AstKind.NullStmt || conditionNoe.kind === AstKind.Unknown) {
            // The omitted condition always evaluates to true.
            const trueConstant = CxxValueUtil.getBooleanConstant(true);
            const conditionExpr = new ArkConditionExpr(trueConstant, trueConstant, RelationalBinaryOperator.Equality);
            stmts.push(new ArkIfStmt(conditionExpr, this.getCurrentBlock()));
        } else if (conditionNoe) {
            stmts.push(...this.cxxIfStatementToStmts(conditionNoe));
        }
        if (incrementor) {
            stmts.push(...this.cxxNodeToValueAndStmts(incrementor).stmts);
        }
        return stmts;
    }

    private cxxWhileStatementToStmts(whileStatement: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        const dummyInitializerStmt = new DummyStmt(ArkIRTransformer.DUMMY_LOOP_INITIALIZER_STMT, this.getCurrentBlock());
        stmts.push(dummyInitializerStmt);
        stmts.push(...this.cxxIfStatementToStmts(whileStatement.inner[0]));
        return stmts;
    }

    private cxxDoStatementToStmts(doStatement: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        stmts.push(...this.cxxIfStatementToStmts(doStatement.inner[1]));
        return stmts;
    }

    private expressionWithCleanup(exprWithCleanup: CxxAstNode): Stmt[] {
        return this.expressionToStmts(nodeInnerNode(exprWithCleanup));
    }

    private compoundToStmts(expressionStatement: CxxAstNode): Stmt[] {
        return this.memberCallExpressionToStmts(expressionStatement.inner[0]);
    }

    private memberCallExprToStmts(expressionStatement: CxxAstNode): Stmt[] {
        return this.memberCallExpressionToStmts(expressionStatement);
    }

    private memberCallExpressionToStmts(expression: CxxAstNode): Stmt[] {
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: stmts } = this.cxxNodeToValueAndStmts(expression);
        if (exprValue instanceof AbstractInvokeExpr) {
            const invokeStmt = new ArkInvokeStmt(exprValue, this.getCurrentBlock());
            invokeStmt.setOperandOriginalPositions(exprPositions);
            stmts.push(invokeStmt);

            let hasRepeat: boolean = false;
            for (const stmt of stmts) {
                if (!(stmt instanceof ArkAssignStmt)) {
                    continue;
                }
                if (!(stmt.getRightOp() instanceof ArkStaticInvokeExpr)) {
                    continue;
                }
                const rightOp = stmt.getRightOp() as ArkStaticInvokeExpr;
                if (rightOp.getMethodSignature().getMethodSubSignature().getMethodName() !== COMPONENT_REPEAT) {
                    continue;
                }
                const createMethodSignature = ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(COMPONENT_REPEAT, COMPONENT_CREATE_FUNCTION);
                const createInvokeExpr = new ArkStaticInvokeExpr(createMethodSignature, rightOp.getArgs());
                stmt.setRightOp(createInvokeExpr);
                hasRepeat = true;
            }
            if (hasRepeat) {
                const popMethodSignature = ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(COMPONENT_REPEAT, COMPONENT_POP_FUNCTION);
                const popInvokeExpr = new ArkStaticInvokeExpr(popMethodSignature, []);
                const popInvokeStmt = new ArkInvokeStmt(popInvokeExpr, this.getCurrentBlock());
                stmts.push(popInvokeStmt);
            }
        } else if (exprValue instanceof AbstractExpr) {
            this.generateAssignStmtForValueInto(exprValue, exprPositions, stmts);
        }
        return stmts;
    }

    private expressionToStmts(expression: CxxAstNode): Stmt[] {
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: stmts } = this.cxxNodeToValueAndStmts(expression);
        if (exprValue instanceof AbstractInvokeExpr) {
            const invokeStmt = new ArkInvokeStmt(exprValue, this.getCurrentBlock());
            invokeStmt.setOperandOriginalPositions(exprPositions);
            stmts.push(invokeStmt);

            let hasRepeat: boolean = false;
            for (const stmt of stmts) {
                // Not an assignment statement: skip
                if (!(stmt instanceof ArkAssignStmt)) {
                    continue;
                }
                const rightOp = stmt.getRightOp?.(); // 如果可能没有这个方法，用可选调用更安全
                // Right side does not exist or is not a static call: skip
                if (!(rightOp instanceof ArkStaticInvokeExpr)) {
                    continue;
                }
                const methodName = rightOp.getMethodSignature().getMethodSubSignature().getMethodName();
                // Not COMPONENT_REPEAT: skip
                if (methodName !== COMPONENT_REPEAT) {
                    continue;
                }
                const createMethodSignature = ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(COMPONENT_REPEAT, COMPONENT_CREATE_FUNCTION);

                const createInvokeExpr = new ArkStaticInvokeExpr(createMethodSignature, rightOp.getArgs());

                stmt.setRightOp(createInvokeExpr);
                hasRepeat = true;
            }
            if (hasRepeat) {
                const popMethodSignature = ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(COMPONENT_REPEAT, COMPONENT_POP_FUNCTION);
                const popInvokeExpr = new ArkStaticInvokeExpr(popMethodSignature, []);
                const popInvokeStmt = new ArkInvokeStmt(popInvokeExpr, this.getCurrentBlock());
                stmts.push(popInvokeStmt);
            }
        } else if (exprValue instanceof AbstractExpr) {
            this.generateAssignStmtForValueInto(exprValue, exprPositions, stmts);
        }
        return stmts;
    }

    private cxxDeclStatementToStmts(declStatement: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        if (declStatement.inner.length === 0) {
            return this.ArkCxxValueTransformer.cxxVariableDeclarationToValueAndStmts(declStatement).stmts;
        }
        for (const child of declStatement.inner) {
            const childStmts = this.cxxNodeToStmts(child);
            stmts.push(...childStmts);
        }
        return stmts;
    }

    private decompositionDeclToStmts(decompositionDecl: CxxAstNode): Stmt[] {
        return this.ArkCxxValueTransformer.bindingNodeToValueAndStmts(decompositionDecl).stmts;
    }

    private cxxVariableDeclarationListToStmts(variableDeclarationList: CxxAstNode): Stmt[] {
        return this.ArkCxxValueTransformer.cxxVariableDeclarationToValueAndStmts(variableDeclarationList).stmts;
    }

    public cxxIfStatementToStmts(
        ifStatement: CxxAstNode,
        depth: number = 0,
        context?: {
            conditionExpr: Value | undefined;
        }
    ): Stmt[] {
        const stmts: Stmt[] = [];
        if (ifStatement.kind === AstKind.IfStmt) {
            return this.cxxIfStatementToStmts(ifStatement.inner[0], depth);
        } else if (ifStatement.kind === AstKind.BinaryOperator && ifStatement.opcode === CxxOpcode.LogicalOr) {
            // || The child of a node must have two child nodes
            stmts.push(...this.cxxIfStatementToStmts(ifStatement.inner[0], depth + 1));
            stmts.push(new DummyStmt(ArkCxxIRTransformer.DUMMY_IF_OPERATOR_OR_SIGNAL + depth, this.getCurrentBlock()));
            stmts.push(...this.cxxIfStatementToStmts(ifStatement.inner[1], depth + 1));
            stmts.push(new DummyStmt(ArkCxxIRTransformer.DUMMY_IF_OPERATOR_END + depth, this.getCurrentBlock()));
        } else if (ifStatement.kind === AstKind.BinaryOperator && ifStatement.opcode === CxxOpcode.LogicalAnd) {
            // && The child of a node must have two child nodes
            stmts.push(...this.cxxIfStatementToStmts(ifStatement.inner[0], depth + 1));
            stmts.push(new DummyStmt(ArkCxxIRTransformer.DUMMY_IF_OPERATOR_AND_SIGNAL + depth, this.getCurrentBlock()));
            stmts.push(...this.cxxIfStatementToStmts(ifStatement.inner[1], depth + 1));
            stmts.push(new DummyStmt(ArkCxxIRTransformer.DUMMY_IF_OPERATOR_END + depth, this.getCurrentBlock()));
        } else if (ifStatement.kind === AstKind.ParenExpr) {
            return this.cxxIfStatementToStmts(ifStatement.inner[0], depth);
        } else {
            const {
                value: conditionExpr,
                valueOriginalPositions: conditionExprPositions,
                stmts: conditionStmts,
            } = this.ArkCxxValueTransformer.cxxConditionToValueAndStmts(ifStatement);
            stmts.push(...conditionStmts);
            const ifStmt = new ArkIfStmt(conditionExpr as ArkConditionExpr, this.getCurrentBlock());
            ifStmt.setOperandOriginalPositions(conditionExprPositions);
            stmts.push(ifStmt);
            if (context) {
                context.conditionExpr = conditionExpr;
            }
        }
        return stmts;
    }

    private cxxThrowStatementToStmts(throwStatement: CxxAstNode): Stmt[] {
        const stmts: Stmt[] = [];
        let { value: throwValue, valueOriginalPositions: throwValuePositions, stmts: throwStmts } = this.cxxNodeToValueAndStmts(throwStatement.inner[0]);
        if (throwStatement.inner.length === 0 && this.catchedExceptions.length !== 0) {
            throwValue = this.catchedExceptions[this.catchedExceptions.length - 1];
        }
        stmts.push(...throwStmts);
        const throwStmt = new ArkThrowStmt(throwValue, this.getCurrentBlock());
        throwStmt.setOperandOriginalPositions(throwValuePositions);
        stmts.push(throwStmt);
        return stmts;
    }

    public cxxMapStmtsToTsStmt(stmts: Stmt[], node: CxxAstNode): void {
        for (const stmt of stmts) {
            if (!stmt.getOriginFullPosition()) {
                stmt.setOriginFullPosition(FullPosition.cxxBuildFromNode(node, this.cxxSourceFile));
            }
        }
    }

    /**
     * Converts a C++ token to the corresponding unary operator.
     *
     * @param token - The C++ token to be converted.
     * @returns - The corresponding `UnaryOperator` if the token matches, otherwise `null`.
     */
    public static cxxTokenToUnaryOperator(token: string): UnaryOperator | null {
        switch (token) {
            case '-':
                return UnaryOperator.Neg;
            case '~':
                return UnaryOperator.BitwiseNot;
            case '!':
                return UnaryOperator.LogicalNot;
            case '&':
                return UnaryOperator.Addr;
            case '*':
                return UnaryOperator.Deref;
            default:
        }
        return null;
    }

    public generateAssignStmtForValue(value: Value, valueOriginalPositions: FullPosition[]): ValueAndStmts {
        const stmts: Stmt[] = [];
        const temp = this.generateAssignStmtForValueInto(value, valueOriginalPositions, stmts);
        return {
            value: temp.value,
            valueOriginalPositions: temp.positions,
            stmts,
        };
    }

    public generateAssignStmtForValueInto(value: Value, valueOriginalPositions: FullPosition[], stmts: Stmt[]): ValueInfo<Local> {
        let valueType: Type;
        if (value instanceof ArkUnopExpr) {
            valueType = this.buildTypeForUnopExpr(value);
        } else if (value instanceof ArkNormalBinopExpr) {
            valueType = this.buildTypeForBinOpExpr(value);
        } else if (value instanceof ArkArrayRef) {
            valueType = this.buildTypeForArrayRefExpr(value);
        } else if (value instanceof ArkInstanceInvokeExpr) {
            valueType = value.getMethodSignature().getMethodSubSignature().getReturnType();
        } else {
            valueType = value.getType();
        }
        const leftOp = this.ArkCxxValueTransformer.generateTempLocal(internChild(valueType));
        if (valueOriginalPositions.length === 0) {
            return { value: leftOp, positions: [] };
        }
        const leftOpPosition = valueOriginalPositions[0];
        const assignStmt = new ArkAssignStmt(leftOp, value, this.getCurrentBlock());
        assignStmt.setOperandOriginalPositions([leftOpPosition, ...valueOriginalPositions]);
        stmts.push(assignStmt);
        return {
            value: leftOp,
            positions: [leftOpPosition],
        };
    }

    private buildTypeForUnopExpr(value: ArkUnopExpr): Type {
        const opType = value.getOp().getType();
        const opCode = value.getOperator();
        let valueType: Type;
        switch (opCode) {
            case UnaryOperator.Addr:
                if (opType instanceof PointerType) {
                    valueType = new PointerType(opType.getBaseType(), opType.getLevel() + 1);
                } else {
                    valueType = new PointerType(opType, 1);
                }
                break;
            case UnaryOperator.Deref:
                valueType = this.buildTypeForDerefExpr(opType);
                break;
            default:
                valueType = opType;
        }
        return valueType;
    }

    private buildTypeForDerefExpr(opType: Type | PointerType): Type {
        if (opType instanceof PointerType) {
            if (opType.getLevel() === 1) {
                return opType.getBaseType();
            } else {
                return new PointerType(opType.getBaseType(), opType.getLevel() - 1);
            }
        }
        return opType;
    }

    private buildTypeForBinOpExpr(value: ArkNormalBinopExpr): Type {
        const valueOpCode = value.getOperator();
        if (valueOpCode !== NormalBinaryOperator.Addition && valueOpCode !== NormalBinaryOperator.Subtraction) {
            return value.getType();
        }
        const opValue1Type = value.getOp1().getType();
        const opValue2Type = value.getOp2().getType();
        if (opValue1Type instanceof PointerType) {
            return opValue1Type;
        } else if (opValue2Type instanceof PointerType) {
            return opValue2Type;
        }
        return value.getType();
    }

    private buildTypeForArrayRefExpr(value: ArkArrayRef): Type {
        const valueBaseType = value.getBase().getType();
        if (valueBaseType instanceof ArrayType) {
            const dimension = valueBaseType.getDimension();
            const baseTypeOfArray = valueBaseType.getBaseType();
            if (dimension === 1) {
                return baseTypeOfArray;
            }
            // Handle multi-dimension array
            return resolveChild(ArrayType.getOrCreate(internChild(baseTypeOfArray), dimension - 1));
        } else if (valueBaseType instanceof StringType) {
            return CxxCharType.getInstance(CxxTypeSigned.UNKNOWN, CxxTypeBitWidth.EIGHT_BITS, CxxStdTypeName.CHAR);
        }
        return value.getBase().getType();
    }

    public setBuilderMethodContextFlag(builderMethodContextFlag: boolean): void {}
}
