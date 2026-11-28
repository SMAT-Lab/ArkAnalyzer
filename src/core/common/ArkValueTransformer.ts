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
import { Local } from '../base/Local';
import { FullPosition } from '../base/Position';
import { ArkAliasTypeDefineStmt, ArkAssignStmt, ArkIfStmt, ArkInvokeStmt, Stmt } from '../base/Stmt';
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
import { ArkIRTransformer, DummyStmt, ValueAndStmts } from './ArkIRTransformer';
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
    protected globals?: Map<string, GlobalRef>;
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

    public getGlobals(): Map<string, GlobalRef> | null {
        return this.globals ?? null;
    }

    protected addNewGlobal(name: string, ref?: Value): GlobalRef {
        let globalRef = new GlobalRef(name, ref);
        this.globals = this.globals ?? new Map();
        this.globals.set(name, globalRef);
        return globalRef;
    }

    public tsNodeToValueAndStmts(node: ts.Node): ValueAndStmts {
        if (ts.isBinaryExpression(node)) {
            return this.binaryExpressionToValueAndStmts(node);
        } else if (ts.isCallExpression(node)) {
            return this.callExpressionToValueAndStmts(node);
        } else if (ts.isVariableDeclarationList(node)) {
            return this.variableDeclarationListToValueAndStmts(node);
        } else if (ts.isIdentifier(node)) {
            return this.identifierToValueAndStmts(node);
        } else if (ts.isPropertyAccessExpression(node)) {
            return this.propertyAccessExpressionToValue(node);
        } else if (ts.isPrefixUnaryExpression(node)) {
            return this.prefixUnaryExpressionToValueAndStmts(node);
        } else if (ts.isPostfixUnaryExpression(node)) {
            return this.postfixUnaryExpressionToValueAndStmts(node);
        } else if (ts.isTemplateExpression(node)) {
            return this.templateExpressionToValueAndStmts(node);
        } else if (ts.isTaggedTemplateExpression(node)) {
            return this.taggedTemplateExpressionToValueAndStmts(node);
        } else if (ts.isAwaitExpression(node)) {
            return this.awaitExpressionToValueAndStmts(node);
        } else if (ts.isYieldExpression(node)) {
            return this.yieldExpressionToValueAndStmts(node);
        } else if (ts.isDeleteExpression(node)) {
            return this.deleteExpressionToValueAndStmts(node);
        } else if (ts.isVoidExpression(node)) {
            return this.voidExpressionToValueAndStmts(node);
        } else if (ts.isElementAccessExpression(node)) {
            return this.elementAccessExpressionToValueAndStmts(node);
        } else if (ts.isNewExpression(node)) {
            return this.newExpressionToValueAndStmts(node);
        } else if (ts.isParenthesizedExpression(node)) {
            return this.parenthesizedExpressionToValueAndStmts(node);
        } else if (ts.isAsExpression(node)) {
            return this.asExpressionToValueAndStmts(node);
        } else if (ts.isNonNullExpression(node)) {
            return this.nonNullExpressionToValueAndStmts(node);
        } else if (ts.isTypeAssertionExpression(node)) {
            return this.typeAssertionToValueAndStmts(node);
        } else if (ts.isTypeOfExpression(node)) {
            return this.typeOfExpressionToValueAndStmts(node);
        } else if (ts.isArrayLiteralExpression(node)) {
            return this.arrayLiteralExpressionToValueAndStmts(node);
        } else if (this.isLiteralNode(node)) {
            return this.literalNodeToValueAndStmts(node) as ValueAndStmts;
        } else if (ts.isArrowFunction(node) || ts.isFunctionExpression(node)) {
            return this.callableNodeToValueAndStmts(node);
        } else if (ts.isClassExpression(node)) {
            return this.classExpressionToValueAndStmts(node);
        } else if (ts.isEtsComponentExpression(node)) {
            return this.etsComponentExpressionToValueAndStmts(node);
        } else if (ts.isObjectLiteralExpression(node)) {
            return this.objectLiteralExpresionToValueAndStmts(node);
        } else if (node.kind === ts.SyntaxKind.ThisKeyword) {
            return this.thisExpressionToValueAndStmts(node as ts.ThisExpression);
        } else if (node.kind === ts.SyntaxKind.SuperKeyword) {
            return this.superExpressionToValueAndStmts(node as ts.SuperExpression);
        } else if (ts.isConditionalExpression(node)) {
            return this.conditionalExpressionToValueAndStmts(node);
        } else if (ts.isSpreadElement(node)) {
            return this.tsNodeToValueAndStmts(node.expression);
        }

        return {
            value: new Local(cloneText(node.getText(this.sourceFile))),
            valueOriginalPositions: [FullPosition.buildFromNode(node, this.sourceFile)],
            stmts: [],
        };
    }

    private tsNodeToSingleAddressValueAndStmts(node: ts.Node): ValueAndStmts {
        const result = this.tsNodeToValueAndStmts(node);
        const processed = this.arkIRTransformer.handleExpressionValueWithTempVarIfNeeded(result.value, result.valueOriginalPositions, result.stmts);
        result.value = processed.value;
        result.valueOriginalPositions = processed.positions;
        return result;
    }

    private thisExpressionToValueAndStmts(thisExpression: ts.ThisExpression): ValueAndStmts {
        return {
            value: this.getThisLocal(),
            valueOriginalPositions: [FullPosition.buildFromNode(thisExpression, this.sourceFile)],
            stmts: [],
        };
    }

    private superExpressionToValueAndStmts(superExpression: ts.SuperExpression): ValueAndStmts {
        return {
            value: this.getOrCreateLocal(SUPER_NAME),
            valueOriginalPositions: [FullPosition.buildFromNode(superExpression, this.sourceFile)],
            stmts: [],
        };
    }

    private conditionalExpressionToValueAndStmts(conditionalExpression: ts.ConditionalExpression): ValueAndStmts {
        if (ModelUtils.isArkUIBuilderMethod(this.declaringMethod)) {
            return this.builderConditionalExpressionToValueAndStmts(conditionalExpression);
        }

        const stmts: Stmt[] = [];
        const currConditionalOperatorIndex = this.conditionalOperatorNo++;
        const {
            value: conditionValue,
            valueOriginalPositions: conditionPositions,
            stmts: conditionStmts,
        } = this.conditionToValueAndStmts(conditionalExpression.condition);
        conditionStmts.forEach(stmt => stmts.push(stmt));
        const ifStmt = new ArkIfStmt(conditionValue as ArkConditionExpr);
        ifStmt.setOperandOriginalPositions(conditionPositions);
        stmts.push(ifStmt);

        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT + currConditionalOperatorIndex));
        const {
            value: whenTrueValue,
            valueOriginalPositions: whenTruePositions,
            stmts: whenTrueStmts,
        } = this.tsNodeToValueAndStmts(conditionalExpression.whenTrue);
        whenTrueStmts.forEach(stmt => stmts.push(stmt));
        const resultLocal = this.generateTempLocal();
        const assignStmtWhenTrue = new ArkAssignStmt(resultLocal, whenTrueValue);
        const resultLocalPosition: FullPosition[] = [whenTruePositions[0]];
        assignStmtWhenTrue.setOperandOriginalPositions([...resultLocalPosition, ...whenTruePositions]);
        stmts.push(assignStmtWhenTrue);

        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT + currConditionalOperatorIndex));
        const {
            value: whenFalseValue,
            valueOriginalPositions: whenFalsePositions,
            stmts: whenFalseStmts,
        } = this.tsNodeToValueAndStmts(conditionalExpression.whenFalse);
        whenFalseStmts.forEach(stmt => stmts.push(stmt));
        const assignStmt = new ArkAssignStmt(resultLocal, whenFalseValue);
        assignStmt.setOperandOriginalPositions([...resultLocalPosition, ...whenFalsePositions]);
        stmts.push(assignStmt);
        stmts.push(new DummyStmt(ArkIRTransformer.DUMMY_CONDITIONAL_OPERATOR_END_STMT + currConditionalOperatorIndex));
        return {
            value: resultLocal,
            valueOriginalPositions: resultLocalPosition,
            stmts: stmts,
        };
    }

    /**
     * In ArkUI builder methods, lower `a ? b : c` like statement if:
     * If.create / If.branch(0) / true / If.branch(1) / false / If.pop, still yielding a result local.
     * Stays linear (no CFG diamond); ViewTree reads the If.create protocol.
     */
    private builderConditionalExpressionToValueAndStmts(conditionalExpression: ts.ConditionalExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        const {
            value: conditionExpr,
            valueOriginalPositions: conditionExprPositions,
            stmts: conditionStmts,
        } = this.conditionToValueAndStmts(conditionalExpression.condition);
        conditionStmts.forEach(stmt => stmts.push(stmt));
        const {
            value: conditionLocal,
            valueOriginalPositions: conditionLocalPositions,
            stmts: assignConditionStmts,
        } = this.arkIRTransformer.generateAssignStmtForValue(conditionExpr, conditionExprPositions);
        assignConditionStmts.forEach(stmt => stmts.push(stmt));
        const { stmts: createStmts } = this.generateComponentCreationStmts(
            COMPONENT_IF,
            [conditionLocal],
            conditionLocalPositions[0],
            conditionLocalPositions
        );
        createStmts.forEach(stmt => stmts.push(stmt));
        stmts.push(this.generateBuilderIfBranch(0, conditionLocalPositions[0]));
        const {
            value: whenTrueValue,
            valueOriginalPositions: whenTruePositions,
            stmts: whenTrueStmts,
        } = this.tsNodeToValueAndStmts(conditionalExpression.whenTrue);
        whenTrueStmts.forEach(stmt => stmts.push(stmt));
        const resultLocal = this.generateTempLocal();
        const resultLocalPosition: FullPosition[] = [whenTruePositions[0]];
        const assignStmtWhenTrue = new ArkAssignStmt(resultLocal, whenTrueValue);
        assignStmtWhenTrue.setOperandOriginalPositions([...resultLocalPosition, ...whenTruePositions]);
        stmts.push(assignStmtWhenTrue);
        stmts.push(this.generateBuilderIfBranch(1, FullPosition.buildFromNode(conditionalExpression.whenFalse, this.sourceFile)));
        const {
            value: whenFalseValue,
            valueOriginalPositions: whenFalsePositions,
            stmts: whenFalseStmts,
        } = this.tsNodeToValueAndStmts(conditionalExpression.whenFalse);
        whenFalseStmts.forEach(stmt => stmts.push(stmt));
        const assignStmtWhenFalse = new ArkAssignStmt(resultLocal, whenFalseValue);
        assignStmtWhenFalse.setOperandOriginalPositions([...resultLocalPosition, ...whenFalsePositions]);
        stmts.push(assignStmtWhenFalse);
        stmts.push(this.generateComponentPopStmts(COMPONENT_IF));
        return {
            value: resultLocal,
            valueOriginalPositions: resultLocalPosition,
            stmts: stmts,
        };
    }

    private objectLiteralExpresionToValueAndStmts(objectLiteralExpression: ts.ObjectLiteralExpression): ValueAndStmts {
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
        const stmts: Stmt[] = [];
        const anonymousClassSignature = anonymousClass.getSignature();
        const anonymousClassTypeID = ClassType.getOrCreate(anonymousClassSignature);
        const newExpr = new ArkNewExpr(anonymousClassTypeID);
        const {
            value: newExprLocal,
            valueOriginalPositions: newExprLocalPositions,
            stmts: newExprStmts,
        } = this.arkIRTransformer.generateAssignStmtForValue(newExpr, [objectLiteralExpressionPosition]);
        newExprStmts.forEach(stmt => stmts.push(stmt));

        const constructorMethodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(CONSTRUCTOR_NAME);
        // Prefer the real (just-built) default constructor signature so the invoke expr's
        // route hits the formal space directly; the fallback is an unclear (%unk) stub —
        // never a clear unregistered shape (that would hit the clear+miss error route).
        const realConstructor = anonymousClass.getMethodWithName(CONSTRUCTOR_NAME);
        const constructorMethodSignature = realConstructor?.getSignature() ?? new MethodSignature(0, constructorMethodSubSignature);
        const constructorInvokeExpr = new ArkInstanceInvokeExpr(newExprLocal as Local, constructorMethodSignature, []);

        const assignStmt = new ArkAssignStmt(newExprLocal, constructorInvokeExpr);
        const assignStmtPositions = [newExprLocalPositions[0], newExprLocalPositions[0], ...newExprLocalPositions];
        assignStmt.setOperandOriginalPositions(assignStmtPositions);
        stmts.push(assignStmt);

        this.appendObjectLiteralPropertyInitStmts(objectLiteralExpression, anonymousClass, newExprLocal as Local, stmts);
        return { value: newExprLocal, valueOriginalPositions: assignStmtPositions, stmts: stmts };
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
        const fieldAssignStmt = new ArkAssignStmt(fieldRef, initValue);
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
        const fieldOriginPosition = field.getOriginFullPosition();
        for (const initStmt of fieldInitStmts) {
            if (!initStmt.getOriginFullPosition()) {
                initStmt.setOriginFullPosition(fieldOriginPosition);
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
        const stmts: Stmt[] = [...currStmts];
        const componentExpressionPosition = FullPosition.buildFromNode(componentExpression, this.sourceFile);
        const {
            value: componentValue,
            valueOriginalPositions: componentPositions,
            stmts: componentStmts,
        } = this.generateComponentCreationStmts(componentName, args, componentExpressionPosition, argPositionsAllFlat);
        componentStmts.forEach(stmt => stmts.push(stmt));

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
        const stmts: Stmt[] = [...currStmts];
        const componentExpressionPosition = FullPosition.buildFromNode(componentExpression, this.sourceFile);
        const classSignature = ArkSignatureBuilder.buildClassSignatureFromClassName(componentName);
        const classTypeID = ClassType.getOrCreate(classSignature);
        const newExpr = new ArkNewExpr(classTypeID);
        const {
            value: newExprLocal,
            valueOriginalPositions: newExprPositions,
            stmts: newExprStmts,
        } = this.arkIRTransformer.generateAssignStmtForValue(newExpr, [componentExpressionPosition]);
        newExprStmts.forEach(stmt => stmts.push(stmt));
        const constructorMethodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(CONSTRUCTOR_NAME);
        // Object path: a stub class signature (unclear) is routed to the temp canonicalizer
        // inside the constructor — no formal interning without a model.
        const constructorMethodSignature = new MethodSignature(classSignature, constructorMethodSubSignature);
        const instanceInvokeExpr = new ArkInstanceInvokeExpr(newExprLocal as Local, constructorMethodSignature, args);
        const assignStmt = new ArkAssignStmt(newExprLocal, instanceInvokeExpr);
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
        const {
            value: componentValue,
            valueOriginalPositions: componentPositions,
            stmts: componentStmts,
        } = this.generateComponentCreationStmts(COMPONENT_CUSTOMVIEW, createViewArgs, componentExpressionPosition, createViewArgPositionsAll.flat());
        componentStmts.forEach(stmt => stmts.push(stmt));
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
        // 组件 create stub 签名 per-(name, method) 缓存。
        const createMethodSignature = ModelUtils.getOrCreateComponentMethodSig(componentName, COMPONENT_CREATE_FUNCTION);
        const createInvokeExpr = new ArkStaticInvokeExpr(createMethodSignature, createArgs);
        const createInvokeExprPositions = [componentExpressionPosition, ...createArgsPositionsAllFlat];
        const {
            value: componentValue,
            valueOriginalPositions: componentPositions,
            stmts: componentStmts,
        } = this.arkIRTransformer.generateAssignStmtForValue(createInvokeExpr, createInvokeExprPositions);
        return {
            value: componentValue,
            valueOriginalPositions: componentPositions,
            stmts: componentStmts,
        };
    }

    /** @internal Emit an If.branch invocation for the given branch index. */
    public generateBuilderIfBranch(index: number, position: FullPosition = FullPosition.DEFAULT): Stmt {
        // If.branch stub per-key 缓存
        const branchMethodSignature = ModelUtils.getOrCreateComponentMethodSig(COMPONENT_IF, COMPONENT_BRANCH_FUNCTION);
        const branchInvokeExpr = new ArkStaticInvokeExpr(branchMethodSignature, [ValueUtil.getOrCreateNumberConst(index)]);
        const branchInvokeStmt = new ArkInvokeStmt(branchInvokeExpr);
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
        const popInvokeStmt = new ArkInvokeStmt(popInvokeExpr);
        if (componentExpressionPosition) {
            popInvokeStmt.setOperandOriginalPositions([componentExpressionPosition]);
        }
        return popInvokeStmt;
    }

    private etsComponentExpressionToValueAndStmts(etsComponentExpression: ts.EtsComponentExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        const componentName = cloneText((etsComponentExpression.expression as ts.Identifier).text);
        const { argValues: argValues, argPositions: argPositions } = this.parseArguments(stmts, etsComponentExpression.arguments);
        if (isEtsSystemComponent(componentName)) {
            return this.generateSystemComponentStmt(componentName, argValues, argPositions, etsComponentExpression, stmts);
        }
        return this.generateCustomViewStmt(componentName, argValues, argPositions, etsComponentExpression, stmts);
    }

    private classExpressionToValueAndStmts(classExpression: ts.ClassExpression): ValueAndStmts {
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
            valueOriginalPositions: [FullPosition.buildFromNode(classExpression, this.sourceFile)],
            stmts: [],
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
            let placeholderStmts: Stmt[] = [];

            if (!(placeholderValue instanceof Local)) {
                ({
                    value: placeholderValue,
                    valueOriginalPositions: placeholderPosition,
                    stmts: placeholderStmts,
                } = this.arkIRTransformer.generateAssignStmtForValue(placeholderValue, placeholderPosition));
            }

            placeholderStmts.forEach(stmt => newStmts.push(stmt));
            const toStringExpr = new ArkInstanceInvokeExpr(placeholderValue as Local, Builtin.TO_STRING_METHOD_SIGNATURE, []);
            const toStringExprPosition: FullPosition[] = [placeholderPosition[0], placeholderPosition[0]];
            const {
                value: placeholderStringLocal,
                valueOriginalPositions: placeholderStringPositions,
                stmts: toStringStmts,
            } = this.arkIRTransformer.generateAssignStmtForValue(toStringExpr, toStringExprPosition);
            placeholderStringLocals.push(placeholderStringLocal as Local);
            placeholderStringLocalPositions.push(placeholderStringPositions[0]);
            toStringStmts.forEach(stmt => newStmts.push(stmt));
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
            const {
                value: combinationValue,
                valueOriginalPositions: combinationValuePositions,
                stmts: combinationStmts,
            } = this.arkIRTransformer.generateAssignStmtForValue(normalBinopExpr, normalBinopExprPositions);
            combinationStmts.forEach(stmt => finalStmts.push(stmt));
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
            let { value: exprValue, valueOriginalPositions: exprPositions, stmts: exprStmts } = this.tsNodeToValueAndStmts(templateSpan.expression);
            exprStmts.forEach(stmt => stmts.push(stmt));
            if (IRUtils.moreThanOneAddress(exprValue)) {
                ({
                    value: exprValue,
                    valueOriginalPositions: exprPositions,
                    stmts: exprStmts,
                } = this.arkIRTransformer.generateAssignStmtForValue(exprValue, exprPositions));
                exprStmts.forEach(stmt => stmts.push(stmt));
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
        let identifierValue: Value;
        let identifierPositions = [FullPosition.buildFromNode(identifier, this.sourceFile)];
        if (identifier.text === UNDEFINED_KEYWORD) {
            identifierValue = ValueUtil.getUndefinedConst();
        } else {
            if (variableDefFlag) {
                identifierValue = this.addNewLocal(cloneText(identifier.text));
            } else {
                identifierValue = this.getOrCreateLocal(cloneText(identifier.text));
            }
        }
        return {
            value: identifierValue,
            valueOriginalPositions: identifierPositions,
            stmts: [],
        };
    }

    private propertyAccessExpressionToValue(propertyAccessExpression: ts.PropertyAccessExpression): ValueAndStmts {
        const inner = this.tsNodeToValueAndStmts(propertyAccessExpression.expression);
        const stmts: Stmt[] = inner.stmts;
        let value = inner.value;
        let positions = inner.valueOriginalPositions;
        if (IRUtils.moreThanOneAddress(value)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(value, positions, stmts);
            value = temp.value;
            positions = temp.positions;
        }
        if (!(value instanceof Local)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(value, positions, stmts);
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
            return { value: fieldRef, valueOriginalPositions: fieldRefPositions, stmts: stmts };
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

        return { value: fieldRef, valueOriginalPositions: fieldRefPositions, stmts: stmts };
    }

    private elementAccessExpressionToValueAndStmts(elementAccessExpression: ts.ElementAccessExpression): ValueAndStmts {
        const baseResult = this.tsNodeToValueAndStmts(elementAccessExpression.expression);
        const stmts: Stmt[] = baseResult.stmts;
        let baseValue = baseResult.value;
        let basePositions = baseResult.valueOriginalPositions;
        if (!(baseValue instanceof Local)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(baseValue, basePositions, stmts);
            baseValue = temp.value;
            basePositions = temp.positions;
        }
        const argResult = this.tsNodeToValueAndStmts(elementAccessExpression.argumentExpression);
        for (let i = 0; i < argResult.stmts.length; i++) {
            stmts.push(argResult.stmts[i]);
        }
        let argumentValue = argResult.value;
        let arguPositions = argResult.valueOriginalPositions;
        if (IRUtils.moreThanOneAddress(argumentValue)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(argumentValue, arguPositions, stmts);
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
            valueOriginalPositions: exprPositions,
            stmts: stmts,
        };
    }

    private callExpressionToValueAndStmts(callExpression: ts.CallExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        const argus = this.parseArgumentsOfCallExpression(stmts, callExpression);
        return this.generateInvokeValueAndStmts(callExpression.expression, argus, stmts, callExpression);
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
            const { value: calleeValue, valueOriginalPositions: calleePositions, stmts: calleeStmts } = this.tsNodeToValueAndStmts(functionNameNode);
            for (let i = 0; i < calleeStmts.length; i++) {
                stmts.push(calleeStmts[i]);
            }

            if (calleeValue instanceof Local) {
                result = this.handleLocalInvoke(calleeValue, callExpression, args, invokeExprPosition, calleePositions, stmts);
            } else {
                result = this.handleDefaultInvoke(calleeValue, args, invokeExprPosition, calleePositions, stmts);
            }
        }
        if (result.value instanceof AbstractInvokeExpr) {
            result.value.setInvokeFullPosition(this.buildInvokeFullPosition(functionNameNode, callExpression));
        }
        return result;
    }

    private buildInvokeFullPosition(
        calleeNode: ts.LeftHandSideExpression,
        callExpression: ts.CallExpression | ts.TaggedTemplateExpression,
    ): FullPosition {
        const nameNode: ts.Node = this.getCallNameNode(calleeNode);
        const namePos: FullPosition = FullPosition.buildFromNode(nameNode, this.sourceFile);
        const callPos: FullPosition = FullPosition.buildFromNode(callExpression, this.sourceFile);
        return new FullPosition(
            namePos.getFirstLine(),
            namePos.getFirstCol(),
            callPos.getLastLine(),
            callPos.getLastCol(),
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
        const baseInner = this.tsNodeToValueAndStmts(propertyAccessExpression.expression);
        for (let i = 0; i < baseInner.stmts.length; i++) {
            stmts.push(baseInner.stmts[i]);
        }
        let baseLocal: Local;
        let basePositions = baseInner.valueOriginalPositions;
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
        const baseInner = this.tsNodeToValueAndStmts(elementAccessExpression.expression);
        for (let i = 0; i < baseInner.stmts.length; i++) {
            currStmts.push(baseInner.stmts[i]);
        }
        let baseValue = baseInner.value;
        let basePositions = baseInner.valueOriginalPositions;
        if (IRUtils.moreThanOneAddress(baseValue) || !(baseValue instanceof Local)) {
            const temp = this.arkIRTransformer.generateAssignStmtForValueInto(baseValue, basePositions, currStmts);
            baseValue = temp.value;
            basePositions = temp.positions;
        }

        // argument 转换 + 物化——照搬同函数后半。
        const argInner = this.tsNodeToValueAndStmts(elementAccessExpression.argumentExpression);
        for (let i = 0; i < argInner.stmts.length; i++) {
            currStmts.push(argInner.stmts[i]);
        }
        let indexArgValue = argInner.value;
        let indexArgPositions = argInner.valueOriginalPositions;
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
            currStmts.pop();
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
        const arrowArkMethod = new ArkMethod(this.declaringClass.getClassSigID());
        if (this.builderMethodContextFlag) {
            ModelUtils.implicitArkUIBuilderMethods.add(arrowArkMethod);
        }
        buildArkMethodFromArkClass(callableNode, this.declaringClass, arrowArkMethod, this.sourceFile, this.declaringMethod);

        const callableValue = this.addNewLocal(arrowArkMethod.getName(), arrowArkMethod.getSignature().getFunctionTypeID());
        return {
            value: callableValue,
            valueOriginalPositions: [FullPosition.buildFromNode(callableNode, this.sourceFile)],
            stmts: [],
        };
    }

    private newExpressionToValueAndStmts(newExpression: ts.NewExpression): ValueAndStmts {
        let className = '';
        if (ts.isClassExpression(newExpression.expression) && newExpression.expression.name) {
            className = cloneText(newExpression.expression.name.text);
        } else {
            className = cloneText(newExpression.expression.getText(this.sourceFile));
        }
        if (className === Builtin.ARRAY) {
            return this.newArrayExpressionToValueAndStmts(newExpression);
        }

        const stmts: Stmt[] = [];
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
        const {
            value: newLocal,
            valueOriginalPositions: newLocalPositions,
            stmts: newExprStmts,
        } = this.arkIRTransformer.generateAssignStmtForValue(newExpr, [FullPosition.buildFromNode(newExpression, this.sourceFile)]);
        newExprStmts.forEach(stmt => stmts.push(stmt));

        const constructorMethodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(CONSTRUCTOR_NAME);
        // Object path: a stub class signature (unclear) is routed to the temp canonicalizer
        // inside the constructor — no formal interning without a model.
        const constructorMethodSignature = new MethodSignature(classSignature, constructorMethodSubSignature);

        const {
            argValues: argValues,
            argPositions: argPositions,
        } = this.parseArguments(stmts, newExpression.arguments);
        const instanceInvokeExpr = new ArkInstanceInvokeExpr(newLocal as Local, constructorMethodSignature, argValues);

        const assignStmt = new ArkAssignStmt(newLocal, instanceInvokeExpr);
        const assignStmtPositions = [newLocalPositions[0], newLocalPositions[0], ...newLocalPositions, ...argPositions];
        assignStmt.setOperandOriginalPositions(assignStmtPositions);
        stmts.push(assignStmt);
        return { value: newLocal, valueOriginalPositions: assignStmtPositions, stmts: stmts };
    }

    private newArrayExpressionToValueAndStmts(newArrayExpression: ts.NewExpression): ValueAndStmts {
        let baseTypeID: number = UnknownType.getInstanceID();
        if (newArrayExpression.typeArguments && newArrayExpression.typeArguments.length > 0) {
            const argumentTypeID = this.resolveTypeNode(newArrayExpression.typeArguments[0]);
            if (argumentTypeID !== AnyType.getInstanceID() && argumentTypeID !== UnknownType.getInstanceID()) {
                baseTypeID = argumentTypeID;
            }
        }
        const stmts: Stmt[] = [];
        const { argValues, argPositions } = this.parseArguments(stmts, newArrayExpression.arguments);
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
        const newArrayExprPosition = FullPosition.buildFromNode(newArrayExpression, this.sourceFile);
        return this.generateArrayExprAndStmts(
            baseTypeID,
            arrayLengthValue,
            arrayLengthPosition,
            arrayLength,
            argValues,
            argPositions,
            stmts,
            newArrayExprPosition,
            false
        );
    }

    private arrayLiteralExpressionToValueAndStmts(arrayLiteralExpression: ts.ArrayLiteralExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        const elementTypes: Type[] = [];
        const elementValues: Value[] = [];
        const elementPositions: FullPosition[] = [];
        const arrayLength = arrayLiteralExpression.elements.length;
        let firstSpreadIdx = -1;
        for (let i = 0; i < arrayLength; i++) {
            if (ts.isSpreadElement(arrayLiteralExpression.elements[i]) && firstSpreadIdx === -1) {
                firstSpreadIdx = i;
            }
            const {
                value: elementValue,
                valueOriginalPositions: elementPosition,
                stmts: elementStmts,
            } = this.tsNodeToSingleAddressValueAndStmts(arrayLiteralExpression.elements[i]);
            elementStmts.forEach(stmt => stmts.push(stmt));
            elementValues.push(elementValue);
            elementTypes.push(elementValue.getType());
            elementPositions.push(elementPosition[0]);
        }

        const wholePosition = FullPosition.buildFromNode(arrayLiteralExpression, this.sourceFile);
        if (firstSpreadIdx === -1) { // only literal elements
            return this.generateArrayExprFromLiteral(elementValues, elementTypes, elementPositions, wholePosition, 0,
                arrayLength, stmts);
        } else if (firstSpreadIdx === 0) {
            const scene = this.declaringFile.getScene();
            if (arrayLength === 1) { // only spread element
                const sliceMethodSignature = Builtin.buildArrayMethodSignature(Builtin.SLICE, scene);
                const sliceInvokeExpr = new ArkInstanceInvokeExpr(elementValues[0] as Local, sliceMethodSignature, []);
                const sliceInvokeExprPositions = [wholePosition, elementPositions[0]];
                return { value: sliceInvokeExpr, valueOriginalPositions: sliceInvokeExprPositions, stmts: stmts };
            } else { // spread element start
                const concatMethodSignature = Builtin.buildArrayMethodSignature(Builtin.CONCAT, scene);
                const concatInvokeExpr = new ArkInstanceInvokeExpr(elementValues[0] as Local, concatMethodSignature, elementValues.slice(1));
                const concatInvokeExprPositions = [wholePosition, ...elementPositions];
                return { value: concatInvokeExpr, valueOriginalPositions: concatInvokeExprPositions, stmts: stmts };
            }
        } else { // contains spread elements and begins with literal elements.
            const beginLiteralValueAndStmts = this.generateArrayExprFromLiteral(elementValues, elementTypes,
                elementPositions, wholePosition, 0, firstSpreadIdx, stmts);
            const scene = this.declaringFile.getScene();
            const concatMethodSignature = Builtin.buildArrayMethodSignature(Builtin.CONCAT, scene);
            const concatInvokeExpr = new ArkInstanceInvokeExpr(beginLiteralValueAndStmts.value as Local,
                concatMethodSignature, elementValues.slice(firstSpreadIdx));

            const concatInvokeExprPositions = [wholePosition, beginLiteralValueAndStmts.valueOriginalPositions[0],
                ...elementPositions.slice(firstSpreadIdx)];
            return { value: concatInvokeExpr, valueOriginalPositions: concatInvokeExprPositions, stmts: beginLiteralValueAndStmts.stmts };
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
        const stmts: Stmt[] = [...currStmts];
        const newArrayExpr = new ArkNewArrayExpr(baseTypeID, arrayLengthValue, fromLiteral);
        const newArrayExprPositions = [newArrayExprPosition, arrayLengthPosition];
        const {
            value: arrayLocal,
            valueOriginalPositions: arrayLocalPositions,
            stmts: arrayStmts,
        } = this.arkIRTransformer.generateAssignStmtForValue(newArrayExpr, newArrayExprPositions);
        arrayStmts.forEach(stmt => stmts.push(stmt));
        for (let i = 0; i < arrayLength; i++) {
            const indexValue = ValueUtil.getOrCreateNumberConst(i);
            const arrayRef = new ArkArrayRef(arrayLocal as Local, indexValue);
            const arrayRefPositions = [arrayLocalPositions[0], ...arrayLocalPositions, FullPosition.DEFAULT];
            const assignStmt = new ArkAssignStmt(arrayRef, initializerValues[i]);
            assignStmt.setOperandOriginalPositions([...arrayRefPositions, initializerPositions[i]]);
            stmts.push(assignStmt);
        }
        return {
            value: arrayLocal,
            valueOriginalPositions: arrayLocalPositions,
            stmts: stmts,
        };
    }

    private prefixUnaryExpressionToValueAndStmts(prefixUnaryExpression: ts.PrefixUnaryExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        let {
            value: originOperandValue,
            valueOriginalPositions: originOperandPositions,
            stmts: operandStmts,
        } = this.tsNodeToValueAndStmts(prefixUnaryExpression.operand);
        operandStmts.forEach(stmt => stmts.push(stmt));
        let operandValue: Value;
        let operandPositions: FullPosition[];
        if (IRUtils.moreThanOneAddress(originOperandValue)) {
            ({
                value: operandValue,
                valueOriginalPositions: operandPositions,
                stmts: operandStmts,
            } = this.arkIRTransformer.generateAssignStmtForValue(originOperandValue, originOperandPositions));
            operandStmts.forEach(stmt => stmts.push(stmt));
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
            const assignStmt = new ArkAssignStmt(operandValue, binopExpr);
            assignStmt.setOperandOriginalPositions([...operandPositions, ...exprPositions]);
            stmts.push(assignStmt);
            if (operandValue !== originOperandValue) {
                const lastAssignStmt = new ArkAssignStmt(originOperandValue, operandValue);
                lastAssignStmt.setOperandOriginalPositions([...originOperandPositions, ...operandPositions]);
                stmts.push(lastAssignStmt);
            }
            return { value: originOperandValue, valueOriginalPositions: originOperandPositions, stmts: stmts };
        } else if (operatorToken === ts.SyntaxKind.PlusToken) {
            return { value: operandValue, valueOriginalPositions: operandPositions, stmts: stmts };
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
            return { value: unopExpr, valueOriginalPositions: exprPositions, stmts: stmts };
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
            let {
                value: tempValue,
                valueOriginalPositions: _,
                stmts: tempStmt,
            } = this.arkIRTransformer.generateAssignStmtForValue(originOperandValue, originOperandPositions);
            tempStmt.forEach(stmt => stmts.push(stmt));
            returnValue = tempValue;
        }
        return returnValue;
    }

    private postfixUnaryExpressionToValueAndStmts(postfixUnaryExpression: ts.PostfixUnaryExpression): ValueAndStmts {
        let stmts: Stmt[] = [];
        let {
            value: originOperandValue, valueOriginalPositions: originOperandPositions, stmts: exprStmts,
        } = this.tsNodeToValueAndStmts(postfixUnaryExpression.operand);
        exprStmts.forEach(stmt => stmts.push(stmt));
        let operandValue: Value;
        let operandPositions: FullPosition[];
        if (IRUtils.moreThanOneAddress(originOperandValue)) {
            ({
                value: operandValue,
                valueOriginalPositions: operandPositions,
                stmts: exprStmts,
            } = this.arkIRTransformer.generateAssignStmtForValue(originOperandValue, originOperandPositions));
            exprStmts.forEach(stmt => stmts.push(stmt));
        } else {
            operandValue = originOperandValue;
            operandPositions = originOperandPositions;
        }
        let exprPositions = [FullPosition.buildFromNode(postfixUnaryExpression, this.sourceFile)];
        const operatorToken = postfixUnaryExpression.operator;
        if (operatorToken === ts.SyntaxKind.PlusPlusToken || operatorToken === ts.SyntaxKind.MinusMinusToken) {
            let returnValue = this.generateAssignmentForPostfixOperator(operatorToken, postfixUnaryExpression,
                originOperandValue, originOperandPositions, stmts);
            const binaryOperator = operatorToken === ts.SyntaxKind.PlusPlusToken ? NormalBinaryOperator.Addition : NormalBinaryOperator.Subtraction;
            const binopExpr = new ArkNormalBinopExpr(operandValue, ValueUtil.getOrCreateNumberConst(1), binaryOperator);
            exprPositions.push(...operandPositions, FullPosition.DEFAULT);
            const assignStmt = new ArkAssignStmt(operandValue, binopExpr);
            assignStmt.setOperandOriginalPositions([...operandPositions, ...exprPositions]);
            stmts.push(assignStmt);
            if (operandValue !== originOperandValue) {
                const lastAssignStmt = new ArkAssignStmt(originOperandValue, operandValue);
                lastAssignStmt.setOperandOriginalPositions([...originOperandPositions, ...operandPositions]);
                stmts.push(lastAssignStmt);
            }
            if (returnValue === undefined) {
                returnValue = originOperandValue;
            }
            return {
                value: returnValue, valueOriginalPositions: originOperandPositions, stmts: stmts,
            };
        }
        return {
            value: ValueUtil.getUndefinedConst(),
            valueOriginalPositions: [FullPosition.DEFAULT],
            stmts: stmts,
        };
    }

    private awaitExpressionToValueAndStmts(awaitExpression: ts.AwaitExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        let { value: promiseValue, valueOriginalPositions: promisePositions, stmts: promiseStmts } = this.tsNodeToValueAndStmts(awaitExpression.expression);
        promiseStmts.forEach(stmt => stmts.push(stmt));
        if (IRUtils.moreThanOneAddress(promiseValue)) {
            ({
                value: promiseValue,
                valueOriginalPositions: promisePositions,
                stmts: promiseStmts,
            } = this.arkIRTransformer.generateAssignStmtForValue(promiseValue, promisePositions));
            promiseStmts.forEach(stmt => stmts.push(stmt));
        }
        const awaitExpr = new ArkAwaitExpr(promiseValue);
        const awaitExprPositions = [FullPosition.buildFromNode(awaitExpression, this.sourceFile), ...promisePositions];
        return {
            value: awaitExpr,
            valueOriginalPositions: awaitExprPositions,
            stmts: stmts,
        };
    }

    private yieldExpressionToValueAndStmts(yieldExpression: ts.YieldExpression): ValueAndStmts {
        let yieldValue: Value = ValueUtil.getUndefinedConst();
        let yieldPositions = [FullPosition.DEFAULT];
        let stmts: Stmt[] = [];
        if (yieldExpression.expression) {
            ({ value: yieldValue, valueOriginalPositions: yieldPositions, stmts: stmts } = this.tsNodeToValueAndStmts(yieldExpression.expression));
        }

        const yieldExpr = new ArkYieldExpr(yieldValue);
        const yieldExprPositions = [FullPosition.buildFromNode(yieldExpression, this.sourceFile), ...yieldPositions];
        return {
            value: yieldExpr,
            valueOriginalPositions: yieldExprPositions,
            stmts: stmts,
        };
    }

    private deleteExpressionToValueAndStmts(deleteExpression: ts.DeleteExpression): ValueAndStmts {
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: stmts } = this.tsNodeToValueAndStmts(deleteExpression.expression);
        const deleteExpr = new ArkDeleteExpr(exprValue as AbstractFieldRef);
        const deleteExprPositions = [FullPosition.buildFromNode(deleteExpression, this.sourceFile), ...exprPositions];
        return {
            value: deleteExpr,
            valueOriginalPositions: deleteExprPositions,
            stmts: stmts,
        };
    }

    private voidExpressionToValueAndStmts(voidExpression: ts.VoidExpression): ValueAndStmts {
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: stmts } = this.tsNodeToValueAndStmts(voidExpression.expression);
        const { stmts: exprStmts } = this.arkIRTransformer.generateAssignStmtForValue(exprValue, exprPositions);
        exprStmts.forEach(stmt => stmts.push(stmt));
        return {
            value: ValueUtil.getUndefinedConst(),
            valueOriginalPositions: [FullPosition.DEFAULT],
            stmts: stmts,
        };
    }

    private nonNullExpressionToValueAndStmts(nonNullExpression: ts.NonNullExpression): ValueAndStmts {
        return this.tsNodeToValueAndStmts(nonNullExpression.expression);
    }

    private parenthesizedExpressionToValueAndStmts(parenthesizedExpression: ts.ParenthesizedExpression): ValueAndStmts {
        return this.tsNodeToValueAndStmts(parenthesizedExpression.expression);
    }

    private typeOfExpressionToValueAndStmts(typeOfExpression: ts.TypeOfExpression): ValueAndStmts {
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: exprStmts } = this.tsNodeToValueAndStmts(typeOfExpression.expression);
        const typeOfExpr = new ArkTypeOfExpr(exprValue);
        const typeOfExprPositions = [FullPosition.buildFromNode(typeOfExpression, this.sourceFile), ...exprPositions];
        return {
            value: typeOfExpr,
            valueOriginalPositions: typeOfExprPositions,
            stmts: exprStmts,
        };
    }

    private asExpressionToValueAndStmts(asExpression: ts.AsExpression): ValueAndStmts {
        const stmts: Stmt[] = [];
        let { value: exprValue, valueOriginalPositions: exprPositions, stmts: exprStmts } = this.tsNodeToValueAndStmts(asExpression.expression);
        exprStmts.forEach(stmt => stmts.push(stmt));
        if (IRUtils.moreThanOneAddress(exprValue)) {
            ({
                value: exprValue,
                valueOriginalPositions: exprPositions,
                stmts: exprStmts,
            } = this.arkIRTransformer.generateAssignStmtForValue(exprValue, exprPositions));
            exprStmts.forEach(stmt => stmts.push(stmt));
        }
        const castExpr = new ArkCastExpr(exprValue, this.resolveTypeNode(asExpression.type));
        const castExprPositions = [FullPosition.buildFromNode(asExpression, this.sourceFile), ...exprPositions];
        return {
            value: castExpr,
            valueOriginalPositions: castExprPositions,
            stmts: stmts,
        };
    }

    private typeAssertionToValueAndStmts(typeAssertion: ts.TypeAssertion): ValueAndStmts {
        const { value: exprValue, valueOriginalPositions: exprPositions, stmts: exprStmts } = this.tsNodeToValueAndStmts(typeAssertion.expression);
        const castExpr = new ArkCastExpr(exprValue, this.resolveTypeNode(typeAssertion.type));
        const castExprPositions = [FullPosition.buildFromNode(typeAssertion, this.sourceFile), ...exprPositions];
        return {
            value: castExpr,
            valueOriginalPositions: castExprPositions,
            stmts: exprStmts,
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
        const assignStmt = new ArkAssignStmt(leftResult.value, rightResult.value);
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
                const assignStmt = new ArkAssignStmt(targetLocal, sliceInvokeExpr);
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
                const assignStmt = new ArkAssignStmt(targetLocal, arrayRef);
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
            const assignStmt = new ArkAssignStmt(targetLocal, fieldRef);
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
            const instOfResult = this.arkIRTransformer.generateAssignStmtForValue(instOfExpr, instOfExprPositions);
            instOfResult.stmts.forEach(stmt => stmts.push(stmt));
            return { value: instOfResult.value, valueOriginalPositions: instOfResult.valueOriginalPositions, stmts: stmts };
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
        const {
            value: leftValueOrig,
            valueOriginalPositions: leftPositionsOrig,
            stmts: leftStmts
        } = this.tsNodeToValueAndStmts(binaryExpression.left);
        leftStmts.forEach(stmt => stmts.push(stmt));
        let leftValue: Value;
        let leftPositions: FullPosition[];
        if (leftValueOrig instanceof AbstractFieldRef) {
            const tempLocal = this.generateTempLocal();
            const readRefStmt = new ArkAssignStmt(tempLocal, leftValueOrig);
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
            const assignStmt = new ArkAssignStmt(assignTarget, exprValue);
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
        let { value: conditionValue, valueOriginalPositions: conditionPositions, stmts: conditionStmts } = this.tsNodeToValueAndStmts(condition);
        conditionStmts.forEach(stmt => stmts.push(stmt));
        let conditionExpr: ArkConditionExpr;
        if (conditionValue instanceof AbstractBinopExpr && this.isRelationalOperator(conditionValue.getOperator())) {
            const operator = conditionValue.getOperator() as RelationalBinaryOperator;
            conditionExpr = new ArkConditionExpr(conditionValue.getOp1(), conditionValue.getOp2(), operator);
        } else {
            if (IRUtils.moreThanOneAddress(conditionValue)) {
                ({
                    value: conditionValue,
                    valueOriginalPositions: conditionPositions,
                    stmts: conditionStmts,
                } = this.arkIRTransformer.generateAssignStmtForValue(conditionValue, conditionPositions));
                conditionStmts.forEach(stmt => stmts.push(stmt));
            }
            conditionExpr = new ArkConditionExpr(conditionValue, ValueUtil.getOrCreateNumberConst(0), RelationalBinaryOperator.InEquality);
            conditionPositions = [conditionPositions[0], ...conditionPositions, FullPosition.DEFAULT];
        }
        return {
            value: conditionExpr,
            valueOriginalPositions: conditionPositions,
            stmts: stmts,
        };
    }

    private literalNodeToValueAndStmts(literalNode: ts.Node): ValueAndStmts | null {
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
            valueOriginalPositions: [FullPosition.buildFromNode(literalNode, this.sourceFile)],
            stmts: [],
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
