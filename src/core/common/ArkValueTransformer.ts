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

import * as ts from 'ohos-typescript';
import { SdkUtils } from './SdkUtils';
import { CompactMap } from '../../utils/HighPerfUtils/CompactMap';
import { Local } from '../base/Local';
import { FullPosition } from '../base/Position';
import { ArkAliasTypeDefineStmt, ArkAssignStmt, ArkIfStmt, ArkInvokeStmt, Stmt } from '../base/Stmt';
import type { BasicBlock } from '../graph/BasicBlock';
import {
    AbstractBinopExpr,
    AbstractInvokeExpr,
    ArkAwaitExpr,
    ArkCastExpr,
    ArkConditionExpr,
    ArkDeleteExpr,
    ArkInstanceInvokeExpr,
    ArkInstanceOfExpr,
    ArkNewArrayExpr,
    ArkNewExpr,
    ArkNormalBinopExpr,
    ArkPtrInvokeExpr,
    ArkStaticInvokeExpr,
    ArkTypeOfExpr,
    ArkUnopExpr,
    ArkYieldExpr,
    BinaryOperator,
    NormalBinaryOperator,
    RelationalBinaryOperator,
} from '../base/Expr';
import { ArkClass } from '../model/ArkClass';
import { ArkField } from '../model/ArkField';
import { SignatureCanonicalizerRegistry } from './SignatureCanonicalizerRegistry';
import { buildNormalArkClassFromArkFile, buildNormalArkClassFromArkNamespace } from '../model/builder/ArkClassBuilder';
import { ensureDefaultConstructor } from '../model/builder/ArkMethodBuilder';
import {
    AliasType,
    AnyType,
    ArrayType,
    BigIntType,
    BooleanType,
    ClassType,
    FunctionType,
    IntersectionType,
    LiteralType,
    NeverType,
    NullType,
    NumberType,
    StringType,
    TupleType,
    Type,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    VoidType,
    internChild,
    resolveChild,
} from '../base/Type';
import { ArkSignatureBuilder } from '../model/builder/ArkSignatureBuilder';
import { unifyDeclaredTypeWithInitializer } from '../model/builder/builderUtils';
import { cloneText } from './StringUtils';
import { CONSTRUCTOR_NAME, SUPER_NAME, THIS_NAME, UNDEFINED_KEYWORD } from './TSConst';
import { AliasClassSignature, ClassSignature, FieldSignature, internAliasMethodSignature, MethodSignature } from '../model/ArkSignature';
import { EMPTY_VALUES, Value } from '../base/Value';
import {
    COMMON_METHOD,
    COMPONENT_BRANCH_FUNCTION,
    COMPONENT_CREATE_FUNCTION,
    COMPONENT_CUSTOMVIEW,
    COMPONENT_FOR_EACH,
    COMPONENT_IF,
    COMPONENT_LAZY_FOR_EACH,
    COMPONENT_POP_FUNCTION,
    isEtsSystemComponent,
} from './EtsConst';
import { ValueUtil } from './ValueUtil';
import { IRUtils } from './IRUtils';
import { AbstractFieldRef, ArkArrayRef, ArkInstanceFieldRef, ArkStaticFieldRef, GlobalRef } from '../base/Ref';
import { ModelUtils } from './ModelUtils';
import { ArkMethod } from '../model/ArkMethod';
import { buildArkMethodFromArkClass } from '../model/builder/ArkMethodBuilder';
import { Builtin } from './Builtin';
import { Constant } from '../base/Constant';
import { TEMP_LOCAL_PREFIX } from './Const';
import { ArkIRTransformer, DummyStmt, ValueAndStmts, ValueInfo } from './ArkIRTransformer';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';
import { TypeInference } from './TypeInference';
import { KeyofTypeExpr, TypeQueryExpr } from '../base/TypeExpr';
import { ArkNamespace } from '../model/ArkNamespace';
import { ArkFile } from '../model/ArkFile';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ArkValueTransformer');

type ArgType = {
    realGenericTypeIDs: number[] | undefined;
    argValues: Value[];
    argPositions: FullPosition[];
    spreadFlags?: boolean[];
};

export class ArkValueTransformer {
    public conditionalOperatorNo: number = 0;
    protected tempLocalNo: number = 0;
    protected sourceFile: ts.SourceFile;
    protected locals: Map<string, Local> = new Map();
    protected globals?: CompactMap<string, GlobalRef>;
    protected thisLocal: Local;
    protected declaringMethod: ArkMethod;
    protected declaringClass: ArkClass;
    protected declaringNamespace?: ArkNamespace;
    protected declaringFile: ArkFile;
    protected arkIRTransformer: ArkIRTransformer;
    protected aliasTypeMap: Map<string, [AliasType, ArkAliasTypeDefineStmt]> = new Map();
    protected builderMethodContextFlag = false;

    constructor(arkIRTransformer: ArkIRTransformer, sourceFile: ts.SourceFile, declaringMethod: ArkMethod) {
        this.arkIRTransformer = arkIRTransformer;
        this.sourceFile = sourceFile;
        this.thisLocal = new Local(THIS_NAME, declaringMethod.getDeclaringArkClass().getSignature().getClassTypeID());
        this.locals.set(this.thisLocal.getName(), this.thisLocal);
        this.declaringMethod = declaringMethod;
        this.declaringClass = arkIRTransformer.declaringClass;
        this.declaringNamespace = arkIRTransformer.declaringNamespace;
        this.declaringFile = arkIRTransformer.declaringFile;
    }

    protected getCurrentBlock(): BasicBlock {
        return this.arkIRTransformer.getCurrentBlock();
    }

    public getLocals(): Set<Local> {
        return new Set<Local>(this.locals.values());
    }

    public getThisLocal(): Local {
        return this.thisLocal;
    }

    public getAliasTypeMap(): Map<string, [AliasType, ArkAliasTypeDefineStmt]> {
        return this.aliasTypeMap;
    }

    public addNewLocal(localName: string, localTypeID: number = UnknownType.getInstanceID()): Local {
        let local = new Local(localName, localTypeID);
        this.locals.set(localName, local);
        return local;
    }

    public getGlobals(): CompactMap<string, GlobalRef> | null {
        return this.globals ?? null;
    }

    protected addNewGlobal(name: string, ref?: Value): GlobalRef {
        let globalRef = new GlobalRef(name, ref);
        this.globals = this.globals ?? new CompactMap<string, GlobalRef>();
        this.globals.set(name, globalRef);
        return globalRef;
    }

    public tsNodeToValueAndStmts(node: ts.Node): ValueAndStmts {
        const stmts: Stmt[] = [];
        const result = this.tsNodeToValueAndStmtsInto(node, stmts);
        return {
            value: result.value,
            valueOriginalPositions: result.positions,
            stmts,
        };
    }

    public tsNodeToValueAndStmtsInto(node: ts.Node, out: Stmt[]): ValueInfo {
        if (ts.isBinaryExpression(node)) {
            return this.drainStmts(this.binaryExpressionToValueAndStmts(node), out);
        } else if (ts.isCallExpression(node)) {
            return this.callExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isVariableDeclarationList(node)) {
            return this.drainStmts(this.variableDeclarationListToValueAndStmts(node), out);
        } else if (ts.isIdentifier(node)) {
            return this.identifierToValueAndStmtsInto(node, out);
        } else if (ts.isPropertyAccessExpression(node)) {
            return this.propertyAccessExpressionToValueInto(node, out);
        } else if (ts.isPrefixUnaryExpression(node)) {
            return this.prefixUnaryExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isPostfixUnaryExpression(node)) {
            return this.postfixUnaryExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isTemplateExpression(node)) {
            return this.drainStmts(this.templateExpressionToValueAndStmts(node), out);
        } else if (ts.isTaggedTemplateExpression(node)) {
            return this.drainStmts(this.taggedTemplateExpressionToValueAndStmts(node), out);
        } else if (ts.isAwaitExpression(node)) {
            return this.awaitExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isYieldExpression(node)) {
            return this.yieldExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isDeleteExpression(node)) {
            return this.deleteExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isVoidExpression(node)) {
            return this.voidExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isElementAccessExpression(node)) {
            return this.elementAccessExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isNewExpression(node)) {
            return this.newExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isParenthesizedExpression(node)) {
            return this.tsNodeToValueAndStmtsInto(node.expression, out);
        } else if (ts.isAsExpression(node)) {
            return this.asExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isNonNullExpression(node)) {
            return this.tsNodeToValueAndStmtsInto(node.expression, out);
        } else if (ts.isTypeAssertionExpression(node)) {
            return this.typeAssertionToValueAndStmtsInto(node, out);
        } else if (ts.isTypeOfExpression(node)) {
            return this.typeOfExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isArrayLiteralExpression(node)) {
            return this.arrayLiteralExpressionToValueAndStmtsInto(node, out);
        } else if (this.isLiteralNode(node)) {
            return this.literalNodeToValueAndStmtsInto(node, out)!;
        } else if (ts.isArrowFunction(node) || ts.isFunctionExpression(node)) {
            return this.callableNodeToValueAndStmtsInto(node, out);
        } else if (ts.isClassExpression(node)) {
            return this.classExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isEtsComponentExpression(node)) {
            return this.etsComponentExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isObjectLiteralExpression(node)) {
            return this.objectLiteralExpresionToValueAndStmtsInto(node, out);
        } else if (node.kind === ts.SyntaxKind.ThisKeyword) {
            return this.thisExpressionToValueAndStmtsInto(node as ts.ThisExpression, out);
        } else if (node.kind === ts.SyntaxKind.SuperKeyword) {
            return this.superExpressionToValueAndStmtsInto(node as ts.SuperExpression, out);
        } else if (ts.isConditionalExpression(node)) {
            return this.conditionalExpressionToValueAndStmtsInto(node, out);
        } else if (ts.isSpreadElement(node)) {
            return this.tsNodeToValueAndStmtsInto(node.expression, out);
        }

        return {
            value: new Local(cloneText(node.getText(this.sourceFile))),
            positions: [FullPosition.buildFromNode(node, this.sourceFile)],
        };
    }

    private drainStmts(result: ValueAndStmts, out: Stmt[]): ValueInfo {
        for (const stmt of result.stmts) {
            out.push(stmt);
        }
        return {
            value: result.value,
            positions: result.valueOriginalPositions,
        };
    }

    private tsNodeToSingleAddressValueAndStmts(node: ts.Node): ValueAndStmts {
        const stmts: Stmt[] = [];
        const result = this.tsNodeToSingleAddressValueAndStmtsInto(node, stmts);
        return {
            value: result.value,
            valueOriginalPositions: result.positions,
            stmts,
        };
    }

    private tsNodeToSingleAddressValueAndStmtsInto(node: ts.Node, out: Stmt[]): ValueInfo {
        const result = this.tsNodeToValueAndStmtsInto(node, out);
        return this.arkIRTransformer.handleExpressionValueWithTempVarIfNeeded(result.value, result.positions, out);
    }

    private thisExpressionToValueAndStmtsInto(thisExpression: ts.ThisExpression, out: Stmt[]): ValueInfo {
        return {
            value: this.getThisLocal(),
            positions: [FullPosition.buildFromNode(thisExpression, this.sourceFile)],
        };
    }

    private superExpressionToValueAndStmtsInto(superExpression: ts.SuperExpression, out: Stmt[]): ValueInfo {
        return {
            value: this.getOrCreateLocal(SUPER_NAME),
            positions: [FullPosition.buildFromNode(superExpression, this.sourceFile)],
        };
    }

    private conditionalExpressionToValueAndStmtsInto(conditionalExpression: ts.ConditionalExpression, out: Stmt[]): ValueInfo {
        if (ModelUtils.isArkUIBuilderMethod(this.declaringMethod)) {
            return this.builderConditionalExpressionToValueAndStmtsInto(conditionalExpression, out);
        }

        const currConditionalOperatorIndex = this.conditionalOperatorNo++;
        const { value: conditionValue, positions: conditionPositions } = this.conditionToValueAndStmtsInto(conditionalExpression.condition, out);
        const ifStmt = new ArkIfStmt(conditionValue as ArkConditionExpr, this.getCurrentBlock());
        ifStmt.setOperandOriginalPositions(conditionPositions);
        out.push(ifStmt);

        out.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));
        const { value: whenTrueValue, positions: whenTruePositions } = this.tsNodeToValueAndStmtsInto(conditionalExpression.whenTrue, out);
        const resultLocal = this.generateTempLocal();
        const assignStmtWhenTrue = new ArkAssignStmt(resultLocal, whenTrueValue, this.getCurrentBlock());
        const resultLocalPosition: FullPosition[] = [whenTruePositions[0]];
        assignStmtWhenTrue.setOperandOriginalPositions([...resultLocalPosition, ...whenTruePositions]);
        out.push(assignStmtWhenTrue);

        out.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));
        const { value: whenFalseValue, positions: whenFalsePositions } = this.tsNodeToValueAndStmtsInto(conditionalExpression.whenFalse, out);
        const assignStmt = new ArkAssignStmt(resultLocal, whenFalseValue, this.getCurrentBlock());
        assignStmt.setOperandOriginalPositions([...resultLocalPosition, ...whenFalsePositions]);
        out.push(assignStmt);
        out.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_END_STMT + currConditionalOperatorIndex, this.getCurrentBlock()));
        return {
            value: resultLocal,
            positions: resultLocalPosition,
        };
    }

    /**
     * In ArkUI builder methods, lower `a ? b : c` like statement if:
     * If.create / If.branch(0) / true / If.branch(1) / false / If.pop, still yielding a result local.
     * Stays linear (no CFG diamond); ViewTree reads the If.create protocol.
     */
    private builderConditionalExpressionToValueAndStmtsInto(conditionalExpression: ts.ConditionalExpression, out: Stmt[]): ValueInfo {
        const { value: conditionExpr, positions: conditionExprPositions } = this.conditionToValueAndStmtsInto(conditionalExpression.condition, out);
        const { value: conditionLocal, positions: conditionLocalPositions } = this.arkIRTransformer.generateAssignStmtForValueInto(
            conditionExpr,
            conditionExprPositions,
            out
        );
        this.generateComponentCreationStmtsInto(COMPONENT_IF, [conditionLocal], conditionLocalPositions[0], conditionLocalPositions, out);
        out.push(this.generateBuilderIfBranch(0, conditionLocalPositions[0]));
        const { value: whenTrueValue, positions: whenTruePositions } = this.tsNodeToValueAndStmtsInto(conditionalExpression.whenTrue, out);
        const resultLocal = this.generateTempLocal();
        const resultLocalPosition: FullPosition[] = [whenTruePositions[0]];
        const assignStmtWhenTrue = new ArkAssignStmt(resultLocal, whenTrueValue, this.getCurrentBlock());
        assignStmtWhenTrue.setOperandOriginalPositions([...resultLocalPosition, ...whenTruePositions]);
        out.push(assignStmtWhenTrue);
        out.push(this.generateBuilderIfBranch(1, FullPosition.buildFromNode(conditionalExpression.whenFalse, this.sourceFile)));
        const { value: whenFalseValue, positions: whenFalsePositions } = this.tsNodeToValueAndStmtsInto(conditionalExpression.whenFalse, out);
        const assignStmtWhenFalse = new ArkAssignStmt(resultLocal, whenFalseValue, this.getCurrentBlock());
        assignStmtWhenFalse.setOperandOriginalPositions([...resultLocalPosition, ...whenFalsePositions]);
        out.push(assignStmtWhenFalse);
        out.push(this.generateComponentPopStmts(COMPONENT_IF));
        return {
            value: resultLocal,
            positions: resultLocalPosition,
        };
    }

    private objectLiteralExpresionToValueAndStmtsInto(objectLiteralExpression: ts.ObjectLiteralExpression, out: Stmt[]): ValueInfo {
        const declaringArkNamespace = this.declaringNamespace;
        const anonymousClass = new ArkClass(this.declaringFile.getFileSigID(), declaringArkNamespace?.getNamespaceSigID());
        if (declaringArkNamespace) {
            buildNormalArkClassFromArkNamespace(objectLiteralExpression, anonymousClass, this.sourceFile, this.declaringMethod);
            declaringArkNamespace.addArkClass(anonymousClass);
        } else {
            buildNormalArkClassFromArkFile(objectLiteralExpression, this.declaringFile, anonymousClass, this.sourceFile, this.declaringMethod);
        }
        // Build the default constructor at creation time so the constructor invoke expr
        // below probes the formal space with a real (value-equal) signature — a missing
        // probe falls into the temp defensive route with an error log. The on-demand
        // variant (isLibraryClass guard lifted) also covers SDK-file object literals:
        // the registration happens inside the host file's own build stage, so the SDK /
        // project ID-boundary invariant is preserved either way.
        ensureDefaultConstructor(anonymousClass);

        const objectLiteralExpressionPosition = FullPosition.buildFromNode(objectLiteralExpression, this.sourceFile);
        const anonymousClassSignature = anonymousClass.getSignature();
        const anonymousClassTypeID = ClassType.getOrCreate(anonymousClassSignature);
        const newExpr = new ArkNewExpr(anonymousClassTypeID);
        const { value: newExprLocal, positions: newExprLocalPositions } = this.arkIRTransformer.generateAssignStmtForValueInto(
            newExpr,
            [objectLiteralExpressionPosition],
            out
        );

        const constructorMethodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(CONSTRUCTOR_NAME);
        // Prefer the real (just-built) default constructor signature so the invoke expr's
        // route hits the formal space directly; the fallback is an unclear (%unk) stub —
        // never a clear unregistered shape (that would hit the clear+miss error route).
        const realConstructor = anonymousClass.getMethodWithName(CONSTRUCTOR_NAME);
        const constructorMethodSignature = realConstructor?.getSignature() ?? new MethodSignature(0, constructorMethodSubSignature);
        const constructorInvokeExpr = new ArkInstanceInvokeExpr(newExprLocal as Local, constructorMethodSignature, []);

        const assignStmt = new ArkAssignStmt(newExprLocal, constructorInvokeExpr, this.getCurrentBlock());
        const assignStmtPositions = [newExprLocalPositions[0], newExprLocalPositions[0], ...newExprLocalPositions];
        assignStmt.setOperandOriginalPositions(assignStmtPositions);
        out.push(assignStmt);

        this.appendObjectLiteralPropertyInitStmts(objectLiteralExpression, anonymousClass, newExprLocal as Local, out);
        return { value: newExprLocal, positions: assignStmtPositions };
    }

    private appendObjectLiteralPropertyInitStmts(
        objectLiteralExpression: ts.ObjectLiteralExpression,
        anonymousClass: ArkClass,
        objectLocal: Local,
        stmts: Stmt[]
    ): void {
        for (const property of objectLiteralExpression.properties) {
            this.processObjectLiteralPropertyInitStmts(property, anonymousClass, objectLocal, stmts);
        }
    }

    private processObjectLiteralPropertyInitStmts(
        property: ts.ObjectLiteralElementLike,
        anonymousClass: ArkClass,
        objectLocal: Local,
        stmts: Stmt[]
    ): void {
        const { fieldName, valueNode, propertyPosition } = this.getObjectLiteralFieldInitInfo(property);
        if (fieldName === null || valueNode === null || propertyPosition === null) {
            return;
        }

        const field = anonymousClass.getFieldWithName(fieldName);
        const fieldSignature = field?.getSignature();
        if (!field || !fieldSignature) {
            return;
        }

        const fieldInitStmts: Stmt[] = [];
        let { value: initValue, valueOriginalPositions: initPositions, stmts: initStmts } = this.tsNodeToValueAndStmts(valueNode);
        this.appendInitStmts(stmts, fieldInitStmts, initStmts);

        if (IRUtils.moreThanOneAddress(initValue)) {
            ({
                value: initValue,
                valueOriginalPositions: initPositions,
                stmts: initStmts,
            } = this.arkIRTransformer.generateAssignStmtForValue(initValue, initPositions));
            this.appendInitStmts(stmts, fieldInitStmts, initStmts);
        }

        const fieldRef = new ArkInstanceFieldRef(objectLocal, fieldSignature);
        const fieldAssignStmt = new ArkAssignStmt(fieldRef, initValue, this.getCurrentBlock());
        fieldAssignStmt.setOperandOriginalPositions([propertyPosition, propertyPosition, ...initPositions]);
        stmts.push(fieldAssignStmt);
        fieldInitStmts.push(fieldAssignStmt);

        this.setFieldInitializerWithPosition(field, fieldInitStmts, initValue);
    }

    private appendInitStmts(stmts: Stmt[], fieldInitStmts: Stmt[], initStmts: Stmt[]): void {
        initStmts.forEach(stmt => {
            stmts.push(stmt);
            if (!(stmt instanceof DummyStmt)) {
                fieldInitStmts.push(stmt);
            }
        });
    }

    private setFieldInitializerWithPosition(field: ArkField, fieldInitStmts: Stmt[], initValue: Value): void {
        const originFirst = field.getStartPositionPacked() ?? FullPosition.DEFAULT.getFirstPacked();
        const originLast = field.getEndPositionPacked() ?? FullPosition.DEFAULT.getLastPacked();
        for (const initStmt of fieldInitStmts) {
            if (initStmt.getStartPositionPacked() === undefined) {
                initStmt.setOriginFullPositionPacked(originFirst, originLast);
            }
        }
        field.setInitializer(fieldInitStmts);
        if (field.getTypeID() === UnknownType.getInstanceID()) {
            field.getSignature().setTypeID(initValue.getTypeID());
        }
    }

    private getObjectLiteralFieldInitInfo(property: ts.ObjectLiteralElementLike): {
        fieldName: string | null;
        valueNode: ts.Expression | null;
        propertyPosition: FullPosition | null;
    } {
        if (ts.isPropertyAssignment(property)) {
            const nameNode = property.name;
            if (ts.isIdentifier(nameNode) || ts.isStringLiteral(nameNode) || ts.isNumericLiteral(nameNode)) {
                return {
                    fieldName: nameNode.text,
                    valueNode: property.initializer,
                    propertyPosition: FullPosition.buildFromNode(property, this.sourceFile),
                };
            }
            return { fieldName: null, valueNode: null, propertyPosition: null };
        }

        if (ts.isShorthandPropertyAssignment(property)) {
            return {
                fieldName: property.name.text,
                valueNode: property.name,
                propertyPosition: FullPosition.buildFromNode(property, this.sourceFile),
            };
        }

        return { fieldName: null, valueNode: null, propertyPosition: null };
    }

    private generateSystemComponentStmt(componentName: string, args: Value[], argPositionsAllFlat: FullPosition[],
        componentExpression: ts.EtsComponentExpression | ts.CallExpression, currStmts: Stmt[]): ValueAndStmts {
        const stmts = currStmts;
        const componentExpressionPosition = FullPosition.buildFromNode(componentExpression, this.sourceFile);
        const { value: componentValue, positions: componentPositions } = this.generateComponentCreationStmtsInto(
            componentName,
            args,
            componentExpressionPosition,
            argPositionsAllFlat,
            stmts
        );

        if (ts.isEtsComponentExpression(componentExpression) && componentExpression.body) {
            for (const statement of componentExpression.body.statements) {
                this.arkIRTransformer.tsNodeToStmts(statement).forEach(stmt => stmts.push(stmt));
            }
        }
        stmts.push(this.generateComponentPopStmts(componentName, componentExpressionPosition));
        return {
            value: componentValue,
            valueOriginalPositions: componentPositions,
            stmts: stmts,
        };
    }

    private generateCustomViewStmt(componentName: string, args: Value[], argPositionsAllFlat: FullPosition[],
        componentExpression: ts.EtsComponentExpression | ts.CallExpression, currStmts: Stmt[]): ValueAndStmts {
        const stmts = currStmts;
        const componentExpressionPosition = FullPosition.buildFromNode(componentExpression, this.sourceFile);
        const classSignature = ArkSignatureBuilder.buildClassSignatureFromClassName(componentName);
        const classTypeID = ClassType.getOrCreate(classSignature);
        const newExpr = new ArkNewExpr(classTypeID);
        const { value: newExprLocal, positions: newExprPositions } = this.arkIRTransformer.generateAssignStmtForValueInto(
            newExpr,
            [componentExpressionPosition],
            stmts
        );
        const constructorMethodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(CONSTRUCTOR_NAME);
        // Object path: a stub class signature (unclear) is routed to the temp canonicalizer
        // inside the constructor — no formal interning without a model.
        const constructorMethodSignature = new MethodSignature(classSignature, constructorMethodSubSignature);
        const instanceInvokeExpr = new ArkInstanceInvokeExpr(newExprLocal as Local, constructorMethodSignature, args);
        const assignStmt = new ArkAssignStmt(newExprLocal, instanceInvokeExpr, this.getCurrentBlock());
        const assignStmtPositions = [componentExpressionPosition, componentExpressionPosition, ...newExprPositions, ...argPositionsAllFlat];
        assignStmt.setOperandOriginalPositions(assignStmtPositions);
        stmts.push(assignStmt);
        const createViewArgs: Value[] = [newExprLocal];
        const createViewArgPositionsAll = [newExprPositions];
        if (ts.isEtsComponentExpression(componentExpression) && componentExpression.body) {
            const anonymous = ts.factory.createArrowFunction([], [], [], undefined, undefined, componentExpression.body);
            // @ts-expect-error: add pos info for the created ArrowFunction
            anonymous.pos = componentExpression.body.pos;
            // @ts-expect-error: add end info for the created ArrowFunction
            anonymous.end = componentExpression.body.end;
            const { value: builderMethod, valueOriginalPositions: builderMethodPositions } = this.callableNodeToValueAndStmts(anonymous);
            createViewArgs.push(builderMethod);
            createViewArgPositionsAll.push(builderMethodPositions);
        }
        const { value: componentValue, positions: componentPositions } = this.generateComponentCreationStmtsInto(
            COMPONENT_CUSTOMVIEW,
            createViewArgs,
            componentExpressionPosition,
            createViewArgPositionsAll.flat(),
            stmts
        );
        stmts.push(this.generateComponentPopStmts(COMPONENT_CUSTOMVIEW, componentExpressionPosition));
        return {
            value: componentValue,
            valueOriginalPositions: componentPositions,
            stmts: stmts,
        };
    }

    /** @internal Emit a component create invocation assigned to a temporary local. */
    public generateComponentCreationStmts(
        componentName: string,
        createArgs: Value[],
        componentExpressionPosition: FullPosition,
        createArgsPositionsAllFlat: FullPosition[]
    ): ValueAndStmts {
        const stmts: Stmt[] = [];
        const result = this.generateComponentCreationStmtsInto(componentName, createArgs, componentExpressionPosition, createArgsPositionsAllFlat, stmts);
        return {
            value: result.value,
            valueOriginalPositions: result.positions,
            stmts,
        };
    }

    public generateComponentCreationStmtsInto(
        componentName: string,
        createArgs: Value[],
        componentExpressionPosition: FullPosition,
        createArgsPositionsAllFlat: FullPosition[],
        out: Stmt[]
    ): ValueInfo {
        // 组件 create stub 签名 per-(name, method) 缓存。
        const createMethodSignature = ModelUtils.getOrCreateComponentMethodSig(componentName, COMPONENT_CREATE_FUNCTION);
        const createInvokeExpr = new ArkStaticInvokeExpr(createMethodSignature, createArgs);
        const createInvokeExprPositions = [componentExpressionPosition, ...createArgsPositionsAllFlat];
        return this.arkIRTransformer.generateAssignStmtForValueInto(createInvokeExpr, createInvokeExprPositions, out);
    }

    /** @internal Emit an If.branch invocation for the given branch index. */
    public generateBuilderIfBranch(index: number, position: FullPosition = FullPosition.DEFAULT): Stmt {
        // If.branch stub per-key 缓存
        const branchMethodSignature = ModelUtils.getOrCreateComponentMethodSig(COMPONENT_IF, COMPONENT_BRANCH_FUNCTION);
        const branchInvokeExpr = new ArkStaticInvokeExpr(branchMethodSignature, [ValueUtil.getOrCreateNumberConst(index)]);
        const branchInvokeStmt = new ArkInvokeStmt(branchInvokeExpr, this.getCurrentBlock());
        branchInvokeStmt.setOperandOriginalPositions([position, FullPosition.DEFAULT]);
        return branchInvokeStmt;
    }

    /** @internal Emit a component pop invocation that closes the matching create. */
    public generateComponentPopStmts(componentName: string, componentExpressionPosition?: FullPosition): Stmt {
        let popMethodSignature = ModelUtils.popMethodSignatureCache.get(componentName);
        if (!popMethodSignature) {
            const cls = SdkUtils.getSdkGlobal(COMMON_METHOD);
            if (cls instanceof ArkClass) {
                const commonSignature = cls.getMethodWithName(COMPONENT_POP_FUNCTION)?.getSignature();
                if (commonSignature) {
                    // display 归一化：AliasClassSignature 构造即 intern formal + 双注册 origin ArkClass model（display 由 formal canonical 自持）。
                    const classSignature = new AliasClassSignature(componentName, commonSignature.getDeclaringClassSignature());
                    popMethodSignature = new MethodSignature(classSignature, commonSignature.getMethodSubSignature());
                    // methodSig 侧同款 intern + 双注册——expr 的 route() formal 命中持
                    // SigID，scene.getMethod 经 getModel 直命中 CommonMethod.pop。
                    internAliasMethodSignature(popMethodSignature, commonSignature);
                }
            }
            popMethodSignature = popMethodSignature ??
                ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(componentName, COMPONENT_POP_FUNCTION);
            ModelUtils.popMethodSignatureCache.set(componentName, popMethodSignature);
        }
        const popInvokeExpr = new ArkStaticInvokeExpr(popMethodSignature, []);
        const popInvokeStmt = new ArkInvokeStmt(popInvokeExpr, this.getCurrentBlock());
        if (componentExpressionPosition) {
            popInvokeStmt.setOperandOriginalPositions([componentExpressionPosition]);
        }
        return popInvokeStmt;
    }

    private etsComponentExpressionToValueAndStmtsInto(etsComponentExpression: ts.EtsComponentExpression, out: Stmt[]): ValueInfo {
        const componentName = cloneText((etsComponentExpression.expression as ts.Identifier).text);
        const { argValues: argValues, argPositions: argPositions } = this.parseArguments(out, etsComponentExpression.arguments);
        const result = isEtsSystemComponent(componentName)
            ? this.generateSystemComponentStmt(componentName, argValues, argPositions, etsComponentExpression, out)
            : this.generateCustomViewStmt(componentName, argValues, argPositions, etsComponentExpression, out);
        return { value: result.value, positions: result.valueOriginalPositions };
    }

    private classExpressionToValueAndStmtsInto(classExpression: ts.ClassExpression, out: Stmt[]): ValueInfo {
        const declaringArkNamespace = this.declaringNamespace;
        const newClass = new ArkClass(this.declaringFile.getFileSigID(), declaringArkNamespace?.getNamespaceSigID());
        if (declaringArkNamespace) {
            buildNormalArkClassFromArkNamespace(classExpression, newClass, this.sourceFile, this.declaringMethod);
            declaringArkNamespace.addArkClass(newClass);
        } else {
            buildNormalArkClassFromArkFile(classExpression, this.declaringFile, newClass, this.sourceFile, this.declaringMethod);
        }
        const classValue = this.addNewLocal(newClass.getName(), newClass.getSignature().getClassTypeID());
        return {
            value: classValue,
            positions: [FullPosition.buildFromNode(classExpression, this.sourceFile)],
        };
    }

    private templateExpressionToValueAndStmts(templateExpression: ts.TemplateExpression): ValueAndStmts {
        const { stmts, stringTextValues, placeholderValues, stringTextPositions, placeholderPositions } = this.collectTemplateValues(templateExpression);

        const { placeholderStringLocals, placeholderStringLocalPositions, newStmts } = this.processTemplatePlaceholders(
            placeholderValues,
            placeholderPositions,
            stmts
        );

        return this.combineTemplateParts(stringTextValues, stringTextPositions, placeholderStringLocals, placeholderStringLocalPositions, newStmts);
    }

    private processTemplatePlaceholders(
        placeholderValues: Value[],
        placeholderPositions: FullPosition[],
        currStmts: Stmt[]
    ): {
        placeholderStringLocals: Local[];
        placeholderStringLocalPositions: FullPosition[];
        newStmts: Stmt[];
    } {
        const placeholderStringLocals: Local[] = [];
        const placeholderStringLocalPositions: FullPosition[] = [];
        const newStmts: Stmt[] = [...currStmts];

        for (let i = 0; i < placeholderValues.length; i++) {
            let placeholderValue = placeholderValues[i];
            let placeholderPosition: FullPosition[] = [placeholderPositions[i]];

            if (!(placeholderValue instanceof Local)) {
                ({ value: placeholderValue, positions: placeholderPosition } =
                    this.arkIRTransformer.generateAssignStmtForValueInto(placeholderValue, placeholderPosition, newStmts));
            }

            const toStringExpr = new ArkInstanceInvokeExpr(placeholderValue as Local, Builtin.TO_STRING_METHOD_SIGNATURE, []);
            const toStringExprPosition: FullPosition[] = [placeholderPosition[0], placeholderPosition[0]];
            const { value: placeholderStringLocal, positions: placeholderStringPositions } =
                this.arkIRTransformer.generateAssignStmtForValueInto(toStringExpr, toStringExprPosition, newStmts);
            placeholderStringLocals.push(placeholderStringLocal as Local);
            placeholderStringLocalPositions.push(placeholderStringPositions[0]);
        }

        return {
            placeholderStringLocals,
            placeholderStringLocalPositions,
            newStmts,
        };
    }

    private combineTemplateParts(
        stringTextValues: Value[],
        stringTextPositions: FullPosition[],
        placeholderStringLocals: Local[],
        placeholderStringLocalPositions: FullPosition[],
        currStmts: Stmt[]
    ): ValueAndStmts {
        const templateParts: Value[] = [];
        const templatePartPositions: FullPosition[] = [];

        for (let i = 0; i < placeholderStringLocals.length; i++) {
            if (stringTextValues[i] !== ValueUtil.EMPTY_STRING_CONSTANT) {
                templateParts.push(stringTextValues[i]);
                templatePartPositions.push(stringTextPositions[i]);
            }
            templateParts.push(placeholderStringLocals[i]);
            templatePartPositions.push(placeholderStringLocalPositions[i]);
        }

        if (stringTextValues[stringTextValues.length - 1] !== ValueUtil.EMPTY_STRING_CONSTANT) {
            templateParts.push(stringTextValues[stringTextValues.length - 1]);
            templatePartPositions.push(stringTextPositions[stringTextPositions.length - 1]);
        }

        let currTemplateResult: Value = templateParts[0];
        let currTemplateResultPosition: FullPosition = templatePartPositions[0];
        const finalStmts: Stmt[] = [...currStmts];

        for (let i = 1; i < templateParts.length; i++) {
            const nextTemplatePartPosition = templatePartPositions[i];
            const normalBinopExpr = new ArkNormalBinopExpr(currTemplateResult, templateParts[i], NormalBinaryOperator.Addition);
            const normalBinopExprPositions = [
                FullPosition.merge(currTemplateResultPosition, nextTemplatePartPosition),
                currTemplateResultPosition,
                nextTemplatePartPosition,
            ];
            const { value: combinationValue, positions: combinationValuePositions } =
                this.arkIRTransformer.generateAssignStmtForValueInto(normalBinopExpr, normalBinopExprPositions, finalStmts);
            currTemplateResult = combinationValue;
            currTemplateResultPosition = combinationValuePositions[0];
        }

        return {
            value: currTemplateResult,
            valueOriginalPositions: [currTemplateResultPosition],
            stmts: finalStmts,
        };
    }

    private taggedTemplateExpressionToValueAndStmts(taggedTemplateExpression: ts.TaggedTemplateExpression): ValueAndStmts {
        const { stmts, stringTextValues, placeholderValues, stringTextPositions, placeholderPositions } = this.collectTemplateValues(
            taggedTemplateExpression.template
        );
        const stringTextBaseTypeID = StringType.getInstanceID();
        const stringTextArrayLen = stringTextValues.length;
        const stringTextArrayLenValue = ValueUtil.getOrCreateNumberConst(stringTextArrayLen);
        const stringTextArrayLenPosition = FullPosition.DEFAULT;
        const {
            value: templateObjectLocal,
            valueOriginalPositions: templateObjectLocalPositions,
            stmts: templateObjectStmts,
        } = this.generateArrayExprAndStmts(
            stringTextBaseTypeID,
            stringTextArrayLenValue,
            stringTextArrayLenPosition,
            stringTextArrayLen,
            stringTextValues,
            stringTextPositions,
            stmts,
            FullPosition.DEFAULT,
            true
        );

        const placeholderBaseTypeID = AnyType.getInstanceID();
        const placeholdersArrayLen = placeholderValues.length;
        const placeholdersArrayLenValue = ValueUtil.getOrCreateNumberConst(placeholdersArrayLen);
        const placeholdersArrayLenPosition = FullPosition.DEFAULT;
        const {
            value: placeholdersLocal,
            valueOriginalPositions: placeholdersLocalPositions,
            stmts: placeholdersStmts,
        } = this.generateArrayExprAndStmts(
            placeholderBaseTypeID,
            placeholdersArrayLenValue,
            placeholdersArrayLenPosition,
            placeholdersArrayLen,
            placeholderValues,
            placeholderPositions,
            templateObjectStmts,
            FullPosition.DEFAULT,
            true
        );

        const taggedFuncArgus = {
            realGenericTypeIDs: undefined,
            argValues: [templateObjectLocal, placeholdersLocal],
            argPositions: [templateObjectLocalPositions[0], placeholdersLocalPositions[0]],
        };
        return this.generateInvokeValueAndStmts(taggedTemplateExpression.tag, taggedFuncArgus, placeholdersStmts, taggedTemplateExpression);
    }

    private collectTemplateValues(templateLiteral: ts.TemplateLiteral): {
        stmts: Stmt[];
        stringTextValues: Value[];
        placeholderValues: Value[];
        stringTextPositions: FullPosition[];
        placeholderPositions: FullPosition[];
    } {
        const stmts: Stmt[] = [];
        if (ts.isNoSubstitutionTemplateLiteral(templateLiteral)) {
            const templateLiteralString = cloneText(templateLiteral.getText(this.sourceFile));
            return {
                stmts: [],
                stringTextValues: [ValueUtil.createStringConst(templateLiteralString)],
                placeholderValues: [],
                stringTextPositions: [FullPosition.buildFromNode(templateLiteral, this.sourceFile)],
                placeholderPositions: [],
            };
        }
        const head = templateLiteral.head;
        const stringTextValues: Value[] = [ValueUtil.createStringConst(cloneText(head.rawText || ''))];
        const placeholderValues: Value[] = [];
        const stringTextPositions: FullPosition[] = [FullPosition.buildFromNode(head, this.sourceFile)];
        const placeholderPositions: FullPosition[] = [];
        for (const templateSpan of templateLiteral.templateSpans) {
            let { value: exprValue, positions: exprPositions } = this.tsNodeToValueAndStmtsInto(templateSpan.expression, stmts);
            if (IRUtils.moreThanOneAddress(exprValue)) {
                ({ value: exprValue, positions: exprPositions } =
                    this.arkIRTransformer.generateAssignStmtForValueInto(exprValue, exprPositions, stmts));
            }
            placeholderValues.push(exprValue);
            placeholderPositions.push(exprPositions[0]);
            stringTextPositions.push(FullPosition.buildFromNode(templateSpan.literal, this.sourceFile));
            stringTextValues.push(ValueUtil.createStringConst(cloneText(templateSpan.literal.rawText || '')));
        }
        return {
            stmts,
            stringTextValues,
            placeholderValues,
            stringTextPositions,
            placeholderPositions,
        };
    }

    private identifierToValueAndStmts(identifier: ts.Identifier, variableDefFlag: boolean = false): ValueAndStmts {
        const stmts: Stmt[] = [];
        const result = this.identifierToValueAndStmtsInto(identifier, stmts, variableDefFlag);
        return {
            value: result.value,
            valueOriginalPositions: result.positions,
            stmts,
        };
    }

    private identifierToValueAndStmtsInto(identifier: ts.Identifier, out: Stmt[], variableDefFlag: boolean = false): ValueInfo {
        const identifierPositions = [FullPosition.buildFromNode(identifier, this.sourceFile)];
        let identifierValue: Value;
        if (identifier.text === UNDEFINED_KEYWORD) {
            identifierValue = ValueUtil.getUndefinedConst();
        } else if (variableDefFlag) {
            identifierValue = this.addNewLocal(cloneText(identifier.text));
        } else {
            identifierValue = this.getOrCreateLocal(cloneText(identifier.text));
        }
        return {
            value: identifierValue,
            positions: identifierPositions,
        };
    }

    private propertyAccessExpressionToValueInto(propertyAccessExpression: ts.PropertyAccessExpression, out: Stmt[]): ValueInfo {
        const inner = this.tsNodeToValueAndStmtsInto(propertyAccessExpression.expression, out);
        let value = inner.value;
        let positions = inner.positions;
        if (IRUtils.moreThanOneAddress(value)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(value, positions, out);
            value = temp.value;
            positions = temp.positions;
        }
        if (!(value instanceof Local)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(value, positions, out);
            value = temp.value;
            positions = temp.positions;
        }

        const fieldRefPositions: FullPosition[] = new Array<FullPosition>(1 + positions.length);
        fieldRefPositions[0] = FullPosition.buildFromNode(propertyAccessExpression, this.sourceFile);
        for (let i = 0; i < positions.length; i++) {
            fieldRefPositions[i + 1] = positions[i];
        }

        // this if for the case: const obj: Object = Object.create(Object.prototype);
        if (value instanceof Local && value.getName() === Builtin.OBJECT) {
            this.locals.delete(value.getName());
            // Object path: the Object stub is unclear and is routed to the temp
            // canonicalizer inside the constructor — no formal interning without a model.
            const fieldSignature = new FieldSignature(
                cloneText(propertyAccessExpression.name.getText(this.sourceFile)),
                Builtin.OBJECT_CLASS_SIGNATURE,
                UnknownType.getInstanceID(),
                true,
            );
            const fieldRef = new ArkStaticFieldRef(fieldSignature);
            return { value: fieldRef, positions: fieldRefPositions };
        }

        let fieldSignature: FieldSignature | null = null;
        if (value instanceof Local) {
            const baseType = value.getType();
            if (baseType instanceof ClassType) {
                const fieldName = cloneText(propertyAccessExpression.name.getText(this.sourceFile));
                // Model-level direct lookup: resolve the base type's class and probe its field
                // by name — a hit (the field really is declared on this class) reuses its formal
                // signature directly (route hits formal, zero probe). A miss (field on a base
                // class / static / actually a method / not yet registered due to build order —
                // buildArkClassMembers builds method bodies before fields) builds a %unk stub
                // (declaring 0, unclear semantics) routed to temp without the clear+miss error;
                // inference is base-driven and corrects it via updateFieldSignature (formal hit
                // retires the temp row) once the field is registered / resolved along the base
                // type + heritage chain.
                const baseClass = SignatureCanonicalizerRegistry.getInstance().getClassById(baseType.getClassSigID());
                const field = baseClass?.getFieldWithName(fieldName);
                fieldSignature = field?.getSignature() ?? new FieldSignature(fieldName, 0, UnknownType.getInstanceID());
            }
        }

        if (fieldSignature === null) {
            fieldSignature = ArkSignatureBuilder.buildFieldSignatureFromFieldName(cloneText(propertyAccessExpression.name.getText(this.sourceFile)));
        }
        const fieldRef = new ArkInstanceFieldRef(value as Local, fieldSignature);

        return { value: fieldRef, positions: fieldRefPositions };
    }

    private elementAccessExpressionToValueAndStmtsInto(elementAccessExpression: ts.ElementAccessExpression, out: Stmt[]): ValueInfo {
        const baseResult = this.tsNodeToValueAndStmtsInto(elementAccessExpression.expression, out);
        let baseValue = baseResult.value;
        let basePositions = baseResult.positions;
        if (!(baseValue instanceof Local)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(baseValue, basePositions, out);
            baseValue = temp.value;
            basePositions = temp.positions;
        }
        const argResult = this.tsNodeToValueAndStmtsInto(elementAccessExpression.argumentExpression, out);
        let argumentValue = argResult.value;
        let arguPositions = argResult.positions;
        if (IRUtils.moreThanOneAddress(argumentValue)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(argumentValue, arguPositions, out);
            argumentValue = temp.value;
            arguPositions = temp.positions;
        }

        let elementAccessExpr: Value;
        const baseType = baseValue.getType();
        if (baseType instanceof ArrayType || baseType instanceof StringType) {
            elementAccessExpr = new ArkArrayRef(baseValue as Local, argumentValue);
        } else {
            // TODO: deal with ArkStaticFieldRef
            const fieldSignature = ArkSignatureBuilder.buildFieldSignatureFromFieldName(argumentValue.toString());
            elementAccessExpr = new ArkInstanceFieldRef(baseValue as Local, fieldSignature, true);
        }
        // reserve positions for field name
        const exprPositions: FullPosition[] = new Array<FullPosition>(1 + basePositions.length + arguPositions.length);
        exprPositions[0] = FullPosition.buildFromNode(elementAccessExpression, this.sourceFile);
        let exprPosIdx = 1;
        for (let i = 0; i < basePositions.length; i++) {
            exprPositions[exprPosIdx++] = basePositions[i];
        }
        for (let i = 0; i < arguPositions.length; i++) {
            exprPositions[exprPosIdx++] = arguPositions[i];
        }
        return {
            value: elementAccessExpr,
            positions: exprPositions,
        };
    }

    private callExpressionToValueAndStmtsInto(callExpression: ts.CallExpression, out: Stmt[]): ValueInfo {
        const argus = this.parseArgumentsOfCallExpression(out, callExpression);
        const result = this.generateInvokeValueAndStmts(callExpression.expression, argus, out, callExpression);
        return {
            value: result.value,
            positions: result.valueOriginalPositions,
        };
    }

    private generateInvokeValueAndStmts(
        functionNameNode: ts.LeftHandSideExpression,
        args: ArgType,
        currStmts: Stmt[],
        callExpression: ts.CallExpression | ts.TaggedTemplateExpression
    ): ValueAndStmts {
        const stmts = currStmts;
        const invokeExprPosition = FullPosition.buildFromNode(callExpression, this.sourceFile);

        let result: ValueAndStmts;
        let calleeNode: ts.LeftHandSideExpression = functionNameNode;
        while (ts.isParenthesizedExpression(calleeNode)) {
            calleeNode = calleeNode.expression as ts.LeftHandSideExpression;
        }
        if (ts.isPropertyAccessExpression(calleeNode)) {
            result = this.propertyAccessCalleeToInvoke(calleeNode, args, invokeExprPosition, stmts);
        } else if (ts.isElementAccessExpression(calleeNode)) {
            result = this.elementAccessCalleeToInvoke(calleeNode, args, invokeExprPosition, stmts);
        } else {
            const { value: calleeValue, positions: calleePositions } = this.tsNodeToValueAndStmtsInto(functionNameNode, stmts);

            if (calleeValue instanceof Local) {
                result = this.handleLocalInvoke(calleeValue, callExpression, args, invokeExprPosition, calleePositions, stmts);
            } else {
                result = this.handleDefaultInvoke(calleeValue, args, invokeExprPosition, calleePositions, stmts);
            }
        }
        if (result.value instanceof AbstractInvokeExpr) {
            this.applyInvokePosition(result.value, functionNameNode, callExpression);
        }
        return result;
    }

    private applyInvokePosition(
        invoke: AbstractInvokeExpr,
        calleeNode: ts.LeftHandSideExpression,
        callExpression: ts.CallExpression | ts.TaggedTemplateExpression,
    ): void {
        const nameNode: ts.Node = this.getCallNameNode(calleeNode);
        invoke.setInvokePositionPacked(
            FullPosition.buildStartPackedFromNode(nameNode, this.sourceFile),
            FullPosition.buildEndPackedFromNode(callExpression, this.sourceFile)
        );
    }

    private getCallNameNode(callee: ts.Expression): ts.Node {
        let expr: ts.Expression = callee;
        while (true) {
            if (ts.isParenthesizedExpression(expr) || ts.isNonNullExpression(expr) ||
                ts.isAsExpression(expr) || ts.isTypeAssertionExpression(expr)) {
                expr = expr.expression;
                continue;
            }
            break;
        }
        if (ts.isPropertyAccessExpression(expr)) {
            return expr.name;
        }
        if (ts.isElementAccessExpression(expr)) {
            return expr.argumentExpression;
        }
        return expr;
    }

    private propertyAccessCalleeToInvoke(
        propertyAccessExpression: ts.PropertyAccessExpression,
        args: ArgType,
        invokeExprPosition: FullPosition,
        currStmts: Stmt[]
    ): ValueAndStmts {
        // base 转换 + 物化——照搬 propertyAccessExpressionToValue。物化后必为 temp Local，故两个物化条件可并。
        const stmts = currStmts;
        const baseInner = this.tsNodeToValueAndStmtsInto(propertyAccessExpression.expression, stmts);
        let baseLocal: Local;
        let basePositions = baseInner.positions;
        if (baseInner.value instanceof Local && !IRUtils.moreThanOneAddress(baseInner.value)) {
            baseLocal = baseInner.value;
        } else {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(baseInner.value, basePositions, stmts);
            baseLocal = temp.value;
            basePositions = temp.positions;
        }
        const methodName = cloneText(propertyAccessExpression.name.getText(this.sourceFile));

        let methodSignature: MethodSignature;
        let invokeExpr: Value;
        let invokeExprPositions: FullPosition[];
        const argPositions = args.argPositions;
        if (baseLocal.getName() === Builtin.OBJECT) {
            // Object.xxx() 特判（照搬 propertyAccessExpressionToValue：含 locals.delete 副作用）。
            this.locals.delete(baseLocal.getName());
            methodSignature = new MethodSignature(Builtin.OBJECT_CLASS_SIGNATURE, ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(methodName));
            invokeExpr = new ArkStaticInvokeExpr(methodSignature, args.argValues, args.realGenericTypeIDs, args.spreadFlags);
            invokeExprPositions = new Array<FullPosition>(1 + argPositions.length);
            invokeExprPositions[0] = invokeExprPosition;
        } else {
            methodSignature = new MethodSignature(0, ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(methodName));
            const baseType = baseLocal.getType();
            if (baseType instanceof ClassType) {
                const sameClass = baseType.getClassSigID() === this.declaringClass.getClassSigID();
                const sameNameMethods = sameClass ? this.declaringClass.getMethodsWithName(methodName) : [];
                const declared = sameNameMethods.length === 1 && sameNameMethods[0].getDeclareSigIDs() === undefined;
                if (declared && sameNameMethods[0].getImplementationSignature() !== null) {
                    methodSignature = sameNameMethods[0].getSignature();
                }
            }
            invokeExpr = new ArkInstanceInvokeExpr(baseLocal, methodSignature, args.argValues, args.realGenericTypeIDs, args.spreadFlags);
            invokeExprPositions = new Array<FullPosition>(1 + basePositions.length + argPositions.length);
            invokeExprPositions[0] = invokeExprPosition;
            for (let i = 0; i < basePositions.length; i++) {
                invokeExprPositions[1 + i] = basePositions[i];
            }
        }
        for (let i = 0; i < argPositions.length; i++) {
            invokeExprPositions[invokeExprPositions.length - argPositions.length + i] = argPositions[i];
        }
        return { value: invokeExpr, valueOriginalPositions: invokeExprPositions, stmts };
    }

    private elementAccessCalleeToInvoke(
        elementAccessExpression: ts.ElementAccessExpression,
        args: ArgType,
        invokeExprPosition: FullPosition,
        currStmts: Stmt[]
    ): ValueAndStmts {
        // base 转换 + 物化——照搬 elementAccessExpressionToValueAndStmts。物化后必为 temp Local，故两个物化条件可并。
        const baseInner = this.tsNodeToValueAndStmtsInto(elementAccessExpression.expression, currStmts);
        let baseValue = baseInner.value;
        let basePositions = baseInner.positions;
        if (IRUtils.moreThanOneAddress(baseValue) || !(baseValue instanceof Local)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(baseValue, basePositions, currStmts);
            baseValue = temp.value;
            basePositions = temp.positions;
        }

        // argument 转换 + 物化——照搬同函数后半。
        const argInner = this.tsNodeToValueAndStmtsInto(elementAccessExpression.argumentExpression, currStmts);
        let indexArgValue = argInner.value;
        let indexArgPositions = argInner.positions;
        if (IRUtils.moreThanOneAddress(indexArgValue)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(indexArgValue, indexArgPositions, currStmts);
            indexArgValue = temp.value;
            indexArgPositions = temp.positions;
        }

        let methodSignature: MethodSignature;
        const argPositions = args.argPositions;
        let invokeExprPositions: FullPosition[];
        const baseType = baseValue.getType();
        if (baseType instanceof ArrayType || baseType instanceof StringType) {
            // Array/String 分支——复刻 handleArrayRefInvoke（含 stmts.pop() quirk：
            // 方法名用源码文本，argument 物化 stmt 丢弃）。
            const indexText = cloneText(elementAccessExpression.argumentExpression.getText(this.sourceFile));
            methodSignature = ArkSignatureBuilder.buildMethodSignatureFromMethodName(indexText);
            const discardedStmt = currStmts.pop();
            discardedStmt?.block?.remove(discardedStmt);
            invokeExprPositions = new Array<FullPosition>(2 + argPositions.length);
            invokeExprPositions[0] = invokeExprPosition;
            invokeExprPositions[1] = basePositions[0];
        } else {
            // dynamic 分支——复刻原 handleFieldRefInvoke instance 路径。
            methodSignature = new MethodSignature(0, ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(indexArgValue.toString()));
            invokeExprPositions = new Array<FullPosition>(1 + basePositions.length + indexArgPositions.length + argPositions.length);
            invokeExprPositions[0] = invokeExprPosition;
            for (let i = 0; i < basePositions.length; i++) {
                invokeExprPositions[1 + i] = basePositions[i];
            }
            for (let i = 0; i < indexArgPositions.length; i++) {
                invokeExprPositions[1 + basePositions.length + i] = indexArgPositions[i];
            }
        }
        const invokeExpr = new ArkInstanceInvokeExpr(baseValue as Local, methodSignature, args.argValues, args.realGenericTypeIDs, args.spreadFlags);
        for (let i = 0; i < argPositions.length; i++) {
            invokeExprPositions[invokeExprPositions.length - argPositions.length + i] = argPositions[i];
        }
        return { value: invokeExpr, valueOriginalPositions: invokeExprPositions, stmts: currStmts };
    }

    private handleLocalInvoke(
        calleeValue: Local,
        callExpression: ts.CallExpression | ts.TaggedTemplateExpression,
        args: ArgType,
        invokeExprPosition: FullPosition,
        calleePositions: FullPosition[],
        currStmts: Stmt[]
    ): ValueAndStmts {
        let invokeExpr: Value;
        const calleeName = calleeValue.getName();

        if (this.isCustomViewCall(calleeName, callExpression)) {
            return this.generateCustomViewStmt(calleeName, args.argValues, args.argPositions, callExpression as ts.CallExpression, currStmts);
        } else if (this.isSystemComponentCall(calleeName, callExpression)) {
            return this.generateSystemComponentStmt(calleeName, args.argValues, args.argPositions, callExpression as ts.CallExpression, currStmts);
        }

        const argPositions = args.argPositions;
        const isPtrInvoke = !this.getGlobals()?.has(calleeName) || calleeValue.getType() instanceof FunctionType;
        const invokeExprPositions: FullPosition[] = new Array<FullPosition>(
            1 + (isPtrInvoke ? Math.max(calleePositions.length - 1, 0) : 0) + argPositions.length
        );
        let writeIdx = 0;
        invokeExprPositions[writeIdx++] = invokeExprPosition;
        const methodSignature = ArkSignatureBuilder.buildMethodSignatureFromMethodName(calleeName);
        if (isPtrInvoke) {
            // the call to the left value or a value of function type should be ptr invoke expr.
            invokeExpr = new ArkPtrInvokeExpr(methodSignature, calleeValue, args.argValues, args.realGenericTypeIDs, args.spreadFlags);
            for (let i = 1; i < calleePositions.length; i++) {
                invokeExprPositions[writeIdx++] = calleePositions[i];
            }
        } else {
            invokeExpr = new ArkStaticInvokeExpr(methodSignature, args.argValues, args.realGenericTypeIDs, args.spreadFlags);
        }

        for (let i = 0; i < argPositions.length; i++) {
            invokeExprPositions[writeIdx++] = argPositions[i];
        }
        return {
            value: invokeExpr,
            valueOriginalPositions: invokeExprPositions,
            stmts: currStmts,
        };
    }

    private isCustomViewCall(callerName: string, callExpression: ts.CallExpression | ts.TaggedTemplateExpression): boolean {
        if (!ts.isCallExpression(callExpression)) {
            return false;
        }
        const classSignature = new ClassSignature(callerName, this.declaringFile.getFileSigID());
        const cls = ModelUtils.getClass(this.declaringMethod, classSignature);
        return cls?.hasComponentDecorator() ?? false;
    }

    private isSystemComponentCall(calleeName: string, callExpression: ts.CallExpression | ts.TaggedTemplateExpression): boolean {
        return (calleeName === COMPONENT_FOR_EACH || calleeName === COMPONENT_LAZY_FOR_EACH) && ts.isCallExpression(callExpression);
    }

    private handleDefaultInvoke(
        calleeValue: Value,
        args: ArgType,
        invokeExprPosition: FullPosition,
        calleePositions: FullPosition[],
        currStmts: Stmt[]
    ): ValueAndStmts {
        const stmts = currStmts;
        const temp = this.arkIRTransformer.generateAssignStmtForValueInto(calleeValue, calleePositions, stmts);
        const newCalleeValue = temp.value;

        const invokeExpr = new ArkPtrInvokeExpr(
            ArkSignatureBuilder.buildMethodSignatureFromMethodName((newCalleeValue as Local).getName()),
            newCalleeValue as Local,
            args.argValues,
            args.realGenericTypeIDs,
            args.spreadFlags
        );
        const argPositions = args.argPositions;
        const invokeExprPositions: FullPosition[] = new Array<FullPosition>(2 + argPositions.length);
        invokeExprPositions[0] = invokeExprPosition;
        invokeExprPositions[1] = calleePositions[1];
        for (let i = 0; i < argPositions.length; i++) {
            invokeExprPositions[2 + i] = argPositions[i];
        }
        return {
            value: invokeExpr,
            valueOriginalPositions: invokeExprPositions,
            stmts: stmts,
        };
    }

    private parseArgumentsOfCallExpression(
        currStmts: Stmt[],
        callExpression: ts.CallExpression
    ): ArgType {
        let realGenericTypeIDs: number[] | undefined;
        if (callExpression.typeArguments) {
            const typeArguments = callExpression.typeArguments;
            const count = typeArguments.length;
            realGenericTypeIDs = new Array<number>(count);
            for (let i = 0; i < count; i++) {
                realGenericTypeIDs[i] = this.resolveTypeNode(typeArguments[i]);
            }
        }

        let builderMethodIndexes: Set<number> | undefined;
        if (ts.isIdentifier(callExpression.expression)) {
            const callerName = cloneText(callExpression.expression.text);
            if (callerName === COMPONENT_FOR_EACH || callerName === COMPONENT_LAZY_FOR_EACH) {
                builderMethodIndexes = new Set<number>([1]);
            }
        }
        const { argValues, argPositions, spreadFlags } = this.parseArguments(currStmts, callExpression.arguments, builderMethodIndexes);
        return { realGenericTypeIDs, argValues, argPositions, spreadFlags };
    }

    private parseArguments(
        currStmts: Stmt[],
        argumentNodes?: ts.NodeArray<ts.Expression>,
        builderMethodIndexes?: Set<number>
    ): {
        argValues: Value[];
        argPositions: FullPosition[];
        spreadFlags?: boolean[];
    } {
        const argCount = argumentNodes ? argumentNodes.length : 0;
        const argValues: Value[] = argCount === 0 ? EMPTY_VALUES : new Array<Value>(argCount);
        const argPositions: FullPosition[] = argCount === 0 ? [] : new Array<FullPosition>(argCount);
        let spreadFlags: boolean[] | undefined = [];
        if (argumentNodes) {
            spreadFlags = new Array<boolean>(argCount).fill(false);
            for (let i = 0; i < argCount; i++) {
                spreadFlags[i] = ts.isSpreadElement(argumentNodes[i]);
                const argument = argumentNodes[i];
                const prevBuilderMethodContextFlag = this.builderMethodContextFlag;
                if (builderMethodIndexes?.has(i)) {
                    this.builderMethodContextFlag = true;
                    this.arkIRTransformer.setBuilderMethodContextFlag(true);
                }
                let { value: argValue, valueOriginalPositions: argPositionsSingle, stmts: argStmts } = this.tsNodeToSingleAddressValueAndStmts(argument);
                this.builderMethodContextFlag = prevBuilderMethodContextFlag;
                this.arkIRTransformer.setBuilderMethodContextFlag(prevBuilderMethodContextFlag);
                for (let j = 0; j < argStmts.length; j++) {
                    currStmts.push(argStmts[j]);
                }
                argValues[i] = argValue;
                argPositions[i] = argPositionsSingle[0];
            }
        }
        return {
            argValues,
            argPositions,
            spreadFlags: spreadFlags.every(f => f === false) ? undefined : spreadFlags,
        };
    }

    private callableNodeToValueAndStmts(callableNode: ts.ArrowFunction | ts.FunctionExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        const result = this.callableNodeToValueAndStmtsInto(callableNode, stmts);
        return {
            value: result.value,
            valueOriginalPositions: result.positions,
            stmts,
        };
    }

    private callableNodeToValueAndStmtsInto(callableNode: ts.ArrowFunction | ts.FunctionExpression, out: Stmt[]): ValueInfo {
        const arrowArkMethod = new ArkMethod(this.declaringClass.getClassSigID());
        if (this.builderMethodContextFlag) {
            ModelUtils.implicitArkUIBuilderMethods.add(arrowArkMethod);
        }
        buildArkMethodFromArkClass(callableNode, this.declaringClass, arrowArkMethod, this.sourceFile, this.declaringMethod);

        const callableValue = this.addNewLocal(arrowArkMethod.getName(), arrowArkMethod.getSignature().getFunctionTypeID());
        return {
            value: callableValue,
            positions: [FullPosition.buildFromNode(callableNode, this.sourceFile)],
        };
    }

    private newExpressionToValueAndStmtsInto(newExpression: ts.NewExpression, out: Stmt[]): ValueInfo {
        let className = '';
        if (ts.isClassExpression(newExpression.expression) && newExpression.expression.name) {
            className = cloneText(newExpression.expression.name.text);
        } else {
            className = cloneText(newExpression.expression.getText(this.sourceFile));
        }
        if (className === Builtin.ARRAY) {
            return this.newArrayExpressionToValueAndStmtsInto(newExpression, out);
        }

        let realGenericTypeIDs: number[] | undefined;
        if (newExpression.typeArguments) {
            const typeArguments = newExpression.typeArguments;
            const count = typeArguments.length;
            realGenericTypeIDs = new Array<number>(count);
            for (let i = 0; i < count; i++) {
                realGenericTypeIDs[i] = this.resolveTypeNode(typeArguments[i]);
            }
        }

        let classSignature = ArkSignatureBuilder.buildClassSignatureFromClassName(className);
        let classTypeID = ClassType.getOrCreate(classSignature, realGenericTypeIDs);
        if (className === Builtin.OBJECT) {
            classSignature = Builtin.OBJECT_CLASS_SIGNATURE;
            classTypeID = Builtin.OBJECT_CLASS_TYPE_ID;
        }

        const newExpr = new ArkNewExpr(classTypeID);
        const { value: newLocal, positions: newLocalPositions } = this.arkIRTransformer.generateAssignStmtForValueInto(
            newExpr,
            [FullPosition.buildFromNode(newExpression, this.sourceFile)],
            out
        );

        const constructorMethodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(CONSTRUCTOR_NAME);
        // Object path: a stub class signature (unclear) is routed to the temp canonicalizer
        // inside the constructor — no formal interning without a model.
        const constructorMethodSignature = new MethodSignature(classSignature, constructorMethodSubSignature);

        const {
            argValues: argValues,
            argPositions: argPositions,
        } = this.parseArguments(out, newExpression.arguments);
        const instanceInvokeExpr = new ArkInstanceInvokeExpr(newLocal as Local, constructorMethodSignature, argValues);

        const assignStmt = new ArkAssignStmt(newLocal, instanceInvokeExpr, this.getCurrentBlock());
        const assignStmtPositions = [newLocalPositions[0], newLocalPositions[0], ...newLocalPositions, ...argPositions];
        assignStmt.setOperandOriginalPositions(assignStmtPositions);
        out.push(assignStmt);
        return { value: newLocal, positions: assignStmtPositions };
    }

    private newArrayExpressionToValueAndStmtsInto(newArrayExpression: ts.NewExpression, out: Stmt[]): ValueInfo {
        let baseTypeID: number = UnknownType.getInstanceID();
        if (newArrayExpression.typeArguments && newArrayExpression.typeArguments.length > 0) {
            const argumentTypeID = this.resolveTypeNode(newArrayExpression.typeArguments[0]);
            if (argumentTypeID !== AnyType.getInstanceID() && argumentTypeID !== UnknownType.getInstanceID()) {
                baseTypeID = argumentTypeID;
            }
        }
        const { argValues, argPositions } = this.parseArguments(out, newArrayExpression.arguments);
        let argumentsLength = argValues.length;
        let arrayLengthValue: Value = ValueUtil.getOrCreateNumberConst(argumentsLength);
        let arrayLength = argumentsLength;
        let arrayLengthPosition = FullPosition.DEFAULT;

        if (argumentsLength === 1) {
            const firstArgTypeID = argValues[0].getTypeID();
            if (firstArgTypeID === NumberType.getInstanceID() || firstArgTypeID === UnknownType.getInstanceID()) {
                arrayLengthValue = argValues[0];
                arrayLengthPosition = argPositions[0];
                arrayLength = -1;
            }
        }

        if (baseTypeID === UnknownType.getInstanceID()) {
            if (argumentsLength > 1) {
                const firstArgTypeID = argValues[0].getTypeID();
                if (firstArgTypeID !== UnknownType.getInstanceID()) {
                    baseTypeID = argValues[0].getTypeID();
                }
            } else {
                baseTypeID = AnyType.getInstanceID();
            }
        }
        const result = this.generateArrayExprAndStmts(
            baseTypeID,
            arrayLengthValue,
            arrayLengthPosition,
            arrayLength,
            argValues,
            argPositions,
            out,
            FullPosition.buildFromNode(newArrayExpression, this.sourceFile),
            false
        );
        return { value: result.value, positions: result.valueOriginalPositions };
    }

    private arrayLiteralExpressionToValueAndStmtsInto(arrayLiteralExpression: ts.ArrayLiteralExpression, out: Stmt[]): ValueInfo {
        const elementTypes: Type[] = [];
        const elementValues: Value[] = [];
        const elementPositions: FullPosition[] = [];
        const arrayLength = arrayLiteralExpression.elements.length;
        let firstSpreadIdx = -1;
        for (let i = 0; i < arrayLength; i++) {
            if (ts.isSpreadElement(arrayLiteralExpression.elements[i]) && firstSpreadIdx === -1) {
                firstSpreadIdx = i;
            }
            const { value: elementValue, positions: elementPosition } =
                this.tsNodeToSingleAddressValueAndStmtsInto(arrayLiteralExpression.elements[i], out);
            elementValues.push(elementValue);
            elementTypes.push(elementValue.getType());
            elementPositions.push(elementPosition[0]);
        }

        const wholePosition = FullPosition.buildFromNode(arrayLiteralExpression, this.sourceFile);
        if (firstSpreadIdx === -1) { // only literal elements
            const result = this.generateArrayExprFromLiteral(elementValues, elementTypes, elementPositions, wholePosition, 0, arrayLength, out);
            return { value: result.value, positions: result.valueOriginalPositions };
        } else if (firstSpreadIdx === 0) {
            const scene = this.declaringFile.getScene();
            if (arrayLength === 1) { // only spread element
                const sliceMethodSignature = Builtin.buildArrayMethodSignature(Builtin.SLICE, scene);
                const sliceInvokeExpr = new ArkInstanceInvokeExpr(elementValues[0] as Local, sliceMethodSignature, []);
                const sliceInvokeExprPositions = [wholePosition, elementPositions[0]];
                return { value: sliceInvokeExpr, positions: sliceInvokeExprPositions };
            } else { // spread element start
                const concatMethodSignature = Builtin.buildArrayMethodSignature(Builtin.CONCAT, scene);
                const concatInvokeExpr = new ArkInstanceInvokeExpr(elementValues[0] as Local, concatMethodSignature, elementValues.slice(1));
                const concatInvokeExprPositions = [wholePosition, ...elementPositions];
                return { value: concatInvokeExpr, positions: concatInvokeExprPositions };
            }
        } else { // contains spread elements and begins with literal elements.
            const beginLiteralValueAndStmts =
                this.generateArrayExprFromLiteral(elementValues, elementTypes, elementPositions, wholePosition, 0, firstSpreadIdx, out);
            const scene = this.declaringFile.getScene();
            const concatMethodSignature = Builtin.buildArrayMethodSignature(Builtin.CONCAT, scene);
            const concatInvokeExpr = new ArkInstanceInvokeExpr(
                beginLiteralValueAndStmts.value as Local, concatMethodSignature, elementValues.slice(firstSpreadIdx));
            const concatInvokeExprPositions = [wholePosition, beginLiteralValueAndStmts.valueOriginalPositions[0], ...elementPositions.slice(firstSpreadIdx)];
            return { value: concatInvokeExpr, positions: concatInvokeExprPositions };
        }
    }

    private generateArrayExprFromLiteral(elementValues: Value[], elementTypes: Type[], elementPositions: FullPosition[],
        wholePosition: FullPosition, start: number, end: number, currStmts: Stmt[]): ValueAndStmts {
        const elementTypesSet: Set<Type> = new Set(elementTypes.slice(start, end));
        let baseTypeID: number = AnyType.getInstanceID();
        if (elementTypesSet.size === 1) {
            baseTypeID = internChild(elementTypes[start]);
        } else if (elementTypesSet.size > 1) {
            baseTypeID = UnionType.getOrCreate(Array.from(elementTypesSet).map(t => internChild(t)));
        }

        const newArrayExprPosition =
            start === end || end - start === elementPositions.length ? wholePosition : FullPosition.merge(elementPositions[start], elementPositions[end - 1]);
        return this.generateArrayExprAndStmts(
            baseTypeID,
            ValueUtil.getOrCreateNumberConst(end - start),
            FullPosition.DEFAULT,
            end - start,
            elementValues.slice(start, end),
            elementPositions.slice(start, end),
            currStmts,
            newArrayExprPosition,
            true
        );
    }

    private generateArrayExprAndStmts(
        baseTypeID: number,
        arrayLengthValue: Value,
        arrayLengthPosition: FullPosition,
        arrayLength: number,
        initializerValues: Value[],
        initializerPositions: FullPosition[],
        currStmts: Stmt[],
        newArrayExprPosition: FullPosition,
        fromLiteral: boolean
    ): ValueAndStmts {
        const stmts = currStmts;
        const newArrayExpr = new ArkNewArrayExpr(baseTypeID, arrayLengthValue, fromLiteral);
        const newArrayExprPositions = [newArrayExprPosition, arrayLengthPosition];
        const { value: arrayLocal, positions: arrayLocalPositions } =
            this.arkIRTransformer.generateAssignStmtForValueInto(newArrayExpr, newArrayExprPositions, stmts);
        for (let i = 0; i < arrayLength; i++) {
            const indexValue = ValueUtil.getOrCreateNumberConst(i);
            const arrayRef = new ArkArrayRef(arrayLocal as Local, indexValue);
            const arrayRefPositions = [arrayLocalPositions[0], ...arrayLocalPositions, FullPosition.DEFAULT];
            const assignStmt = new ArkAssignStmt(arrayRef, initializerValues[i], this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([...arrayRefPositions, initializerPositions[i]]);
            stmts.push(assignStmt);
        }
        return {
            value: arrayLocal,
            valueOriginalPositions: arrayLocalPositions,
            stmts: stmts,
        };
    }

    private prefixUnaryExpressionToValueAndStmtsInto(prefixUnaryExpression: ts.PrefixUnaryExpression, out: Stmt[]): ValueInfo {
        const { value: originOperandValue, positions: originOperandPositions } =
            this.tsNodeToValueAndStmtsInto(prefixUnaryExpression.operand, out);
        let operandValue: Value;
        let operandPositions: FullPosition[];
        if (IRUtils.moreThanOneAddress(originOperandValue)) {
            ({ value: operandValue, positions: operandPositions } =
                this.arkIRTransformer.generateAssignStmtForValueInto(originOperandValue, originOperandPositions, out));
        } else {
            operandValue = originOperandValue;
            operandPositions = originOperandPositions;
        }

        const operatorToken = prefixUnaryExpression.operator;
        let exprPositions = [FullPosition.buildFromNode(prefixUnaryExpression, this.sourceFile)];
        if (operatorToken === ts.SyntaxKind.PlusPlusToken || operatorToken === ts.SyntaxKind.MinusMinusToken) {
            const binaryOperator = operatorToken === ts.SyntaxKind.PlusPlusToken ? NormalBinaryOperator.Addition : NormalBinaryOperator.Subtraction;
            const binopExpr = new ArkNormalBinopExpr(operandValue, ValueUtil.getOrCreateNumberConst(1), binaryOperator);
            exprPositions.push(...operandPositions, FullPosition.DEFAULT);
            const assignStmt = new ArkAssignStmt(operandValue, binopExpr, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([...operandPositions, ...exprPositions]);
            out.push(assignStmt);
            if (operandValue !== originOperandValue) {
                const lastAssignStmt = new ArkAssignStmt(originOperandValue, operandValue, this.getCurrentBlock());
                lastAssignStmt.setOperandOriginalPositions([...originOperandPositions, ...operandPositions]);
                out.push(lastAssignStmt);
            }
            return { value: originOperandValue, positions: originOperandPositions };
        } else if (operatorToken === ts.SyntaxKind.PlusToken) {
            return { value: operandValue, positions: operandPositions };
        } else {
            let unopExpr: Value;
            const operator = ArkIRTransformer.tokenToUnaryOperator(operatorToken);
            if (operator) {
                unopExpr = new ArkUnopExpr(operandValue, operator);
                exprPositions.push(...operandPositions);
            } else {
                unopExpr = ValueUtil.getUndefinedConst();
                exprPositions = [FullPosition.DEFAULT];
            }
            return { value: unopExpr, positions: exprPositions };
        }
    }

    private generateAssignmentForPostfixOperator(operatorToken: ts.SyntaxKind,
        postfixUnaryExpression: ts.PostfixUnaryExpression,
        originOperandValue: Value,
        originOperandPositions: FullPosition[], stmts: Stmt[]): Value | undefined {
        let returnValue: Value | undefined;
        let parent = postfixUnaryExpression.parent;
        let parentChild = postfixUnaryExpression as ts.Node;
        while (parent && parent.kind === ts.SyntaxKind.ParenthesizedExpression) {
            parentChild = parent;
            parent = parent.parent;
        }
        let shouldSkipAssignment = false;

        if (parent && parent.kind === ts.SyntaxKind.ExpressionStatement) {
            shouldSkipAssignment = true;
        }

        if (parent && parent.kind === ts.SyntaxKind.ForStatement) {
            const forStatement = parent as ts.ForStatement;
            const condition = forStatement.condition;
            if (condition !== parentChild) {
                shouldSkipAssignment = true;
            }
        }

        if (!shouldSkipAssignment) {
            const { value: tempValue } = this.arkIRTransformer.generateAssignStmtForValueInto(originOperandValue, originOperandPositions, stmts);
            returnValue = tempValue;
        }
        return returnValue;
    }

    private postfixUnaryExpressionToValueAndStmtsInto(postfixUnaryExpression: ts.PostfixUnaryExpression, out: Stmt[]): ValueInfo {
        const { value: originOperandValue, positions: originOperandPositions } =
            this.tsNodeToValueAndStmtsInto(postfixUnaryExpression.operand, out);
        let operandValue: Value;
        let operandPositions: FullPosition[];
        if (IRUtils.moreThanOneAddress(originOperandValue)) {
            ({ value: operandValue, positions: operandPositions } =
                this.arkIRTransformer.generateAssignStmtForValueInto(originOperandValue, originOperandPositions, out));
        } else {
            operandValue = originOperandValue;
            operandPositions = originOperandPositions;
        }
        let exprPositions = [FullPosition.buildFromNode(postfixUnaryExpression, this.sourceFile)];
        const operatorToken = postfixUnaryExpression.operator;
        if (operatorToken === ts.SyntaxKind.PlusPlusToken || operatorToken === ts.SyntaxKind.MinusMinusToken) {
            let returnValue = this.generateAssignmentForPostfixOperator(operatorToken, postfixUnaryExpression, originOperandValue, originOperandPositions, out);
            const binaryOperator = operatorToken === ts.SyntaxKind.PlusPlusToken ? NormalBinaryOperator.Addition : NormalBinaryOperator.Subtraction;
            const binopExpr = new ArkNormalBinopExpr(operandValue, ValueUtil.getOrCreateNumberConst(1), binaryOperator);
            exprPositions.push(...operandPositions, FullPosition.DEFAULT);
            const assignStmt = new ArkAssignStmt(operandValue, binopExpr, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([...operandPositions, ...exprPositions]);
            out.push(assignStmt);
            if (operandValue !== originOperandValue) {
                const lastAssignStmt = new ArkAssignStmt(originOperandValue, operandValue, this.getCurrentBlock());
                lastAssignStmt.setOperandOriginalPositions([...originOperandPositions, ...operandPositions]);
                out.push(lastAssignStmt);
            }
            if (returnValue === undefined) {
                returnValue = originOperandValue;
            }
            return {
                value: returnValue, positions: originOperandPositions,
            };
        }
        return {
            value: ValueUtil.getUndefinedConst(),
            positions: [FullPosition.DEFAULT],
        };
    }

    private awaitExpressionToValueAndStmtsInto(awaitExpression: ts.AwaitExpression, out: Stmt[]): ValueInfo {
        let { value: promiseValue, positions: promisePositions } = this.tsNodeToValueAndStmtsInto(awaitExpression.expression, out);
        if (IRUtils.moreThanOneAddress(promiseValue)) {
            ({ value: promiseValue, positions: promisePositions } =
                this.arkIRTransformer.generateAssignStmtForValueInto(promiseValue, promisePositions, out));
        }
        const awaitExpr = new ArkAwaitExpr(promiseValue);
        const awaitExprPositions = [FullPosition.buildFromNode(awaitExpression, this.sourceFile), ...promisePositions];
        return {
            value: awaitExpr,
            positions: awaitExprPositions,
        };
    }

    private yieldExpressionToValueAndStmtsInto(yieldExpression: ts.YieldExpression, out: Stmt[]): ValueInfo {
        let yieldValue: Value = ValueUtil.getUndefinedConst();
        let yieldPositions = [FullPosition.DEFAULT];
        if (yieldExpression.expression) {
            ({ value: yieldValue, positions: yieldPositions } = this.tsNodeToValueAndStmtsInto(yieldExpression.expression, out));
        }

        const yieldExpr = new ArkYieldExpr(yieldValue);
        const yieldExprPositions = [FullPosition.buildFromNode(yieldExpression, this.sourceFile), ...yieldPositions];
        return {
            value: yieldExpr,
            positions: yieldExprPositions,
        };
    }

    private deleteExpressionToValueAndStmtsInto(deleteExpression: ts.DeleteExpression, out: Stmt[]): ValueInfo {
        const { value: exprValue, positions: exprPositions } = this.tsNodeToValueAndStmtsInto(deleteExpression.expression, out);
        const deleteExpr = new ArkDeleteExpr(exprValue as AbstractFieldRef);
        const deleteExprPositions = [FullPosition.buildFromNode(deleteExpression, this.sourceFile), ...exprPositions];
        return {
            value: deleteExpr,
            positions: deleteExprPositions,
        };
    }

    private voidExpressionToValueAndStmtsInto(voidExpression: ts.VoidExpression, out: Stmt[]): ValueInfo {
        const { value: exprValue, positions: exprPositions } = this.tsNodeToValueAndStmtsInto(voidExpression.expression, out);
        this.arkIRTransformer.generateAssignStmtForValueInto(exprValue, exprPositions, out);
        return {
            value: ValueUtil.getUndefinedConst(),
            positions: [FullPosition.DEFAULT],
        };
    }

    private typeOfExpressionToValueAndStmtsInto(typeOfExpression: ts.TypeOfExpression, out: Stmt[]): ValueInfo {
        const { value: exprValue, positions: exprPositions } = this.tsNodeToValueAndStmtsInto(typeOfExpression.expression, out);
        const typeOfExpr = new ArkTypeOfExpr(exprValue);
        const typeOfExprPositions = [FullPosition.buildFromNode(typeOfExpression, this.sourceFile), ...exprPositions];
        return {
            value: typeOfExpr,
            positions: typeOfExprPositions,
        };
    }

    private asExpressionToValueAndStmtsInto(asExpression: ts.AsExpression, out: Stmt[]): ValueInfo {
        let { value: exprValue, positions: exprPositions } = this.tsNodeToValueAndStmtsInto(asExpression.expression, out);
        if (IRUtils.moreThanOneAddress(exprValue)) {
            ({ value: exprValue, positions: exprPositions } =
                this.arkIRTransformer.generateAssignStmtForValueInto(exprValue, exprPositions, out));
        }
        const castExpr = new ArkCastExpr(exprValue, this.resolveTypeNode(asExpression.type));
        const castExprPositions = [FullPosition.buildFromNode(asExpression, this.sourceFile), ...exprPositions];
        return {
            value: castExpr,
            positions: castExprPositions,
        };
    }

    private typeAssertionToValueAndStmtsInto(typeAssertion: ts.TypeAssertion, out: Stmt[]): ValueInfo {
        const { value: exprValue, positions: exprPositions } = this.tsNodeToValueAndStmtsInto(typeAssertion.expression, out);
        const castExpr = new ArkCastExpr(exprValue, this.resolveTypeNode(typeAssertion.type));
        const castExprPositions = [FullPosition.buildFromNode(typeAssertion, this.sourceFile), ...exprPositions];
        return {
            value: castExpr,
            positions: castExprPositions,
        };
    }

    public variableDeclarationListToValueAndStmts(variableDeclarationList: ts.VariableDeclarationList): ValueAndStmts {
        const stmts: Stmt[] = [];
        const isConst = (variableDeclarationList.flags & ts.NodeFlags.Const) !== 0;
        for (const declaration of variableDeclarationList.declarations) {
            const { stmts: declaredStmts } = this.variableDeclarationToValueAndStmts(declaration, isConst);
            declaredStmts.forEach(s => stmts.push(s));
        }
        return {
            value: ValueUtil.getUndefinedConst(),
            valueOriginalPositions: [FullPosition.DEFAULT],
            stmts: stmts,
        };
    }

    public variableDeclarationToValueAndStmts(variableDeclaration: ts.VariableDeclaration, isConst: boolean, needRightOp: boolean = true): ValueAndStmts {
        const leftOpNode = variableDeclaration.name;
        const rightOpNode = variableDeclaration.initializer;
        const declarationTypeID = variableDeclaration.type ? this.resolveTypeNode(variableDeclaration.type) : UnknownType.getInstanceID();
        return this.assignmentToValueAndStmts(leftOpNode, rightOpNode, true, isConst, declarationTypeID, needRightOp);
    }

    private assignmentToValueAndStmts(leftOpNode: ts.Node, rightOpNode: ts.Node | undefined, variableDefFlag: boolean,
        isConst: boolean, declarationTypeID: number, needRightOp: boolean = true): ValueAndStmts {
        const isArrayDestructuring = ts.isArrayBindingPattern(leftOpNode) || ts.isArrayLiteralExpression(leftOpNode);
        const isObjectDestructuring = ts.isObjectBindingPattern(leftOpNode) || ts.isObjectLiteralExpression(leftOpNode);
        // In declarations the destructuring target is a binding pattern, in assignments an array/object literal.
        const leftResult = this.leftOpToValueAndStmts(leftOpNode, variableDefFlag, isConst);
        if (!needRightOp) {
            return { value: leftResult.value, valueOriginalPositions: leftResult.valueOriginalPositions, stmts: leftResult.stmts };
        }

        const rightResult = this.assignmentRightOpToValueAndStmts(rightOpNode, leftResult.value);
        if (leftResult.value instanceof Local) {
            if (variableDefFlag) {
                leftResult.value.setConstFlag(isConst);
                leftResult.value.setTypeID(declarationTypeID);
            }
            const leftTypeID = leftResult.value.getTypeID();
            const rightTypeID = rightResult.value.getTypeID();
            const declaredTypeID =
                leftTypeID === UnknownType.getInstanceID() && rightTypeID !== UnknownType.getInstanceID() && rightTypeID !== UndefinedType.getInstanceID()
                    ? rightTypeID
                    : leftTypeID;
            const unifiedTypeID = unifyDeclaredTypeWithInitializer(resolveChild(declaredTypeID), resolveChild(rightTypeID));
            if (unifiedTypeID !== leftTypeID) {
                leftResult.value.setTypeID(unifiedTypeID);
            }
        }
        const assignStmt = new ArkAssignStmt(leftResult.value, rightResult.value, this.getCurrentBlock());
        const leftPositions = leftResult.valueOriginalPositions;
        const operandPositions = new Array<FullPosition>(leftPositions.length + rightResult.valueOriginalPositions.length);
        for (let i = 0; i < leftPositions.length; i++) {
            operandPositions[i] = leftPositions[i];
        }
        const rightPositions = rightResult.valueOriginalPositions;
        for (let i = 0; i < rightPositions.length; i++) {
            operandPositions[leftPositions.length + i] = rightPositions[i];
        }
        assignStmt.setOperandOriginalPositions(operandPositions);
        const destructuring = isArrayDestructuring || isObjectDestructuring;
        if (destructuring) {
            rightResult.stmts.push(assignStmt);
        }
        for (let i = 0; i < leftResult.stmts.length; i++) {
            rightResult.stmts.push(leftResult.stmts[i]);
        }
        if (!destructuring) {
            rightResult.stmts.push(assignStmt);
        }
        if (destructuring && leftResult.stmts.length > 0) {
            this.getCurrentBlock().addTail(leftResult.stmts);
        }
        return { value: leftResult.value, valueOriginalPositions: leftResult.valueOriginalPositions, stmts: rightResult.stmts };
    }

    /** 左值形态分派：标识符 / 数组解构 / 对象解构 / 普通节点（分支互斥，按优先级早退）。 */
    private leftOpToValueAndStmts(leftOpNode: ts.Node, variableDefFlag: boolean, isConst: boolean): ValueAndStmts {
        if (ts.isIdentifier(leftOpNode)) {
            return this.identifierToValueAndStmts(leftOpNode, variableDefFlag);
        }
        if (ts.isArrayBindingPattern(leftOpNode) || ts.isArrayLiteralExpression(leftOpNode)) {
            return this.arrayDestructuringToValueAndStmts(leftOpNode, isConst);
        }
        if (ts.isObjectBindingPattern(leftOpNode) || ts.isObjectLiteralExpression(leftOpNode)) {
            return this.objectDestructuringToValueAndStmts(leftOpNode, isConst);
        }
        return this.tsNodeToValueAndStmts(leftOpNode);
    }

    private assignmentRightOpToValueAndStmts(rightOpNode: ts.Node | undefined, leftValue: Value): ValueAndStmts {
        let rightValue: Value;
        let rightPositions: FullPosition[];
        let rightStmts: Stmt[];
        if (rightOpNode) {
            const rightResult = this.tsNodeToValueAndStmts(rightOpNode);
            rightValue = rightResult.value;
            rightPositions = rightResult.valueOriginalPositions;
            rightStmts = rightResult.stmts;
        } else {
            rightValue = ValueUtil.getUndefinedConst();
            rightPositions = [FullPosition.DEFAULT];
            rightStmts = [];
        }
        if (IRUtils.moreThanOneAddress(leftValue) && IRUtils.moreThanOneAddress(rightValue)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(rightValue, rightPositions, rightStmts);
            rightValue = temp.value;
            rightPositions = temp.positions;
        }
        return {
            value: rightValue,
            valueOriginalPositions: rightPositions,
            stmts: rightStmts,
        };
    }

    // In assignment patterns, the left operand will be an array literal expression
    private arrayDestructuringToValueAndStmts(arrayDestructuring: ts.ArrayBindingPattern | ts.ArrayLiteralExpression,
        isConst: boolean = false): ValueAndStmts {
        const stmts: Stmt[] = [];
        const arrayTempLocal = this.generateTempLocal();
        const wholePosition = FullPosition.buildFromNode(arrayDestructuring, this.sourceFile);
        const elements = arrayDestructuring.elements;
        const isArrayBindingPattern = ts.isArrayBindingPattern(arrayDestructuring);
        for (let i = 0; i < elements.length; i++) {
            const element = elements[i];
            if (ts.isOmittedExpression(element)) {
                continue;
            }

            const targetLocalPosition = FullPosition.buildFromNode(element, this.sourceFile);
            if (ts.isSpreadElement(element) || (ts.isBindingElement(element) && element.dotDotDotToken)) {
                const nodeInsideRest = ts.isSpreadElement(element) ? element.expression : element.name;
                let targetLocal: Value;
                let stmtsInsideRest: Stmt[] = [];
                if (ts.isArrayBindingPattern(nodeInsideRest) || ts.isArrayLiteralExpression(nodeInsideRest)) {
                    ({ value: targetLocal, stmts: stmtsInsideRest } = this.arrayDestructuringToValueAndStmts(nodeInsideRest, isConst));
                } else {
                    const elementName = cloneText(nodeInsideRest.getText(this.sourceFile));
                    targetLocal = ts.isBindingElement(element) ? this.addNewLocal(elementName) : this.getOrCreateLocal(elementName);
                }

                const sliceMethodSignature = Builtin.getOrCreateArrayStubMethodSignature(Builtin.SLICE);
                const sliceInvokeExpr = new ArkInstanceInvokeExpr(arrayTempLocal, sliceMethodSignature, [ValueUtil.getOrCreateNumberConst(i)]);
                const sliceInvokeExprPositions = [wholePosition, targetLocalPosition];
                const assignStmt = new ArkAssignStmt(targetLocal, sliceInvokeExpr, this.getCurrentBlock());
                assignStmt.setOperandOriginalPositions([targetLocalPosition, ...sliceInvokeExprPositions]);
                stmts.push(assignStmt);
                stmtsInsideRest.forEach(stmt => stmts.push(stmt));
            } else {
                const arrayRef = new ArkArrayRef(arrayTempLocal, ValueUtil.getOrCreateNumberConst(i));
                const arrayRefPositions = [wholePosition, wholePosition, FullPosition.DEFAULT];
                const itemName = cloneText(element.getText(this.sourceFile));
                const targetLocal = isArrayBindingPattern ? this.addNewLocal(itemName) : this.getOrCreateLocal(
                    itemName);
                isArrayBindingPattern && targetLocal.setConstFlag(isConst);
                const assignStmt = new ArkAssignStmt(targetLocal, arrayRef, this.getCurrentBlock());
                assignStmt.setOperandOriginalPositions([targetLocalPosition, ...arrayRefPositions]);
                stmts.push(assignStmt);
            }
        }
        return { value: arrayTempLocal, valueOriginalPositions: [wholePosition], stmts: stmts };
    }

    // In assignment patterns, the left operand will be an object literal expression
    private objectDestructuringToValueAndStmts(
        objectDestructuring: ts.ObjectBindingPattern | ts.ObjectLiteralExpression,
        isConst: boolean = false
    ): ValueAndStmts {
        const stmts: Stmt[] = [];
        const objectTempLocal = this.generateTempLocal();
        const leftOriginalPosition = FullPosition.buildFromNode(objectDestructuring, this.sourceFile);
        const isObjectBindingPattern = ts.isObjectBindingPattern(objectDestructuring);
        const elements = isObjectBindingPattern ? objectDestructuring.elements : objectDestructuring.properties;
        for (const element of elements) {
            let fieldName = '';
            let targetName = '';
            if (ts.isBindingElement(element)) {
                fieldName = element.propertyName ? cloneText(element.propertyName.getText(this.sourceFile)) : cloneText(element.name.getText(this.sourceFile));
                targetName = cloneText(element.name.getText(this.sourceFile));
            } else if (ts.isPropertyAssignment(element)) {
                fieldName = cloneText(element.name.getText(this.sourceFile));
                targetName = cloneText(element.initializer.getText(this.sourceFile));
            } else if (ts.isShorthandPropertyAssignment(element)) {
                fieldName = cloneText(element.name.getText(this.sourceFile));
                targetName = fieldName;
            } else {
                continue;
            }

            const fieldSignature = ArkSignatureBuilder.buildFieldSignatureFromFieldName(fieldName);
            const fieldRef = new ArkInstanceFieldRef(objectTempLocal, fieldSignature);
            const fieldRefPositions = [leftOriginalPosition, leftOriginalPosition];
            const targetLocal = isObjectBindingPattern ? this.addNewLocal(targetName) : this.getOrCreateLocal(targetName);
            isObjectBindingPattern && targetLocal.setConstFlag(isConst);
            const targetLocalPosition = FullPosition.buildFromNode(element, this.sourceFile);
            const assignStmt = new ArkAssignStmt(targetLocal, fieldRef, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([targetLocalPosition, ...fieldRefPositions]);
            stmts.push(assignStmt);
        }
        return {
            value: objectTempLocal,
            valueOriginalPositions: [leftOriginalPosition],
            stmts: stmts,
        };
    }

    private binaryExpressionToValueAndStmts(binaryExpression: ts.BinaryExpression): ValueAndStmts {
        const operatorToken = binaryExpression.operatorToken;
        if (operatorToken.kind === ts.SyntaxKind.FirstAssignment) {
            const leftOpNode = binaryExpression.left;
            const rightOpNode = binaryExpression.right;
            return this.assignmentToValueAndStmts(leftOpNode, rightOpNode, false, false, UnknownType.getInstanceID(), true);
        } else if (ArkValueTransformer.isCompoundAssignmentOperator(operatorToken.kind)) {
            return this.compoundAssignmentToValueAndStmts(binaryExpression);
        }
        const stmts: Stmt[] = [];
        const binaryExpressionPosition = FullPosition.buildFromNode(binaryExpression, this.sourceFile);
        const leftResult: ValueAndStmts = this.tsNodeToSingleAddressValueAndStmts(binaryExpression.left);
        leftResult.stmts.forEach(stmt => stmts.push(stmt));

        if (operatorToken.kind === ts.SyntaxKind.InstanceOfKeyword) {
            const instOfExpr = new ArkInstanceOfExpr(
                leftResult.value,
                UnclearReferenceType.getOrCreate(cloneText(binaryExpression.right.getText(this.sourceFile)))
            );
            const instOfExprPositions = [binaryExpressionPosition, ...leftResult.valueOriginalPositions];
            const instOfResult = this.arkIRTransformer.generateAssignStmtForValueInto(instOfExpr, instOfExprPositions, stmts);
            return { value: instOfResult.value, valueOriginalPositions: instOfResult.positions, stmts: stmts };
        }

        const rightResult = this.tsNodeToSingleAddressValueAndStmts(binaryExpression.right);
        rightResult.stmts.forEach(stmt => stmts.push(stmt));
        let exprValue: Value;
        let exprValuePositions = [binaryExpressionPosition];
        if (operatorToken.kind === ts.SyntaxKind.CommaToken) {
            exprValue = rightResult.value;
        } else {
            const operator = ArkIRTransformer.tokenToBinaryOperator(operatorToken.kind);
            if (operator) {
                if (this.isRelationalOperator(operator)) {
                    exprValue = new ArkConditionExpr(leftResult.value, rightResult.value, operator as RelationalBinaryOperator);
                } else {
                    exprValue = new ArkNormalBinopExpr(leftResult.value, rightResult.value, operator as NormalBinaryOperator);
                }
                exprValuePositions.push(...leftResult.valueOriginalPositions, ...rightResult.valueOriginalPositions);
            } else {
                exprValue = ValueUtil.getUndefinedConst();
                exprValuePositions.push(binaryExpressionPosition);
            }
        }
        return { value: exprValue, valueOriginalPositions: exprValuePositions, stmts: stmts };
    }

    private compoundAssignmentToValueAndStmts(binaryExpression: ts.BinaryExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        const { value: leftValueOrig, positions: leftPositionsOrig } =
            this.tsNodeToValueAndStmtsInto(binaryExpression.left, stmts);
        let leftValue: Value;
        let leftPositions: FullPosition[];
        if (leftValueOrig instanceof AbstractFieldRef) {
            const tempLocal = this.generateTempLocal();
            const readRefStmt = new ArkAssignStmt(tempLocal, leftValueOrig, this.getCurrentBlock());
            stmts.push(readRefStmt);
            leftValue = tempLocal;
            leftPositions = [leftPositionsOrig[0]];
        } else {
            leftValue = leftValueOrig;
            leftPositions = leftPositionsOrig;
        }
        const {
            value: rightValue,
            valueOriginalPositions: rightPositions,
            stmts: rightStmts,
        } = this.tsNodeToSingleAddressValueAndStmts(binaryExpression.right);
        rightStmts.forEach(stmt => stmts.push(stmt));
        const operator = this.compoundAssignmentTokenToBinaryOperator(binaryExpression.operatorToken.kind);
        if (operator) {
            const exprValue = new ArkNormalBinopExpr(leftValue, rightValue, operator);
            const exprValuePosition = FullPosition.buildFromNode(binaryExpression, this.sourceFile);
            const assignTarget = leftValueOrig instanceof AbstractFieldRef ? leftValueOrig : leftValue;
            const assignStmt = new ArkAssignStmt(assignTarget, exprValue, this.getCurrentBlock());
            assignStmt.setOperandOriginalPositions([
                ...(assignTarget === leftValueOrig ? leftPositionsOrig : leftPositions),
                exprValuePosition,
                ...leftPositions,
                ...rightPositions,
            ]);
            stmts.push(assignStmt);
        }
        return {
            value: leftValueOrig,
            valueOriginalPositions: leftPositionsOrig,
            stmts: stmts,
        };
    }

    private compoundAssignmentTokenToBinaryOperator(token: ts.SyntaxKind): NormalBinaryOperator | null {
        switch (token) {
            case ts.SyntaxKind.QuestionQuestionEqualsToken:
                return NormalBinaryOperator.NullishCoalescing;
            case ts.SyntaxKind.AsteriskAsteriskEqualsToken:
                return NormalBinaryOperator.Exponentiation;
            case ts.SyntaxKind.SlashEqualsToken:
                return NormalBinaryOperator.Division;
            case ts.SyntaxKind.PlusEqualsToken:
                return NormalBinaryOperator.Addition;
            case ts.SyntaxKind.MinusEqualsToken:
                return NormalBinaryOperator.Subtraction;
            case ts.SyntaxKind.AsteriskEqualsToken:
                return NormalBinaryOperator.Multiplication;
            case ts.SyntaxKind.PercentEqualsToken:
                return NormalBinaryOperator.Remainder;
            case ts.SyntaxKind.LessThanLessThanEqualsToken:
                return NormalBinaryOperator.LeftShift;
            case ts.SyntaxKind.GreaterThanGreaterThanEqualsToken:
                return NormalBinaryOperator.RightShift;
            case ts.SyntaxKind.GreaterThanGreaterThanGreaterThanEqualsToken:
                return NormalBinaryOperator.UnsignedRightShift;
            case ts.SyntaxKind.AmpersandEqualsToken:
                return NormalBinaryOperator.BitwiseAnd;
            case ts.SyntaxKind.BarEqualsToken:
                return NormalBinaryOperator.BitwiseOr;
            case ts.SyntaxKind.CaretEqualsToken:
                return NormalBinaryOperator.BitwiseXor;
            case ts.SyntaxKind.AmpersandAmpersandEqualsToken:
                return NormalBinaryOperator.LogicalAnd;
            case ts.SyntaxKind.BarBarEqualsToken:
                return NormalBinaryOperator.LogicalOr;
            default:
        }
        return null;
    }

    public conditionToValueAndStmts(condition: ts.Expression): ValueAndStmts {
        const stmts: Stmt[] = [];
        const result = this.conditionToValueAndStmtsInto(condition, stmts);
        return {
            value: result.value,
            valueOriginalPositions: result.positions,
            stmts,
        };
    }

    public conditionToValueAndStmtsInto(condition: ts.Expression, out: Stmt[]): ValueInfo {
        let { value: conditionValue, positions: conditionPositions } = this.tsNodeToValueAndStmtsInto(condition, out);
        let conditionExpr: ArkConditionExpr;
        if (conditionValue instanceof AbstractBinopExpr && this.isRelationalOperator(conditionValue.getOperator())) {
            const operator = conditionValue.getOperator() as RelationalBinaryOperator;
            conditionExpr = new ArkConditionExpr(conditionValue.getOp1(), conditionValue.getOp2(), operator);
        } else {
            if (IRUtils.moreThanOneAddress(conditionValue)) {
                ({ value: conditionValue, positions: conditionPositions } =
                    this.arkIRTransformer.generateAssignStmtForValueInto(conditionValue, conditionPositions, out));
            }
            conditionExpr = new ArkConditionExpr(conditionValue, ValueUtil.getOrCreateNumberConst(0), RelationalBinaryOperator.InEquality);
            conditionPositions = [conditionPositions[0], ...conditionPositions, FullPosition.DEFAULT];
        }
        return {
            value: conditionExpr,
            positions: conditionPositions,
        };
    }

    private literalNodeToValueAndStmtsInto(literalNode: ts.Node, out: Stmt[]): ValueInfo | null {
        const syntaxKind = literalNode.kind;
        let constant: Constant | null = null;
        switch (syntaxKind) {
            case ts.SyntaxKind.NumericLiteral:
                constant = ValueUtil.getOrCreateNumberConst(cloneText((literalNode as ts.NumericLiteral).getText(this.sourceFile)));
                break;
            case ts.SyntaxKind.BigIntLiteral:
                constant = ValueUtil.createBigIntConst(BigInt(cloneText((literalNode as ts.BigIntLiteral).text).slice(0, -1)));
                break;
            case ts.SyntaxKind.StringLiteral:
                constant = ValueUtil.createStringConst(cloneText((literalNode as ts.StringLiteral).text));
                break;
            case ts.SyntaxKind.RegularExpressionLiteral:
                constant = new Constant(cloneText((literalNode as ts.RegularExpressionLiteral).text), Builtin.REGEXP_CLASS_TYPE_ID);
                break;
            case ts.SyntaxKind.NoSubstitutionTemplateLiteral:
                constant = ValueUtil.createStringConst(cloneText((literalNode as ts.NoSubstitutionTemplateLiteral).text));
                break;
            case ts.SyntaxKind.NullKeyword:
                constant = ValueUtil.getNullConstant();
                break;
            case ts.SyntaxKind.UndefinedKeyword:
                constant = ValueUtil.getUndefinedConst();
                break;
            case ts.SyntaxKind.TrueKeyword:
                constant = ValueUtil.getBooleanConstant(true);
                break;
            case ts.SyntaxKind.FalseKeyword:
                constant = ValueUtil.getBooleanConstant(false);
                break;
            default:
                logger.warn(`ast node's syntaxKind is ${ts.SyntaxKind[literalNode.kind]}, not literalNode`);
        }

        if (constant === null) {
            return null;
        }
        return {
            value: constant,
            positions: [FullPosition.buildFromNode(literalNode, this.sourceFile)],
        };
    }

    protected getOrCreateLocal(localName: string, localTypeID: number = UnknownType.getInstanceID()): Local {
        let local = this.locals.get(localName);
        if (local !== undefined) {
            return local;
        }
        local = this.addNewLocal(localName, localTypeID);
        this.addNewGlobal(localName);
        return local;
    }

    public generateTempLocal(localTypeID: number = UnknownType.getInstanceID()): Local {
        const tempLocalName = TEMP_LOCAL_PREFIX + this.tempLocalNo;
        this.tempLocalNo++;
        const tempLocal: Local = new Local(tempLocalName, localTypeID);
        this.locals.set(tempLocalName, tempLocal);
        return tempLocal;
    }

    protected isRelationalOperator(operator: BinaryOperator): boolean {
        return (
            operator === RelationalBinaryOperator.LessThan ||
            operator === RelationalBinaryOperator.LessThanOrEqual ||
            operator === RelationalBinaryOperator.GreaterThan ||
            operator === RelationalBinaryOperator.GreaterThanOrEqual ||
            operator === RelationalBinaryOperator.Equality ||
            operator === RelationalBinaryOperator.InEquality ||
            operator === RelationalBinaryOperator.StrictEquality ||
            operator === RelationalBinaryOperator.StrictInequality
        );
    }

    private isLiteralNode(node: ts.Node): boolean {
        if (
            ts.isStringLiteral(node) ||
            ts.isNumericLiteral(node) ||
            ts.isBigIntLiteral(node) ||
            ts.isRegularExpressionLiteral(node) ||
            ts.isNoSubstitutionTemplateLiteral(node) ||
            node.kind === ts.SyntaxKind.NullKeyword ||
            node.kind === ts.SyntaxKind.TrueKeyword ||
            node.kind === ts.SyntaxKind.FalseKeyword ||
            node.kind === ts.SyntaxKind.UndefinedKeyword
        ) {
            return true;
        }
        return false;
    }

    public resolveTypeNode(type: ts.TypeNode, genericContext?: Map<string, number>): number {
        const kind = type.kind;
        switch (kind) {
            case ts.SyntaxKind.BooleanKeyword:
                return BooleanType.getInstanceID();
            case ts.SyntaxKind.NumberKeyword:
                return NumberType.getInstanceID();
            case ts.SyntaxKind.StringKeyword:
                return StringType.getInstanceID();
            case ts.SyntaxKind.UndefinedKeyword:
                return UndefinedType.getInstanceID();
            case ts.SyntaxKind.AnyKeyword:
                return AnyType.getInstanceID();
            case ts.SyntaxKind.VoidKeyword:
                return VoidType.getInstanceID();
            case ts.SyntaxKind.NeverKeyword:
                return NeverType.getInstanceID();
            case ts.SyntaxKind.BigIntKeyword:
                return BigIntType.getInstanceID();
            case ts.SyntaxKind.TypeReference:
                return this.resolveTypeReferenceNode(type as ts.TypeReferenceNode, genericContext);
            case ts.SyntaxKind.ArrayType:
                return ArrayType.getOrCreate(this.resolveTypeNode((type as ts.ArrayTypeNode).elementType, genericContext), 1);
            case ts.SyntaxKind.UnionType: {
                const mayTypeIDs: number[] = [];
                (type as ts.UnionTypeNode).types.forEach(t => mayTypeIDs.push(this.resolveTypeNode(t, genericContext)));
                return UnionType.getOrCreate(mayTypeIDs);
            }
            case ts.SyntaxKind.IntersectionType: {
                const intersectionTypeIDs: number[] = [];
                (type as ts.IntersectionTypeNode).types.forEach(t => intersectionTypeIDs.push(this.resolveTypeNode(t, genericContext)));
                return IntersectionType.getOrCreate(intersectionTypeIDs);
            }
            case ts.SyntaxKind.TupleType: {
                const typeIDs: number[] = [];
                (type as ts.TupleTypeNode).elements.forEach(element => typeIDs.push(this.resolveTypeNode(element, genericContext)));
                return TupleType.getOrCreate(typeIDs);
            }
            case ts.SyntaxKind.NamedTupleMember:
                return this.resolveTypeNode((type as ts.NamedTupleMember).type, genericContext);
            case ts.SyntaxKind.LiteralType:
                return ArkValueTransformer.resolveLiteralTypeNode(type as ts.LiteralTypeNode, this.sourceFile);
            case ts.SyntaxKind.TemplateLiteralType:
                return this.resolveTemplateLiteralTypeNode(type as ts.TemplateLiteralTypeNode);
            case ts.SyntaxKind.TypeLiteral:
                return this.resolveTypeLiteralNode(type as ts.TypeLiteralNode, genericContext);
            case ts.SyntaxKind.FunctionType:
                return this.resolveFunctionTypeNode(type as ts.FunctionTypeNode);
            case ts.SyntaxKind.ImportType:
                return UnknownType.getInstanceID();
            case ts.SyntaxKind.TypeQuery:
                return this.resolveTypeQueryNode(type as ts.TypeQueryNode);
            case ts.SyntaxKind.ParenthesizedType:
                return this.resolveTypeNode((type as ts.ParenthesizedTypeNode).type, genericContext);
            case ts.SyntaxKind.TypeOperator:
                return this.resolveTypeOperatorNode(type as ts.TypeOperatorNode);
            default:
                return UnknownType.getInstanceID();
        }
    }

    private resolveTypeQueryNode(typeQueryNode: ts.TypeQueryNode): number {
        const genericTypes: number[] = [];
        if (typeQueryNode.typeArguments) {
            for (const typeArgument of typeQueryNode.typeArguments) {
                genericTypes.push(this.resolveTypeNode(typeArgument));
            }
        }

        const exprNameNode = typeQueryNode.exprName;
        let opValue: Value;
        if (ts.isQualifiedName(exprNameNode)) {
            if (cloneText(exprNameNode.left.getText(this.sourceFile)) === THIS_NAME) {
                const fieldName = cloneText(exprNameNode.right.getText(this.sourceFile));
                const fieldSignature =
                    this.declaringClass.getFieldWithName(fieldName)?.getSignature() ?? ArkSignatureBuilder.buildFieldSignatureFromFieldName(fieldName);
                const baseLocal = this.locals.get(THIS_NAME) ?? new Local(THIS_NAME, ClassType.getOrCreate(this.declaringClass.getSignature(), genericTypes));
                opValue = new ArkInstanceFieldRef(baseLocal, fieldSignature);
            } else {
                const exprName = cloneText(exprNameNode.getText(this.sourceFile));
                opValue = new Local(exprName, UnknownType.getInstanceID());
            }
        } else {
            const exprName = cloneText(exprNameNode.escapedText.toString());
            opValue = this.locals.get(exprName) ?? this.globals?.get(exprName) ?? new Local(exprName, UnknownType.getInstanceID());
        }

        const declaringKey = this.declaringMethod.getSignature().getHashCode();
        return TypeQueryExpr.getOrCreate(opValue, declaringKey, genericTypes);
    }

    private resolveTypeOperatorNode(typeOperatorNode: ts.TypeOperatorNode): number {
        const typeID = this.resolveTypeNode(typeOperatorNode.type);

        switch (typeOperatorNode.operator) {
            case ts.SyntaxKind.ReadonlyKeyword: {
                const type = resolveChild(typeID);
                if (type instanceof ArrayType) {
                    return ArrayType.getOrCreate(type.getBaseTypeID(), type.getDimension(), true);
                }
                if (type instanceof TupleType) {
                    return TupleType.getOrCreate(type.getTypeIDs(), true);
                }
                return typeID;
            }
            case ts.SyntaxKind.KeyOfKeyword: {
                return KeyofTypeExpr.getOrCreate(typeID);
            }
            case ts.SyntaxKind.UniqueKeyword: {
                return UnknownType.getInstanceID();
            }
            default:
                return UnknownType.getInstanceID();
        }
    }

    public static resolveLiteralTypeNode(literalTypeNode: ts.LiteralTypeNode, sourceFile: ts.SourceFile): number {
        const literal = literalTypeNode.literal;
        const kind = literal.kind;
        switch (kind) {
            case ts.SyntaxKind.NullKeyword:
                return NullType.getInstanceID();
            case ts.SyntaxKind.TrueKeyword:
                return LiteralType.TRUEID;
            case ts.SyntaxKind.FalseKeyword:
                return LiteralType.FALSEID;
            case ts.SyntaxKind.NumericLiteral:
                return LiteralType.getOrCreate(parseFloat(cloneText((literal as ts.NumericLiteral).text)));
            case ts.SyntaxKind.PrefixUnaryExpression:
                return LiteralType.getOrCreate(parseFloat(cloneText(literal.getText(sourceFile))));
            default:
        }
        return LiteralType.getOrCreate(cloneText(literal.getText(sourceFile)));
    }

    private resolveTemplateLiteralTypeNode(templateLiteralTypeNode: ts.TemplateLiteralTypeNode): number {
        let stringLiterals: string[] = [''];
        const headString = cloneText(templateLiteralTypeNode.head.rawText || '');
        let newStringLiterals: string[] = [];
        for (const stringLiteral of stringLiterals) {
            newStringLiterals.push(stringLiteral + headString);
        }
        stringLiterals = newStringLiterals;
        newStringLiterals = [];

        for (const templateSpan of templateLiteralTypeNode.templateSpans) {
            const templateTypeID = this.resolveTypeNode(templateSpan.type);
            const templateType = resolveChild(templateTypeID);
            const unfoldTemplateTypes: Type[] = [];
            if (templateType instanceof UnionType) {
                unfoldTemplateTypes.push(...templateType.getTypes());
            } else {
                unfoldTemplateTypes.push(templateType);
            }
            const unfoldTemplateTypeStrs: string[] = [];
            for (const unfoldTemplateType of unfoldTemplateTypes) {
                unfoldTemplateTypeStrs.push(
                    unfoldTemplateType instanceof AliasType ? unfoldTemplateType.getOriginalType().toString() : unfoldTemplateType.toString()
                );
            }

            const templateSpanString = cloneText(templateSpan.literal.rawText || '');
            for (const stringLiteral of stringLiterals) {
                for (const unfoldTemplateTypeStr of unfoldTemplateTypeStrs) {
                    newStringLiterals.push(stringLiteral + unfoldTemplateTypeStr + templateSpanString);
                }
            }
            stringLiterals = newStringLiterals;
            newStringLiterals = [];
        }

        const templateTypeIDs: number[] = [];
        for (const stringLiteral of stringLiterals) {
            templateTypeIDs.push(LiteralType.getOrCreate(stringLiteral));
        }
        if (templateTypeIDs.length > 0) {
            return UnionType.getOrCreate(templateTypeIDs);
        }
        return templateTypeIDs[0];
    }

    private resolveTypeReferenceNode(typeReferenceNode: ts.TypeReferenceNode, genericContext?: Map<string, number>): number {
        const typeReferenceFullName = ts.isIdentifier(typeReferenceNode.typeName) ? cloneText(typeReferenceNode.typeName.text) :
            cloneText(typeReferenceNode.typeName.getText(this.sourceFile));
        if (typeReferenceFullName === Builtin.OBJECT) {
            return Builtin.OBJECT_CLASS_TYPE_ID;
        }
        if (genericContext !== undefined) {
            const genericID = genericContext.get(typeReferenceFullName);
            if (genericID !== undefined) {
                return genericID;
            }
        }
        const aliasTypeAndStmt = this.aliasTypeMap.get(typeReferenceFullName);

        let genericTypeIDs: number[] | undefined;
        if (typeReferenceNode.typeArguments) {
            genericTypeIDs = [];
            for (const typeArgument of typeReferenceNode.typeArguments) {
                genericTypeIDs.push(this.resolveTypeNode(typeArgument, genericContext));
            }
        }

        if (!aliasTypeAndStmt) {
            const local = this.locals.get(typeReferenceFullName);
            if (local !== undefined) {
                return local.getTypeID();
            }
            return UnclearReferenceType.getOrCreate(typeReferenceFullName, genericTypeIDs);
        } else {
            if (genericTypeIDs !== undefined && genericTypeIDs.length > 0) {
                const oldAlias = aliasTypeAndStmt[0];
                return AliasType.getOrCreate(
                    oldAlias.getName(),
                    internChild(
                        TypeInference.replaceTypeWithReal(
                            oldAlias.getOriginalType(),
                            genericTypeIDs.map(t => resolveChild(t))
                        )
                    ),
                    oldAlias.getSignature(),
                    oldAlias.getGenericTypeIDs(),
                    genericTypeIDs
                );
            }
            return internChild(aliasTypeAndStmt[0]);
        }
    }

    private resolveTypeLiteralNode(typeLiteralNode: ts.TypeLiteralNode, genericContext?: Map<string, number>): number {
        const declaringNamespace = this.declaringNamespace;
        const anonymousClass = new ArkClass(this.declaringFile.getFileSigID(), declaringNamespace?.getNamespaceSigID());
        if (declaringNamespace) {
            buildNormalArkClassFromArkNamespace(typeLiteralNode, anonymousClass, this.sourceFile);
            declaringNamespace.addArkClass(anonymousClass);
        } else {
            buildNormalArkClassFromArkFile(typeLiteralNode, this.declaringFile, anonymousClass, this.sourceFile);
        }
        if (genericContext !== undefined && genericContext.size > 0) {
            return ClassType.getOrCreate(anonymousClass.getSignature(), [...genericContext.values()]);
        }
        return ClassType.getOrCreate(anonymousClass.getSignature());
    }

    private resolveFunctionTypeNode(functionTypeNode: ts.FunctionTypeNode): number {
        const anonymousMethod = new ArkMethod(this.declaringClass.getClassSigID());
        buildArkMethodFromArkClass(functionTypeNode, this.declaringClass, anonymousMethod, this.sourceFile);
        return anonymousMethod.getSignature().getFunctionTypeID();
    }

    public static isCompoundAssignmentOperator(operator: ts.SyntaxKind): boolean {
        const compoundAssignmentOperators = [
            ts.SyntaxKind.PlusEqualsToken,
            ts.SyntaxKind.MinusEqualsToken,
            ts.SyntaxKind.AsteriskAsteriskEqualsToken,
            ts.SyntaxKind.AsteriskEqualsToken,
            ts.SyntaxKind.SlashEqualsToken,
            ts.SyntaxKind.PercentEqualsToken,
            ts.SyntaxKind.AmpersandEqualsToken,
            ts.SyntaxKind.BarEqualsToken,
            ts.SyntaxKind.CaretEqualsToken,
            ts.SyntaxKind.LessThanLessThanEqualsToken,
            ts.SyntaxKind.GreaterThanGreaterThanGreaterThanEqualsToken,
            ts.SyntaxKind.GreaterThanGreaterThanEqualsToken,
            ts.SyntaxKind.BarBarEqualsToken,
            ts.SyntaxKind.AmpersandAmpersandEqualsToken,
            ts.SyntaxKind.QuestionQuestionEqualsToken,
        ];
        return compoundAssignmentOperators.includes(operator);
    }
}
