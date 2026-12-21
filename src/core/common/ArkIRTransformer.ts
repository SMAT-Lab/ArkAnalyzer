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

import { SdkUtils } from './SdkUtils';
import {
    AbstractInvokeExpr,
    AliasTypeExpr,
    ArkCastExpr,
    ArkConditionExpr,
    ArkInstanceInvokeExpr,
    ArkStaticInvokeExpr,
    BinaryOperator,
    NormalBinaryOperator,
    RelationalBinaryOperator,
    UnaryOperator,
} from '../base/Expr';
import { ArkCaughtExceptionRef, ArkInstanceFieldRef, ArkParameterRef, ArkThisRef, GlobalRef } from '../base/Ref';
import { Value } from '../base/Value';
import * as ts from 'ohos-typescript';
import { Local } from '../base/Local';
import { ArkAliasTypeDefineStmt, ArkAssignStmt, ArkIfStmt, ArkInvokeStmt, ArkReturnStmt, ArkReturnVoidStmt, ArkThrowStmt, Stmt } from '../base/Stmt';
import { AliasType, BooleanType, ClassType, UnclearReferenceType, UnknownType, VoidType, internChild, resolveChild } from '../base/Type';
import { ValueUtil } from './ValueUtil';
import { AliasTypeSignature, FieldSignature, MethodSignature, MethodSubSignature } from '../model/ArkSignature';

import { IRUtils } from './IRUtils';
import { ArkMethod } from '../model/ArkMethod';
import { buildArkMethodFromArkClass } from '../model/builder/ArkMethodBuilder';
import { COMPONENT_CREATE_FUNCTION, COMPONENT_IF, COMPONENT_REPEAT } from './EtsConst';
import { FullPosition, LineCol } from '../base/Position';
import { ModelUtils } from './ModelUtils';
import { SignatureCanonicalizerRegistry } from './SignatureCanonicalizerRegistry';
import { Builtin } from './Builtin';
import { CompactMap } from '../../utils/HighPerfUtils/CompactMap';
import { CONSTRUCTOR_NAME, DEFAULT, PROMISE } from './TSConst';
import { buildModifiers, buildTypeParameters } from '../model/builder/builderUtils';
import { cloneText } from './StringUtils';
import { ArkValueTransformer } from './ArkValueTransformer';
import { ImportInfo, ImportType } from '../model/ArkImport';
import { buildNormalArkClassFromArkMethod } from '../model/builder/ArkClassBuilder';
import { ArkClass } from '../model/ArkClass';
import { ModifierType } from '../model/ArkBaseModel';
import { ArkFile } from '../model/ArkFile';
import { ArkNamespace } from '../model/ArkNamespace';
import type { BasicBlock } from '../graph/BasicBlock';

export type ValueAndStmts = {
    value: Value;
    valueOriginalPositions: FullPosition[]; // original positions of value and its uses
    stmts: Stmt[];
};

export type ValueInfo<T extends Value = Value> = {
    value: T;
    positions: FullPosition[]; // original positions of value and its uses
};

export class DummyStmt extends Stmt {
    /** @deprecated Use `new DummyStmt(text, block)`. */
    constructor(text: string);
    constructor(text: string, block: BasicBlock);
    constructor(text: string, block?: BasicBlock) {
        super(block);
        this.text = text;
    }

    public toString(): string {
        return this.text!;
    }
}

export class ArkIRTransformer {
    public static readonly DUMMY_LOOP_INITIALIZER_STMT = 'LoopInitializer';
    public static readonly DUMMY_CONDITIONAL_OPERATOR = 'ConditionalOperator';
    public static readonly DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT = ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR + 'IfTrue';
    public static readonly DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT = ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR + 'IfFalse';
    public static readonly DUMMY_CONDITIONAL_OPERATOR_END_STMT = ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR + 'End';
    public static readonly DUMMY_IF_OPERATOR_AND_SIGNAL = 'If(&&)';
    public static readonly DUMMY_IF_OPERATOR_OR_SIGNAL = 'If(||)';
    public static readonly DUMMY_IF_OPERATOR_END = 'IfEnd';

    private currentBlock?: BasicBlock;
    protected sourceFile: ts.SourceFile;
    protected declaringMethod: ArkMethod;
    protected _declaringClass: ArkClass;
    protected _declaringNamespace?: ArkNamespace;
    protected _declaringFile: ArkFile;
    protected inBuilderMethod = false;
    protected builderMethodContextFlag = false;
    protected arkValueTransformer: ArkValueTransformer;

    constructor(sourceFile: ts.SourceFile, declaringMethod: ArkMethod) {
        this.sourceFile = sourceFile;
        this.declaringMethod = declaringMethod;
        this._declaringClass = this.declaringMethod.getDeclaringArkClass();
        this._declaringNamespace = this._declaringClass.getDeclaringArkNamespace();
        this._declaringFile = this._declaringClass.getDeclaringArkFile();
        this.inBuilderMethod = ModelUtils.isArkUIBuilderMethod(declaringMethod);
        this.arkValueTransformer = new ArkValueTransformer(this, sourceFile, this.declaringMethod);
    }

    public withBlock<T>(block: BasicBlock, fn: () => T): T {
        const previous = this.currentBlock;
        this.currentBlock = block;
        try {
            return fn();
        } finally {
            this.currentBlock = previous;
        }
    }

    public getCurrentBlock(): BasicBlock {
        if (!this.currentBlock) {
            throw new Error('current basic block is not set during IR transformation');
        }
        return this.currentBlock;
    }

    public get declaringClass(): ArkClass {
        return this._declaringClass;
    }

    public get declaringNamespace(): ArkNamespace | undefined {
        return this._declaringNamespace;
    }

    public get declaringFile(): ArkFile {
        return this._declaringFile;
    }

    public getLocals(): Set<Local> {
        return this.arkValueTransformer.getLocals();
    }

    public getGlobals(): CompactMap<string, GlobalRef> | null {
        return this.arkValueTransformer.getGlobals();
    }

    public getThisLocal(): Local {
        return this.arkValueTransformer.getThisLocal();
    }

    public getAliasTypeMap(): Map<string, [AliasType, ArkAliasTypeDefineStmt]> {
        return this.arkValueTransformer.getAliasTypeMap();
    }

    public prebuildStmts(): Stmt[] {
        const stmts: Stmt[] = [];
        let index = 0;
        for (const methodParameter of this.declaringMethod.getParameters()) {
            const parameterRef = new ArkParameterRef(index, methodParameter.getTypeID());
            const stmt = new ArkAssignStmt(
                this.arkValueTransformer.addNewLocal(methodParameter.getName(), parameterRef.getTypeID()),
                parameterRef,
                this.getCurrentBlock()
            );
            const paramPosition = this.declaringMethod.getBodyBuilder()?.getParamsPositions().get(methodParameter.getName()) ?? FullPosition.DEFAULT;
            stmt.setOperandOriginalPositions([paramPosition, paramPosition]);
            stmts.push(stmt);
            index++;
        }

        const thisRef = new ArkThisRef(this.arkValueTransformer.getThisLocal().getTypeID());
        stmts.push(new ArkAssignStmt(this.arkValueTransformer.getThisLocal(), thisRef, this.getCurrentBlock()));
        return stmts;
    }

    public tsNodeToStmts(node: ts.Node): Stmt[] {
        let stmts: Stmt[] = [];
        if (ts.isExpressionStatement(node)) {
            stmts = this.expressionStatementToStmts(node);
        } else if (ts.isTypeAliasDeclaration(node)) {
            stmts = this.typeAliasDeclarationToStmts(node);
        } else if (ts.isBlock(node)) {
            stmts = this.blockToStmts(node);
        } else if (ts.isForStatement(node)) {
            stmts = this.forStatementToStmts(node);
        } else if (ts.isForInStatement(node) || ts.isForOfStatement(node)) {
            stmts = this.rangeForStatementToStmts(node);
        } else if (ts.isWhileStatement(node)) {
            stmts = this.whileStatementToStmts(node);
        } else if (ts.isDoStatement(node)) {
            stmts = this.doStatementToStmts(node);
        } else if (ts.isVariableStatement(node)) {
            stmts = this.variableStatementToStmts(node);
        } else if (ts.isVariableDeclarationList(node)) {
            stmts = this.variableDeclarationListToStmts(node);
        } else if (ts.isIfStatement(node)) {
            stmts = this.ifStatementToStmts(node);
        } else if (ts.isBreakStatement(node) || ts.isContinueStatement(node)) {
            stmts = this.gotoStatementToStmts(node);
        } else if (ts.isThrowStatement(node)) {
            stmts = this.throwStatementToStmts(node);
        } else if (ts.isCatchClause(node)) {
            stmts = this.catchClauseToStmts(node);
        } else if (ts.isReturnStatement(node)) {
            stmts = this.returnStatementToStmts(node);
        } else if (ts.isFunctionDeclaration(node)) {
            stmts = this.functionDeclarationToStmts(node);
        } else if (ts.isExportAssignment(node)) {
            stmts = this.expressionInExportToStmts(node.expression);
        } else if (ts.isClassDeclaration(node)) {
            stmts = this.classDeclarationToStmts(node);
        } else if (ts.isParameter(node)) {
            stmts = this.parameterToStmts(node);
        }

        this.mapStmtsToTsStmt(stmts, node);
        if (stmts.length > 0) {
            IRUtils.setComments(stmts[0], node, this.sourceFile, this.declaringFile.getScene().getOptions());
        }
        return stmts;
    }

    public tsNodeToValueAndStmts(node: ts.Node): ValueAndStmts {
        return this.arkValueTransformer.tsNodeToValueAndStmts(node);
    }

    public tsNodeToValueAndStmtsInto(node: ts.Node, out: Stmt[]): ValueInfo {
        return this.arkValueTransformer.tsNodeToValueAndStmtsInto(node, out);
    }

    protected functionDeclarationToStmts(functionDeclarationNode: ts.FunctionDeclaration): Stmt[] {
        const arkMethod = new ArkMethod(this.declaringClass.getClassSigID());
        if (this.builderMethodContextFlag) {
            ModelUtils.implicitArkUIBuilderMethods.add(arkMethod);
        }
        buildArkMethodFromArkClass(functionDeclarationNode, this.declaringClass, arkMethod, this.sourceFile, this.declaringMethod);
        return [];
    }

    protected classDeclarationToStmts(node: ts.ClassDeclaration): Stmt[] {
        const cls = new ArkClass(this.declaringFile.getFileSigID(), this.declaringNamespace?.getNamespaceSigID());
        buildNormalArkClassFromArkMethod(node, cls, this.sourceFile, this.declaringMethod);
        // Register the bare source name → ClassSigID binding on the declaring method so that
        // references (new / type annotation) resolve deterministically along the method scope
        // chain during inference, instead of relying on file-level fuzzy prefix matching over
        // the composed name (`Local$Outer-m`). The map key is the bare source name; the class
        // model itself keeps the composed name.
        if (node.name) {
            this.declaringMethod.registerLocalClass(cloneText(node.name.text), cls.getClassSigID());
        }
        return [];
    }

    // This is only used to add class property assign stmts into constructor when it is with parameter property.
    private parameterPropertyToStmts(paramNode: ts.ParameterDeclaration): Stmt[] {
        let stmts: Stmt[] = [];
        let fieldName: string;
        if (ts.isIdentifier(paramNode.name)) {
            fieldName = cloneText(paramNode.name.text);
        } else if (ts.isObjectBindingPattern(paramNode.name)) {
            // TODO
            return stmts;
        } else if (ts.isArrayBindingPattern(paramNode.name)) {
            // TODO
            return stmts;
        } else {
            return stmts;
        }
        if (paramNode.modifiers === undefined || !ts.isIdentifier(paramNode.name)) {
            return [];
        }
        const fieldSignature = this.declaringClass.getFieldWithName(fieldName)?.getSignature();
        const paramLocal = Array.from(this.getLocals()).find(local => local.getName() === fieldName);
        if (fieldSignature === undefined || paramLocal === undefined) {
            return [];
        }
        const leftOp = new ArkInstanceFieldRef(this.getThisLocal(), fieldSignature);
        const fieldAssignStmt = new ArkAssignStmt(leftOp, paramLocal, this.getCurrentBlock());
        fieldAssignStmt.setOperandOriginalPositions([FullPosition.DEFAULT, FullPosition.DEFAULT, FullPosition.DEFAULT]);

        // If the parameter has initializer, the related stmts should be added into class instance init method.
        const instInitMethodCfg = this.declaringClass.getInstanceInitMethodOrNull()?.getBody()?.getCfg();
        const instInitBlock = instInitMethodCfg?.getStartingBlock();
        const instInitStmts = instInitBlock?.getStmts();
        if (paramNode.initializer && instInitStmts && instInitBlock) {
            // Capture the trailing return before constructing/auto-adding more statements to the block.
            const returnStmt = instInitStmts[instInitStmts.length - 1];
            const {
                value: instanceInitValue,
                valueOriginalPositions: instanceInitPositions,
                stmts: instanceInitStmts,
            } = this.withBlock(instInitBlock, () => this.tsNodeToValueAndStmts(paramNode.initializer!));
            const instanceAssignStmt = new ArkAssignStmt(leftOp, instanceInitValue, instInitBlock);
            instanceAssignStmt.setOperandOriginalPositions([FullPosition.DEFAULT, FullPosition.DEFAULT, ...instanceInitPositions]);
            const newInstanceInitStmts = [...instanceInitStmts, instanceAssignStmt];

            if (returnStmt) {
                instInitBlock.insertBefore(newInstanceInitStmts, returnStmt);
            }
        }
        return [fieldAssignStmt];
    }

    private parameterToStmts(paramNode: ts.ParameterDeclaration): Stmt[] {
        if (this.declaringMethod.getName() === CONSTRUCTOR_NAME && paramNode.modifiers) {
            return this.parameterPropertyToStmts(paramNode);
        }

        let stmts: Stmt[] = [];
        if (paramNode.initializer === undefined) {
            return stmts;
        }

        let paramName: string;
        if (ts.isIdentifier(paramNode.name)) {
            paramName = cloneText(paramNode.name.text);
        } else if (ts.isObjectBindingPattern(paramNode.name)) {
            // TODO
            return stmts;
        } else if (ts.isArrayBindingPattern(paramNode.name)) {
            // TODO
            return stmts;
        } else {
            return stmts;
        }

        const paramLocal = Array.from(this.getLocals()).find(local => local.getName() === paramName);
        if (paramLocal === undefined) {
            return stmts;
        }

        const currConditionalOperatorIndex = this.arkValueTransformer.conditionalOperatorNo++;
        const ifStmt = new ArkIfStmt(
            new ArkConditionExpr(paramLocal, ValueUtil.getUndefinedConst(), RelationalBinaryOperator.Equality),
            this.getCurrentBlock()
        );
        ifStmt.setOperandOriginalPositions([FullPosition.DEFAULT, FullPosition.DEFAULT]);
        stmts.push(ifStmt);
        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));

        const { value: paramInitValue, positions: paramInitPositions } = this.tsNodeToValueAndStmtsInto(paramNode.initializer!, stmts);

        const assignStmt = new ArkAssignStmt(paramLocal, paramInitValue, this.getCurrentBlock());
        assignStmt.setOperandOriginalPositions([FullPosition.DEFAULT, ...paramInitPositions]);
        stmts.push(assignStmt);
        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));
        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_END_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));
        return stmts;
    }

    public handleExpressionValueWithTempVarIfNeeded(value: Value, positions: FullPosition[], stmts: Stmt[]): ValueInfo {
        if (IRUtils.moreThanOneAddress(value)) {
            return this.generateAssignStmtForValueInto(value, positions, stmts);
        }
        return { value, positions };
    }

    private returnStatementToStmts(returnStatement: ts.ReturnStatement): Stmt[] {
        const stmts: Stmt[] = [];
        let returnTypeID: number;
        if (returnStatement.expression) {
            let { value: exprValue, positions: exprPositions } = this.tsNodeToValueAndStmtsInto(returnStatement.expression, stmts);
            const { value: processedValue, positions: processedPositions } = this.handleExpressionValueWithTempVarIfNeeded(exprValue, exprPositions, stmts);
            const returnStmt = new ArkReturnStmt(processedValue, this.getCurrentBlock());
            returnStmt.setOperandOriginalPositions(processedPositions);
            stmts.push(returnStmt);
            returnTypeID = processedValue.getTypeID();
        } else {
            stmts.push(new ArkReturnVoidStmt(this.getCurrentBlock()));
            returnTypeID = VoidType.getInstanceID();
        }
        if (returnTypeID !== UnknownType.getInstanceID() && this.declaringMethod.getSubSignature().getReturnTypeID() === UnknownType.getInstanceID()) {
            if (this.declaringMethod.containsModifier(ModifierType.ASYNC)) {
                const promise = SdkUtils.getSdkGlobal(PROMISE);
                if (promise instanceof ArkClass) {
                    this.declaringMethod.getSubSignature().setReturnTypeID(ClassType.getOrCreate(promise.getSignature(), [returnTypeID]));
                } else {
                    this.declaringMethod.getSubSignature().setReturnTypeID(UnclearReferenceType.getOrCreate(PROMISE, [returnTypeID]));
                }
            } else {
                this.declaringMethod.getSubSignature().setReturnTypeID(returnTypeID);
            }
        }
        return stmts;
    }

    private blockToStmts(block: ts.Block): Stmt[] {
        const stmts: Stmt[] = [];
        for (const statement of block.statements) {
            this.tsNodeToStmts(statement).forEach(stmt => stmts.push(stmt));
        }
        return stmts;
    }

    private expressionStatementToStmts(expressionStatement: ts.ExpressionStatement): Stmt[] {
        const exprNode = expressionStatement.expression;
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: stmts } = this.tsNodeToValueAndStmts(exprNode);
        if (exprValue instanceof AbstractInvokeExpr) {
            this.addInvokeStmts(exprValue, exprPositions, stmts);
        } else if (this.shouldGenerateExtraAssignStmt(exprNode)) {
            this.generateAssignStmtForValueInto(exprValue, exprPositions, stmts);
        }
        return stmts;
    }

    private addInvokeStmts(invokeExpr: AbstractInvokeExpr, exprPositions: FullPosition[], stmts: Stmt[]): void {
        const invokeStmt = new ArkInvokeStmt(invokeExpr, this.getCurrentBlock());
        invokeStmt.setOperandOriginalPositions(exprPositions);
        stmts.push(invokeStmt);

        let hasRepeat: boolean = false;
        for (const stmt of stmts) {
            if (stmt instanceof ArkAssignStmt && stmt.getRightOp() instanceof ArkStaticInvokeExpr) {
                const rightOp = stmt.getRightOp() as ArkStaticInvokeExpr;
                if (rightOp.getMethodSignature().getMethodSubSignature().getMethodName() === COMPONENT_REPEAT) {
                    const createMethodSignature = ModelUtils.getOrCreateComponentMethodSig(COMPONENT_REPEAT, COMPONENT_CREATE_FUNCTION);
                    const createInvokeExpr = new ArkStaticInvokeExpr(createMethodSignature, rightOp.getArgs());
                    stmt.setRightOp(createInvokeExpr);
                    hasRepeat = true;
                }
            }
        }
        if (hasRepeat) {
            const popInvokeStmt = this.arkValueTransformer.generateComponentPopStmts(COMPONENT_REPEAT);
            stmts.push(popInvokeStmt);
        }
    }

    private shouldGenerateExtraAssignStmt(expression: ts.Expression): boolean {
        if (ts.isParenthesizedExpression(expression)) {
            return this.shouldGenerateExtraAssignStmt(expression.expression);
        }
        if (
            (ts.isBinaryExpression(expression) &&
                (expression.operatorToken.kind === ts.SyntaxKind.FirstAssignment ||
                    ArkValueTransformer.isCompoundAssignmentOperator(expression.operatorToken.kind))) ||
            ts.isEtsComponentExpression(expression) ||
            ts.isVoidExpression(expression) ||
            ts.isNewExpression(expression) ||
            ts.isCallExpression(expression) ||
            (ts.isPrefixUnaryExpression(expression) &&
                (expression.operator === ts.SyntaxKind.PlusPlusToken || expression.operator === ts.SyntaxKind.MinusMinusToken)) ||
            (ts.isPostfixUnaryExpression(expression) &&
                (expression.operator === ts.SyntaxKind.PlusPlusToken || expression.operator === ts.SyntaxKind.MinusMinusToken))
        ) {
            return false;
        }

        return true;
    }

    private typeAliasDeclarationToStmts(typeAliasDeclaration: ts.TypeAliasDeclaration): Stmt[] {
        const aliasName = cloneText(typeAliasDeclaration.name.text);
        const rightOp = typeAliasDeclaration.type;
        const aliasSignature = new AliasTypeSignature(aliasName, this.declaringMethod.getSignature());
        const aliasModifiers = typeAliasDeclaration.modifiers ? buildModifiers(typeAliasDeclaration) : 0;
        let genericTypeIDs: number[] | undefined;
        let genericContext: Map<string, number> | undefined;
        if (typeAliasDeclaration.typeParameters) {
            const genericTypes = buildTypeParameters(typeAliasDeclaration.typeParameters, this.sourceFile, this.declaringMethod);
            genericTypeIDs = genericTypes.map(t => internChild(t));
            genericContext = new Map<string, number>();
            genericTypes.forEach((gt, i) => genericContext!.set(gt.getName(), genericTypeIDs![i]));
        }
        let rightTypeID = this.arkValueTransformer.resolveTypeNode(rightOp, genericContext);

        const aliasTypeID = AliasType.getOrCreate(aliasName, rightTypeID, aliasSignature, genericTypeIDs);
        const aliasType = resolveChild(aliasTypeID) as AliasType;
        aliasType.setModifiers(aliasModifiers);

        let expr = this.generateAliasTypeExpr(rightOp, aliasType);

        if ((ts.isTypeQueryNode(rightOp) || ts.isTypeReferenceNode(rightOp)) && rightOp.typeArguments) {
            let realGenericTypeIDs: number[] = [];
            rightOp.typeArguments.forEach(typeArgument => {
                realGenericTypeIDs.push(this.arkValueTransformer.resolveTypeNode(typeArgument));
            });
            expr.setRealGenericTypes(realGenericTypeIDs);
        }

        const modifiers = typeAliasDeclaration.modifiers ? buildModifiers(typeAliasDeclaration) : 0;
        aliasType.setModifiers(modifiers);

        const aliasTypeDefineStmt = new ArkAliasTypeDefineStmt(aliasTypeID, expr, this.getCurrentBlock());
        const leftPosition = FullPosition.buildFromNode(typeAliasDeclaration.name, this.sourceFile);
        const rightPosition = FullPosition.buildFromNode(rightOp, this.sourceFile);
        const operandOriginalPositions = [leftPosition, rightPosition];
        aliasTypeDefineStmt.setOperandOriginalPositions(operandOriginalPositions);

        this.getAliasTypeMap().set(aliasName, [aliasType, aliasTypeDefineStmt]);

        return [aliasTypeDefineStmt];
    }

    protected generateAliasTypeExpr(rightOp: ts.TypeNode, aliasType: AliasType): AliasTypeExpr {
        let rightType = aliasType.getOriginalType();
        let expr: AliasTypeExpr;
        if (ts.isImportTypeNode(rightOp)) {
            expr = this.resolveImportTypeNode(rightOp);
        } else if (ts.isTypeQueryNode(rightOp)) {
            const localName = cloneText(rightOp.exprName.getText(this.sourceFile));
            const originalLocal = Array.from(this.arkValueTransformer.getLocals()).find(local => local.getName() === localName);
            if (originalLocal === undefined || rightType instanceof UnclearReferenceType) {
                expr = new AliasTypeExpr(new Local(localName, rightType), true);
            } else {
                expr = new AliasTypeExpr(originalLocal, true);
            }
        } else if (ts.isTypeReferenceNode(rightOp)) {
            // For type A = B<number> stmt and B is also an alias type with the same scope of A,
            // rightType here is AliasType with real generic type number.
            // The originalObject in expr should be the object without real generic type, so try to find it in this scope.
            if (rightType instanceof AliasType) {
                const existAliasType = this.getAliasTypeMap().get(rightType.getName());
                if (existAliasType) {
                    expr = new AliasTypeExpr(existAliasType[0], false);
                } else {
                    expr = new AliasTypeExpr(rightType, false);
                }
            } else {
                expr = new AliasTypeExpr(rightType, false);
            }
        } else {
            expr = new AliasTypeExpr(rightType, false);

            // 对于type A = {x:1, y:2}语句，当前阶段即可精确获取ClassType类型，需找到对应的ArkClass作为originalObject
            // 对于其他情况此处为UnclearReferenceTye并由类型推导进行查找和处理
            if (rightType instanceof ClassType) {
                // TypeLiteral 的 ClassType 唯一生成路径是"构建即 addArkClass 注册、签名即归属"，签名直查必命中，无需按名兜底
                const classObject = SignatureCanonicalizerRegistry.getInstance().getClassBySig(rightType.getClassSignature());
                if (classObject) {
                    expr.setOriginalObject(classObject);
                }
            }
        }
        return expr;
    }

    private resolveImportTypeNode(importTypeNode: ts.ImportTypeNode): AliasTypeExpr {
        let importFrom = '';
        let importClauseName = '';

        if (ts.isLiteralTypeNode(importTypeNode.argument)) {
            if (ts.isStringLiteral(importTypeNode.argument.literal)) {
                importFrom = cloneText(importTypeNode.argument.literal.text);
            }
        }

        const importQualifier = importTypeNode.qualifier;
        if (importQualifier !== undefined) {
            importClauseName = cloneText(importQualifier.getText(this.sourceFile));
        }

        let importInfo = new ImportInfo();
        importInfo.build(importClauseName, ImportType.TYPE_ALIAS_IMPORT, importFrom, FullPosition.buildFromNode(importTypeNode, this.sourceFile), 0);
        importInfo.setDeclaringArkFile(this.declaringFile);

        return new AliasTypeExpr(importInfo, importTypeNode.isTypeOf);
    }

    public switchStatementToValueAndStmts(switchStatement: ts.SwitchStatement): ValueAndStmts[] {
        const valueAndStmtsOfSwitchAndCases: ValueAndStmts[] = [];
        const switchExprResult = this.tsNodeToValueAndStmts(switchStatement.expression);
        const exprStmts: Stmt[] = switchExprResult.stmts;
        let exprValue = switchExprResult.value;
        let exprPositions = switchExprResult.valueOriginalPositions;
        if (IRUtils.moreThanOneAddress(exprValue)) {
            const temp = this.generateAssignStmtForValueInto(exprValue, exprPositions, exprStmts);
            exprValue = temp.value;
            exprPositions = temp.positions;
        }
        valueAndStmtsOfSwitchAndCases.push({
            value: exprValue,
            valueOriginalPositions: exprPositions,
            stmts: exprStmts,
        });

        for (const clause of switchStatement.caseBlock.clauses) {
            if (ts.isCaseClause(clause)) {
                const clauseStmts: Stmt[] = [];
                let { value: clauseValue, positions: clausePositions } = this.tsNodeToValueAndStmtsInto(clause.expression, clauseStmts);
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

    private forStatementToStmts(forStatement: ts.ForStatement): Stmt[] {
        const stmts: Stmt[] = [];
        if (forStatement.initializer) {
            this.tsNodeToValueAndStmtsInto(forStatement.initializer, stmts);
        }
        const dummyInitializerStmt = new DummyStmt(ArkIRTransformer.DUMMY_LOOP_INITIALIZER_STMT, this.getCurrentBlock());
        stmts.push(dummyInitializerStmt);

        if (forStatement.condition) {
            this.processLogicalBinaryExprToStmts(forStatement.condition).forEach(stmt => stmts.push(stmt));
        } else {
            // The omitted condition always evaluates to true.
            const trueConstant = ValueUtil.getBooleanConstant(true);
            const conditionExpr = new ArkConditionExpr(trueConstant, trueConstant, RelationalBinaryOperator.Equality);
            stmts.push(new ArkIfStmt(conditionExpr, this.getCurrentBlock()));
        }
        if (forStatement.incrementor) {
            this.tsNodeToValueAndStmtsInto(forStatement.incrementor, stmts);
        }
        return stmts;
    }

    private rangeForStatementToStmts(forOfStatement: ts.ForOfStatement | ts.ForInStatement): Stmt[] {
        const stmts: Stmt[] = [];
        let { value: iterableValue, positions: iterablePositions } = this.tsNodeToValueAndStmtsInto(forOfStatement.expression, stmts);
        if (!(iterableValue instanceof Local)) {
            ({ value: iterableValue, positions: iterablePositions } =
                this.generateAssignStmtForValueInto(iterableValue, iterablePositions, stmts));
        }
        // 教训存档（实证定案，勿再常量化）：iterator/next stub 必须每循环 new 独立实例。共享实例（常量化）的断点在 ValueInference.preInfer 守卫——先推导的
        // 循环 retireWithReplacement 共享 temp 行后，跟随循环的 expr 在 preInfer 时 getMethodSignature() 物化返回真实签名（lib.es2015）→
        // needInfer(真实文件)=false 且 isUnclearType(IterableIterator<T>)=false（泛型实参不参与）→ 整个推导被跳过 → realGenericTypes 无人设置 → item
        // 停留形式泛参 T → unknown。
        // "待解析"是 per-expr 语义，共享 temp 行的"已解析"状态会传染给所有共享者——与 toString / 实例缓存同根因（归宿垄断）。
        const iteratorMethodSubSignature = new MethodSubSignature(Builtin.ITERATOR_FUNCTION, [], Builtin.ITERATOR_CLASS_TYPE_ID);
        const iteratorMethodSignature = new MethodSignature(0, iteratorMethodSubSignature);
        const iteratorInvokeExpr = new ArkInstanceInvokeExpr(iterableValue as Local, iteratorMethodSignature, []);
        const iteratorInvokeExprPositions = [iterablePositions[0], ...iterablePositions];
        const { value: iterator, positions: iteratorPositions } = this.generateAssignStmtForValueInto(
            iteratorInvokeExpr,
            iteratorInvokeExprPositions,
            stmts
        );
        (iterator as Local).setTypeID(Builtin.ITERATOR_CLASS_TYPE_ID);

        const iteratorNextMethodSubSignature = new MethodSubSignature(Builtin.ITERATOR_NEXT, [], Builtin.ITERATOR_RESULT_CLASS_TYPE_ID);
        const nextMethodSignature = new MethodSignature(0, iteratorNextMethodSubSignature);
        const iteratorNextInvokeExpr = new ArkInstanceInvokeExpr(iterator as Local, nextMethodSignature, []);
        const iteratorNextInvokeExprPositions = [iteratorPositions[0], ...iteratorPositions];
        const { value: iteratorResult, positions: iteratorResultPositions } = this.generateAssignStmtForValueInto(
            iteratorNextInvokeExpr,
            iteratorNextInvokeExprPositions,
            stmts
        );
        (iteratorResult as Local).setTypeID(Builtin.ITERATOR_RESULT_CLASS_TYPE_ID);
        // Object path: the IteratorResult stub is unclear and is routed to the temp
        // canonicalizer inside the constructor — no formal interning without a model.
        const doneFieldSignature = new FieldSignature(
            Builtin.ITERATOR_RESULT_DONE, Builtin.ITERATOR_RESULT_CLASS_SIGNATURE, BooleanType.getInstanceID(), false);
        const doneFieldRef = new ArkInstanceFieldRef(iteratorResult as Local, doneFieldSignature);
        const doneFieldRefPositions = [iteratorResultPositions[0], ...iteratorResultPositions];
        const { value: doneFlag, positions: doneFlagPositions } = this.generateAssignStmtForValueInto(
            doneFieldRef,
            doneFieldRefPositions,
            stmts
        );
        (doneFlag as Local).setTypeID(BooleanType.getInstanceID());
        const conditionExpr = new ArkConditionExpr(doneFlag, ValueUtil.getBooleanConstant(true), RelationalBinaryOperator.InEquality);
        const conditionExprPositions = [doneFlagPositions[0], ...doneFlagPositions, FullPosition.DEFAULT];
        const ifStmt = new ArkIfStmt(conditionExpr, this.getCurrentBlock());
        ifStmt.setOperandOriginalPositions(conditionExprPositions);
        stmts.push(ifStmt);

        const valueFieldSignature = new FieldSignature(
            Builtin.ITERATOR_RESULT_VALUE,
            Builtin.ITERATOR_RESULT_CLASS_SIGNATURE,
            UnknownType.getInstanceID(),
            false
        );
        const valueFieldRef = new ArkInstanceFieldRef(iteratorResult as Local, valueFieldSignature);
        const valueFieldRefPositions = [iteratorResultPositions[0], ...iteratorResultPositions];
        const { value: yieldValue, positions: yieldValuePositions } = this.generateAssignStmtForValueInto(
            valueFieldRef,
            valueFieldRefPositions,
            stmts
        );

        const castExpr = new ArkCastExpr(yieldValue, UnknownType.getInstanceID());
        const castExprPositions = [yieldValuePositions[0], ...yieldValuePositions];
        const initializerNode = forOfStatement.initializer;
        if (ts.isVariableDeclarationList(initializerNode)) {
            const isConst = (initializerNode.flags & ts.NodeFlags.Const) !== 0;
            const {
                value: initValue,
                valueOriginalPositions: initOriPos,
                stmts: initStmts,
            } = this.arkValueTransformer.variableDeclarationToValueAndStmts(initializerNode.declarations[0], isConst, false);
            const assignStmt = new ArkAssignStmt(initValue, castExpr, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([...initOriPos, ...castExprPositions]);
            if (initStmts.length > 0) {
                assignStmt.block?.insertBefore(assignStmt, initStmts[0]);
            }
            stmts.push(assignStmt);
            initStmts.forEach(stmt => stmts.push(stmt));
        } else {
            // initializer maybe an expression
            const { value: initValue, positions: initOriPos } = this.tsNodeToValueAndStmtsInto(initializerNode, stmts);
            const assignStmt = new ArkAssignStmt(initValue, castExpr, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([...initOriPos, ...castExprPositions]);
            stmts.push(assignStmt);
        }
        return stmts;
    }

    private whileStatementToStmts(whileStatement: ts.WhileStatement): Stmt[] {
        const stmts: Stmt[] = [];
        const dummyInitializerStmt = new DummyStmt(ArkIRTransformer.DUMMY_LOOP_INITIALIZER_STMT, this.getCurrentBlock());
        stmts.push(dummyInitializerStmt);

        this.processLogicalBinaryExprToStmts(whileStatement.expression).forEach(stmt => stmts.push(stmt));
        return stmts;
    }

    private doStatementToStmts(doStatement: ts.DoStatement): Stmt[] {
        const stmts: Stmt[] = [];
        this.processLogicalBinaryExprToStmts(doStatement.expression).forEach(stmt => stmts.push(stmt));
        return stmts;
    }

    private variableStatementToStmts(variableStatement: ts.VariableStatement): Stmt[] {
        return this.variableDeclarationListToStmts(variableStatement.declarationList);
    }

    private variableDeclarationListToStmts(variableDeclarationList: ts.VariableDeclarationList): Stmt[] {
        return this.arkValueTransformer.variableDeclarationListToValueAndStmts(variableDeclarationList).stmts;
    }

    private ifStatementToStmts(ifStatement: ts.IfStatement): Stmt[] {
        const stmts: Stmt[] = [];
        this.processLogicalBinaryExprToStmts(ifStatement.expression).forEach(stmt => stmts.push(stmt));
        if (this.inBuilderMethod) {
            this.tsNodeToStmts(ifStatement.thenStatement).forEach(stmt => stmts.push(stmt));
            if (ifStatement.elseStatement) {
                stmts.push(
                    this.arkValueTransformer.generateBuilderIfBranch(
                        1,
                        FullPosition.buildFromNode(ifStatement.elseStatement, this.sourceFile)
                    )
                );
                this.tsNodeToStmts(ifStatement.elseStatement).forEach(stmt => stmts.push(stmt));
            }
            stmts.push(this.arkValueTransformer.generateComponentPopStmts(COMPONENT_IF));
        }
        return stmts;
    }

    /**
     * Recursively parses logical expressions with &&/|| in the TypeScript AST, and decomposes them into an array of
     * statements ordered as [left expression statements → operator marker → right expression statements → end marker].
     */
    private processLogicalBinaryExprToStmts(expression: ts.Expression, depth: number = 0): Stmt[] {
        const stmts: Stmt[] = [];
        if (expression.kind === ts.SyntaxKind.ParenthesizedExpression) {
            expression = (expression as ts.ParenthesizedExpression).expression;
        }
        if (expression.kind === ts.SyntaxKind.BinaryExpression) {
            const expr = expression as ts.BinaryExpression;
            if (expr.operatorToken.kind === ts.SyntaxKind.AmpersandAmpersandToken) {
                this.processLogicalBinaryExprToStmts(expr.left, depth + 1).forEach(stmt => stmts.push(stmt));
                stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_IF_OPERATOR_AND_SIGNAL + depth, this.getCurrentBlock()));
                this.processLogicalBinaryExprToStmts(expr.right, depth + 1).forEach(stmt => stmts.push(stmt));
                stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_IF_OPERATOR_END + depth, this.getCurrentBlock()));
                return stmts;
            }
            if (expr.operatorToken.kind === ts.SyntaxKind.BarBarToken) {
                this.processLogicalBinaryExprToStmts(expr.left, depth + 1).forEach(stmt => stmts.push(stmt));
                stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_IF_OPERATOR_OR_SIGNAL + depth, this.getCurrentBlock()));
                this.processLogicalBinaryExprToStmts(expr.right, depth + 1).forEach(stmt => stmts.push(stmt));
                stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_IF_OPERATOR_END + depth, this.getCurrentBlock()));
                return stmts;
            }
        }
        return this.conditionToStmts(expression);
    }

    private conditionToStmts(expression: ts.Expression): Stmt[] {
        const stmts: Stmt[] = [];
        const {
            value: conditionExpr,
            valueOriginalPositions: conditionExprPositions,
            stmts: conditionStmts,
        } = this.arkValueTransformer.conditionToValueAndStmts(expression);
        conditionStmts.forEach(stmt => stmts.push(stmt));
        if (this.inBuilderMethod) {
            const { value: conditionLocal, positions: conditionLocalPositions } = this.generateAssignStmtForValueInto(
                conditionExpr,
                conditionExprPositions,
                stmts
            );
            const { stmts: createStmts } = this.arkValueTransformer.generateComponentCreationStmts(
                COMPONENT_IF,
                [conditionLocal],
                conditionLocalPositions[0],
                conditionLocalPositions
            );
            createStmts.forEach(stmt => stmts.push(stmt));
            stmts.push(this.arkValueTransformer.generateBuilderIfBranch(0, conditionLocalPositions[0]));
        } else {
            const ifStmt = new ArkIfStmt(conditionExpr as ArkConditionExpr, this.getCurrentBlock());
            ifStmt.setOperandOriginalPositions(conditionExprPositions);
            stmts.push(ifStmt);
        }
        return stmts;
    }

    private gotoStatementToStmts(gotoStatement: ts.BreakStatement | ts.ContinueStatement): Stmt[] {
        return [];
    }

    private throwStatementToStmts(throwStatement: ts.ThrowStatement): Stmt[] {
        const stmts: Stmt[] = [];
        const { value: throwValue, positions: throwValuePositions } = this.tsNodeToValueAndStmtsInto(throwStatement.expression, stmts);

        const { value: processedValue, positions: processedPositions } = this.handleExpressionValueWithTempVarIfNeeded(throwValue, throwValuePositions, stmts);

        const throwStmt = new ArkThrowStmt(processedValue, this.getCurrentBlock());
        throwStmt.setOperandOriginalPositions(processedPositions);
        stmts.push(throwStmt);
        return stmts;
    }

    private catchClauseToStmts(catchClause: ts.CatchClause): Stmt[] {
        const stmts: Stmt[] = [];
        if (catchClause.variableDeclaration) {
            const {
                value: catchValue,
                valueOriginalPositions: catchOriPos,
                stmts: catchStmts,
            } = this.arkValueTransformer.variableDeclarationToValueAndStmts(catchClause.variableDeclaration, false, false);
            const caughtExceptionRef = new ArkCaughtExceptionRef(UnknownType.getInstanceID());
            const assignStmt = new ArkAssignStmt(catchValue, caughtExceptionRef, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions(catchOriPos);
            stmts.push(assignStmt);
            catchStmts.forEach(stmt => stmts.push(stmt));
        }
        return stmts;
    }

    private expressionInExportToStmts(expression: ts.Node): Stmt[] {
        if (ts.isNewExpression(expression) || ts.isObjectLiteralExpression(expression)) {
            return this.newClassInExportToStmts(expression);
        }
        return [];
    }

    private newClassInExportToStmts(expression: ts.NewExpression | ts.ObjectLiteralExpression): Stmt[] {
        let stmts: Stmt[] = [];
        let { value: rightValue, positions: rightPositions } = this.tsNodeToValueAndStmtsInto(expression, stmts);
        let leftValue = this.arkValueTransformer.addNewLocal(DEFAULT);
        let leftPositions = rightPositions;
        const assignStmt = new ArkAssignStmt(leftValue, rightValue, this.getCurrentBlock());
        assignStmt.setOperandOriginalPositions([...leftPositions, ...rightPositions]);
        stmts.push(assignStmt);
        return stmts;
    }

    public mapStmtsToTsStmt(stmts: Stmt[], node: ts.Node): void {
        let first: LineCol | undefined;
        let last: LineCol | undefined;
        for (const stmt of stmts) {
            if (stmt.getStartPositionPacked() !== undefined) {
                continue;
            }
            if (first === undefined) {
                first = FullPosition.buildStartPackedFromNode(node, this.sourceFile);
            }
            if (last === undefined) {
                last = FullPosition.buildEndPackedFromNode(node, this.sourceFile);
            }
            stmt.setOriginFullPositionPacked(first, last);
        }
    }

    public static tokenToUnaryOperator(token: ts.SyntaxKind): UnaryOperator | null {
        switch (token) {
            case ts.SyntaxKind.MinusToken:
                return UnaryOperator.Neg;
            case ts.SyntaxKind.TildeToken:
                return UnaryOperator.BitwiseNot;
            case ts.SyntaxKind.ExclamationToken:
                return UnaryOperator.LogicalNot;
            default:
        }
        return null;
    }

    public static tokenToBinaryOperator(token: ts.SyntaxKind): BinaryOperator | null {
        switch (token) {
            case ts.SyntaxKind.QuestionQuestionToken:
                return NormalBinaryOperator.NullishCoalescing;
            case ts.SyntaxKind.AsteriskAsteriskToken:
                return NormalBinaryOperator.Exponentiation;
            case ts.SyntaxKind.SlashToken:
                return NormalBinaryOperator.Division;
            case ts.SyntaxKind.PlusToken:
                return NormalBinaryOperator.Addition;
            case ts.SyntaxKind.MinusToken:
                return NormalBinaryOperator.Subtraction;
            case ts.SyntaxKind.AsteriskToken:
                return NormalBinaryOperator.Multiplication;
            case ts.SyntaxKind.PercentToken:
                return NormalBinaryOperator.Remainder;
            case ts.SyntaxKind.LessThanLessThanToken:
                return NormalBinaryOperator.LeftShift;
            case ts.SyntaxKind.GreaterThanGreaterThanToken:
                return NormalBinaryOperator.RightShift;
            case ts.SyntaxKind.GreaterThanGreaterThanGreaterThanToken:
                return NormalBinaryOperator.UnsignedRightShift;
            case ts.SyntaxKind.AmpersandToken:
                return NormalBinaryOperator.BitwiseAnd;
            case ts.SyntaxKind.BarToken:
                return NormalBinaryOperator.BitwiseOr;
            case ts.SyntaxKind.CaretToken:
                return NormalBinaryOperator.BitwiseXor;
            case ts.SyntaxKind.AmpersandAmpersandToken:
                return NormalBinaryOperator.LogicalAnd;
            case ts.SyntaxKind.BarBarToken:
                return NormalBinaryOperator.LogicalOr;
            case ts.SyntaxKind.LessThanToken:
                return RelationalBinaryOperator.LessThan;
            case ts.SyntaxKind.LessThanEqualsToken:
                return RelationalBinaryOperator.LessThanOrEqual;
            case ts.SyntaxKind.GreaterThanToken:
                return RelationalBinaryOperator.GreaterThan;
            case ts.SyntaxKind.GreaterThanEqualsToken:
                return RelationalBinaryOperator.GreaterThanOrEqual;
            case ts.SyntaxKind.EqualsEqualsToken:
                return RelationalBinaryOperator.Equality;
            case ts.SyntaxKind.ExclamationEqualsToken:
                return RelationalBinaryOperator.InEquality;
            case ts.SyntaxKind.EqualsEqualsEqualsToken:
                return RelationalBinaryOperator.StrictEquality;
            case ts.SyntaxKind.ExclamationEqualsEqualsToken:
                return RelationalBinaryOperator.StrictInequality;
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

    /**
     * Appends the temp-variable assignment (when one is needed) directly into `stmts` and
     * returns the temp local with its position, skipping the ValueAndStmts wrapper and its
     * single-element stmts array that generateAssignStmtForValue allocates per call.
     */
    public generateAssignStmtForValueInto(value: Value, valueOriginalPositions: FullPosition[], stmts: Stmt[]): ValueInfo<Local> {
        const leftOp = this.arkValueTransformer.generateTempLocal(value.getTypeID());
        if (valueOriginalPositions.length === 0) {
            return { value: leftOp, positions: [] };
        }
        const leftOpPosition = valueOriginalPositions[0];
        const assignStmt = new ArkAssignStmt(leftOp, value, this.getCurrentBlock());
        const operandPositions: FullPosition[] = new Array<FullPosition>(1 + valueOriginalPositions.length);
        operandPositions[0] = leftOpPosition;
        for (let i = 0; i < valueOriginalPositions.length; i++) {
            operandPositions[i + 1] = valueOriginalPositions[i];
        }
        assignStmt.setOperandOriginalPositions(operandPositions);
        stmts.push(assignStmt);
        return { value: leftOp, positions: [leftOpPosition] };
    }

    public generateIfStmtForValues(
        leftValue: Value,
        leftOpOriginalPositions: FullPosition[],
        rightValue: Value,
        rightOpOriginalPositions: FullPosition[]
    ): Stmt[] {
        const stmts: Stmt[] = [];
        if (IRUtils.moreThanOneAddress(leftValue)) {
            const { value: tempLeftValue, positions: tempLeftPositions } = this.generateAssignStmtForValueInto(
                leftValue,
                leftOpOriginalPositions,
                stmts
            );
            leftValue = tempLeftValue;
            leftOpOriginalPositions = tempLeftPositions;
        }
        if (IRUtils.moreThanOneAddress(rightValue)) {
            const { value: tempRightValue, positions: tempRightPositions } = this.generateAssignStmtForValueInto(
                rightValue,
                rightOpOriginalPositions,
                stmts
            );
            rightValue = tempRightValue;
            rightOpOriginalPositions = tempRightPositions;
        }

        const conditionExpr = new ArkConditionExpr(leftValue, rightValue, RelationalBinaryOperator.Equality);
        const conditionPositions = [...leftOpOriginalPositions, ...rightOpOriginalPositions];
        const ifStmt = new ArkIfStmt(conditionExpr, this.getCurrentBlock());
        ifStmt.setOperandOriginalPositions([...conditionPositions]);
        const originPos = rightOpOriginalPositions.find(p => p !== FullPosition.DEFAULT) ?? leftOpOriginalPositions.find(p => p !== FullPosition.DEFAULT);
        if (originPos) {
            ifStmt.setOriginFullPosition(originPos);
        }
        stmts.push(ifStmt);
        return stmts;
    }

    public setBuilderMethodContextFlag(builderMethodContextFlag: boolean): void {
        this.builderMethodContextFlag = builderMethodContextFlag;
    }
}
