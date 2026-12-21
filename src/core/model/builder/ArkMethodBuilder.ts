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

import { forEachHeldTypeID, Type, UnknownType, internChild, resolveChild } from '../../base/Type';
import { BodyBuilder } from './BodyBuilder';
import { buildViewTree } from '../../graph/builder/ViewTreeBuilder';
import { ArkClass, ClassCategory } from '../ArkClass';
import { ArkMethod } from '../ArkMethod';
import ts from 'ohos-typescript';
import {
    buildDecorators,
    buildGenericType,
    buildModifiers,
    buildParameters,
    buildReturnType,
    buildTypeParameters,
    handlePropertyAccessExpression,
} from './builderUtils';
import { cloneText } from '../../common/StringUtils';
import Logger, { LOG_MODULE_TYPE } from '../../../utils/logger';
import { SignatureCanonicalizerRegistry as Registry } from '../../common/SignatureCanonicalizerRegistry';
import { ArkParameterRef, ArkThisRef, ClosureFieldRef, GlobalRef } from '../../base/Ref';
import { ArkBody } from '../ArkBody';
import { Cfg } from '../../graph/Cfg';
import { ArkInstanceInvokeExpr } from '../../base/Expr';
import { MethodSignature, MethodSubSignature } from '../ArkSignature';
import { ArkAssignStmt, ArkInvokeStmt, ArkReturnStmt, ArkReturnVoidStmt } from '../../base/Stmt';
import { BasicBlock } from '../../graph/BasicBlock';
import { CompactMap } from '../../../utils/HighPerfUtils/CompactMap';
import { Local } from '../../base/Local';
import { Value } from '../../base/Value';
import { CONSTRUCTOR_NAME, SUPER_NAME, THIS_NAME } from '../../common/TSConst';
import {
    ANONYMOUS_METHOD_PREFIX,
    CALL_SIGNATURE_NAME,
    CONSTRUCT_SIGNATURE_NAME,
    DEFAULT_ARK_METHOD_NAME,
    GETTER_PREFIX,
    NAME_DELIMITER,
    NAME_PREFIX,
    SETTER_PREFIX,
} from '../../common/Const';
import { ArkSignatureBuilder } from './ArkSignatureBuilder';
import { IRUtils } from '../../common/IRUtils';
import { ArkErrorCode } from '../../common/ArkError';
import { FullPosition } from '../../base/Position';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ArkMethodBuilder');

export type MethodLikeNode =
    | ts.FunctionDeclaration
    | ts.MethodDeclaration
    | ts.ConstructorDeclaration
    | ts.ArrowFunction
    | ts.AccessorDeclaration
    | ts.FunctionExpression
    | ts.MethodSignature
    | ts.ConstructSignatureDeclaration
    | ts.CallSignatureDeclaration
    | ts.FunctionTypeNode;

export function buildDefaultArkMethodFromArkClass(mtd: ArkMethod, sourceFile: ts.SourceFile, node?: ts.ModuleDeclaration): void {
    const methodSubSignature = ArkSignatureBuilder.buildMethodSubSignatureFromMethodName(DEFAULT_ARK_METHOD_NAME, true);
    const methodSignature = new MethodSignature(mtd.getDeclaringArkClass().getClassSigID(), methodSubSignature);
    mtd.setImplementationSignature(methodSignature);
    mtd.setImplOriginPositionPacked(FullPosition.DEFAULT.getFirstPacked(), FullPosition.DEFAULT.getLastPacked());

    const defaultMethodNode = node ? node : sourceFile;

    let bodyBuilder = new BodyBuilder(mtd.getSignature(), defaultMethodNode, mtd, sourceFile);
    mtd.setBodyBuilder(bodyBuilder);
}

export function buildArkMethodFromArkClass(
    methodNode: MethodLikeNode,
    declaringClass: ArkClass,
    mtd: ArkMethod,
    sourceFile: ts.SourceFile,
    declaringMethod?: ArkMethod
): void {
    if (declaringMethod !== undefined && !declaringMethod.isGenerated() && !declaringMethod.isDefaultArkMethod()) {
        mtd.setOuterMethod(declaringMethod);
    }

    ts.isFunctionDeclaration(methodNode) && mtd.setAsteriskToken(methodNode.asteriskToken !== undefined);

    // All MethodLikeNode except FunctionTypeNode have questionToken.
    !ts.isFunctionTypeNode(methodNode) && mtd.setQuestionToken(methodNode.questionToken !== undefined);

    mtd.setModifiers(buildModifiers(methodNode));
    mtd.setDecorators(buildDecorators(methodNode, sourceFile));

    if (methodNode.typeParameters) {
        mtd.setGenericTypes(buildTypeParameters(methodNode.typeParameters, sourceFile, mtd));
    }

    // build methodDeclareSignatures and methodSignature as well as corresponding positions
    const methodName = buildMethodName(methodNode, declaringClass, sourceFile, declaringMethod);
    let paramsPosition: Map<string, FullPosition> = new Map<string, FullPosition>();
    const methodParameters = buildParameters(methodNode.parameters, mtd, sourceFile, paramsPosition);
    let returnTypeID: number = UnknownType.getInstanceID();
    if (methodNode.type) {
        returnTypeID = buildGenericType(buildReturnType(methodNode.type, sourceFile, mtd), mtd);
    }
    const methodSubSignature = new MethodSubSignature(methodName, methodParameters, returnTypeID, mtd.isStatic());
    const methodSignature = new MethodSignature(mtd.getDeclaringArkClass().getClassSigID(), methodSubSignature);
    if (isMethodImplementation(methodNode)) {
        mtd.setImplementationSignature(methodSignature);
        mtd.setImplOriginPositionPacked(
            FullPosition.buildStartPackedFromNode(methodNode, sourceFile),
            FullPosition.buildEndPackedFromNode(methodNode, sourceFile)
        );
        let bodyBuilder = new BodyBuilder(mtd.getSignature(), methodNode, mtd, sourceFile);
        bodyBuilder.setParamsPositions(paramsPosition);
        mtd.setBodyBuilder(bodyBuilder);
    } else {
        mtd.setDeclareSignatures(methodSignature);
        mtd.setDeclareOriginFullPositions([FullPosition.buildFromNode(methodNode, sourceFile)]);
    }

    if (mtd.hasBuilderDecorator()) {
        mtd.setViewTree(buildViewTree(mtd));
    } else if (declaringClass.hasComponentDecorator() && mtd.getSubSignature().toString() === 'build()' && !mtd.isStatic()) {
        declaringClass.setViewTree(buildViewTree(mtd));
    }
    checkAndUpdateMethod(mtd, declaringClass);
    declaringClass.addMethod(mtd);
    IRUtils.setComments(mtd, methodNode, sourceFile, mtd.getDeclaringArkFile().getScene().getOptions());
}

function buildMethodName(node: MethodLikeNode, declaringClass: ArkClass, sourceFile: ts.SourceFile, declaringMethod?: ArkMethod): string {
    let name: string = '';
    if (ts.isFunctionDeclaration(node) || ts.isFunctionExpression(node)) {
        name = node.name ? cloneText(node.name.text) : buildAnonymousMethodName(declaringClass);
    } else if (ts.isFunctionTypeNode(node)) {
        //TODO: check name type
        name = node.name ? cloneText(node.name.getText(sourceFile)) : buildAnonymousMethodName(declaringClass);
    } else if (ts.isMethodDeclaration(node) || ts.isMethodSignature(node)) {
        if (ts.isIdentifier(node.name)) {
            name = cloneText((node.name as ts.Identifier).text);
        } else if (ts.isComputedPropertyName(node.name)) {
            if (ts.isIdentifier(node.name.expression)) {
                name = cloneText(node.name.expression.text);
            } else if (ts.isPropertyAccessExpression(node.name.expression)) {
                name = handlePropertyAccessExpression(node.name.expression);
            } else {
                logger.warn('Other method ComputedPropertyName found!');
            }
        } else {
            logger.warn('Other method declaration type found!');
        }
    }
    //TODO, hard code
    else if (ts.isConstructorDeclaration(node)) {
        name = CONSTRUCTOR_NAME;
    } else if (ts.isConstructSignatureDeclaration(node)) {
        name = CONSTRUCT_SIGNATURE_NAME;
    } else if (ts.isCallSignatureDeclaration(node)) {
        name = CALL_SIGNATURE_NAME;
    } else if (ts.isGetAccessor(node) && ts.isIdentifier(node.name)) {
        name = GETTER_PREFIX + cloneText(node.name.text);
    } else if (ts.isSetAccessor(node) && ts.isIdentifier(node.name)) {
        name = SETTER_PREFIX + cloneText(node.name.text);
    } else if (ts.isArrowFunction(node)) {
        name = buildAnonymousMethodName(declaringClass);
    }

    if (declaringMethod !== undefined && !declaringMethod.isDefaultArkMethod()) {
        name = buildNestedMethodName(name, declaringMethod.getName());
    }
    return name;
}

function buildAnonymousMethodName(declaringClass: ArkClass): string {
    return `${ANONYMOUS_METHOD_PREFIX}${declaringClass.getAnonymousMethodNumber()}`;
}

export function buildNestedMethodName(originName: string, declaringMethodName: string): string {
    if (originName.startsWith(NAME_PREFIX)) {
        return `${originName}${NAME_DELIMITER}${declaringMethodName}`;
    }
    return `${NAME_PREFIX}${originName}${NAME_DELIMITER}${declaringMethodName}`;
}

export class ObjectBindingPatternParameter {
    private propertyName: string = '';
    private name: string = '';
    private optional: boolean = false;

    constructor() {}

    public getName(): string {
        return this.name;
    }

    public setName(name: string): void {
        this.name = Registry.internString(name);
    }

    public getPropertyName(): string {
        return this.propertyName;
    }

    public setPropertyName(propertyName: string): void {
        this.propertyName = Registry.internString(propertyName);
    }

    public isOptional(): boolean {
        return this.optional;
    }

    public setOptional(optional: boolean): void {
        this.optional = optional;
    }
}

export class ArrayBindingPatternParameter {
    private propertyName: string = '';
    private name: string = '';
    private optional: boolean = false;

    constructor() {}

    public getName(): string {
        return this.name;
    }

    public setName(name: string): void {
        this.name = Registry.internString(name);
    }

    public getPropertyName(): string {
        return this.propertyName;
    }

    public setPropertyName(propertyName: string): void {
        this.propertyName = Registry.internString(propertyName);
    }

    public isOptional(): boolean {
        return this.optional;
    }

    public setOptional(optional: boolean): void {
        this.optional = optional;
    }
}

export class MethodParameter implements Value {
    private name: string = '';
    private typeID: number = UnknownType.getInstanceID();
    private optional: boolean = false;
    private restFlag: boolean = false;
    private objElements!: ObjectBindingPatternParameter[];
    private arrayElements!: ArrayBindingPatternParameter[];

    constructor() {}

    public getName(): string {
        return this.name;
    }

    public setName(name: string): void {
        this.name = Registry.internString(name);
    }

    public getType(): Type {
        return resolveChild(this.typeID);
    }

    public getTypeID(): number {
        return this.typeID;
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        forEachHeldTypeID(this.typeID, fn);
    }

    public setType(type: Type): void {
        this.typeID = internChild(type);
    }

    public setTypeID(id: number): void {
        this.typeID = id;
    }

    public isOptional(): boolean {
        return this.optional;
    }

    public setOptional(optional: boolean): void {
        this.optional = optional;
    }

    public isRest(): boolean {
        return this.restFlag;
    }

    public setRestFlag(restFlag: boolean): void {
        this.restFlag = restFlag;
    }

    public addObjElement(element: ObjectBindingPatternParameter): void {
        this.objElements.push(element);
    }

    public getObjElements(): ObjectBindingPatternParameter[] {
        return this.objElements;
    }

    public setObjElements(objElements: ObjectBindingPatternParameter[]): void {
        this.objElements = objElements;
    }

    public addArrayElement(element: ArrayBindingPatternParameter): void {
        this.arrayElements.push(element);
    }

    public getArrayElements(): ArrayBindingPatternParameter[] {
        return this.arrayElements;
    }

    public setArrayElements(arrayElements: ArrayBindingPatternParameter[]): void {
        this.arrayElements = arrayElements;
    }

    public getUses(acc: Value[] = []): Value[] {
        return acc;
    }
}

export function needDefaultConstructorInClass(arkClass: ArkClass): boolean {
    const originClassType = arkClass.getCategory();
    return (
        arkClass.getMethodWithName(CONSTRUCTOR_NAME) === null &&
        (originClassType === ClassCategory.CLASS || originClassType === ClassCategory.OBJECT) &&
        !arkClass.isDefaultArkClass() &&
        !arkClass.isLibraryClass() &&
        !arkClass.isDeclare()
    );
}

/**
 * On-demand variant of {@link buildDefaultConstructor} with the isLibraryClass guard
 * lifted: callers decide by construction stage / SDK batch whether library classes
 * get default constructors (the batch-level parameter replaces the per-class project
 * name comparison on this hot path). The remaining static guards are unchanged.
 */
export function ensureDefaultConstructor(arkClass: ArkClass): boolean {
    const category = arkClass.getCategory();
    if (
        arkClass.getMethodWithName(CONSTRUCTOR_NAME) !== null ||
        (category !== ClassCategory.CLASS && category !== ClassCategory.OBJECT) ||
        arkClass.isDefaultArkClass() ||
        arkClass.isDeclare()
    ) {
        return false;
    }
    return buildDefaultConstructor(arkClass, new Set(), true);
}

function recursivelyCheckAndBuildSuperConstructor(arkClass: ArkClass, visited: Set<number> = new Set()): void {
    if (visited.has(arkClass.getClassSigID())) {
        return;
    }
    visited.add(arkClass.getClassSigID());
    let superClass: ArkClass | null = arkClass.getSuperClass();
    while (superClass !== null) {
        if (visited.has(superClass.getClassSigID())) {
            break;
        }
        if (superClass.getMethodWithName(CONSTRUCTOR_NAME) === null) {
            buildDefaultConstructor(superClass, visited);
        }
        superClass = superClass.getSuperClass();
    }
}

export function buildDefaultConstructor(arkClass: ArkClass, visited: Set<number> = new Set(), force: boolean = false): boolean {
    recursivelyCheckAndBuildSuperConstructor(arkClass, visited);

    if (!force && !needDefaultConstructorInClass(arkClass)) {
        return false;
    }
    const cfg = new Cfg();
    const thisLocal = new Local(THIS_NAME, arkClass.getSignature().getClassTypeID());
    const basicBlock = new BasicBlock(0, cfg);
    const locals: Set<Local> = new Set([thisLocal]);

    let parameters: MethodParameter[] = [];
    let parameterArgs: Value[] = [];
    const superConstructor = arkClass.getSuperClass()?.getMethodWithName(CONSTRUCTOR_NAME);
    if (superConstructor) {
        parameters = superConstructor.getParameters();
        parameterArgs = new Array<Value>(parameters.length);

        for (let index = 0; index < parameters.length; index++) {
            const parameterRef = new ArkParameterRef(index, parameters[index].getTypeID());
            const parameterLocal = new Local(parameters[index].getName(), parameterRef.getTypeID());
            locals.add(parameterLocal);
            parameterArgs[index] = parameterLocal;
            new ArkAssignStmt(parameterLocal, parameterRef, basicBlock);
        }
    }

    const thisDefStmt = new ArkAssignStmt(thisLocal, new ArkThisRef(arkClass.getSignature().getClassTypeID()), basicBlock);
    thisLocal.setDeclaringStmt(thisDefStmt);

    if (superConstructor) {
        const superInvokeExpr = new ArkInstanceInvokeExpr(thisLocal, superConstructor.getSignature(), parameterArgs);
        new ArkInvokeStmt(superInvokeExpr, basicBlock);
    }

    const methodSubSignature = new MethodSubSignature(CONSTRUCTOR_NAME, parameters, thisLocal.getTypeID());

    const defaultConstructor: ArkMethod = new ArkMethod(arkClass.getClassSigID(), new MethodSignature(arkClass.getClassSigID(), methodSubSignature));
    defaultConstructor.setIsGeneratedFlag(true);
    defaultConstructor.setImplOriginPositionPacked(FullPosition.DEFAULT.getFirstPacked(), FullPosition.DEFAULT.getLastPacked());

    new ArkReturnStmt(thisLocal, basicBlock);
    cfg.setStartingStmt(basicBlock.getHead()!);
    cfg.setDeclaringMethod(defaultConstructor);

    defaultConstructor.setBody(new ArkBody(locals, cfg));
    defaultConstructor.compactOccupiedMemory();
    checkAndUpdateMethod(defaultConstructor, arkClass);
    arkClass.addMethod(defaultConstructor);

    return true;
}

export function createInitMethodEntryBlock(initMethod: ArkMethod, thisLocal: Local): BasicBlock {
    const cfg = new Cfg();
    const block = new BasicBlock(0, cfg);
    const assignStmt = new ArkAssignStmt(
        thisLocal,
        new ArkThisRef(initMethod.getDeclaringArkClass().getSignature().getClassTypeID()),
        block
    );
    cfg.setStartingStmt(assignStmt);
    cfg.setDeclaringMethod(initMethod);
    return block;
}

export function finalizeInitMethod(
    initBlock: BasicBlock,
    thisLocal: Local,
    globals?: CompactMap<string, GlobalRef> | null
): void {
    const cfg = initBlock.getCfg();
    const initMethod = cfg.getDeclaringMethod();
    const locals: Set<Local> = new Set([thisLocal]);
    for (const stmt of initBlock.getStmts()) {
        const def = stmt.getDef();
        if (def instanceof Local) {
            locals.add(def);
        }
    }
    new ArkReturnVoidStmt(initBlock);
    cfg.buildDefUseStmt(locals);
    initMethod.setBody(new ArkBody(locals, cfg));
    if (globals && globals.size > 0) {
        initMethod.getBody()?.adoptUsedGlobals(globals);
    }
    initMethod.compactOccupiedMemory();
}

export function addInitInConstructor(constructor: ArkMethod): void {
    const thisLocal = constructor.getBody()?.getLocalsStorage().get(THIS_NAME);
    if (!thisLocal) {
        return;
    }
    const cfg = constructor.getCfg();
    if (cfg === undefined) {
        return;
    }
    const startingBlock = cfg.getStartingBlock()!;
    const firstBlockStmts = startingBlock.getStmts();
    let index = 0;
    for (let i = 0; i < firstBlockStmts.length; i++) {
        const stmt = firstBlockStmts[i];
        if (stmt instanceof ArkInvokeStmt && stmt.getInvokeExpr().getMethodSignature().getMethodSubSignature().getMethodName() === CONSTRUCTOR_NAME) {
            index++;
            continue;
        }
        if (stmt instanceof ArkAssignStmt) {
            const rightOp = stmt.getRightOp();
            if (rightOp instanceof ArkParameterRef || rightOp instanceof ArkThisRef || rightOp instanceof ClosureFieldRef) {
                index++;
                continue;
            }
        }
        break;
    }
    const anchorStmt = firstBlockStmts[index];
    const initInvokeStmt = new ArkInvokeStmt(
        new ArkInstanceInvokeExpr(thisLocal, constructor.getDeclaringArkClass().getInstanceInitMethodOrNull()!.getSignature(), []),
        startingBlock
    );
    if (anchorStmt) {
        startingBlock.insertBefore(initInvokeStmt, anchorStmt);
    }
}

export function isMethodImplementation(node: MethodLikeNode): boolean {
    if (
        ts.isFunctionDeclaration(node) ||
        ts.isMethodDeclaration(node) ||
        ts.isConstructorDeclaration(node) ||
        ts.isGetAccessorDeclaration(node) ||
        ts.isSetAccessorDeclaration(node) ||
        ts.isFunctionExpression(node) ||
        ts.isArrowFunction(node)
    ) {
        if (node.body !== undefined) {
            return true;
        }
    }
    return false;
}

export function checkAndUpdateMethod(method: ArkMethod, cls: ArkClass): void {
    let presentMethod: ArkMethod | null;
    if (method.isStatic()) {
        presentMethod = cls.getStaticMethodWithName(method.getName());
    } else {
        presentMethod = cls.getMethodWithName(method.getName());
    }
    if (presentMethod === null) {
        return;
    }
    updateMethodSignaturesAndLineCols(method, presentMethod);
}

export function updateMethodSignaturesAndLineCols(method: ArkMethod, presentMethod: ArkMethod): void {
    if (method.validate().errCode !== ArkErrorCode.OK || presentMethod.validate().errCode !== ArkErrorCode.OK) {
        return;
    }
    const presentDeclareSignatures = presentMethod.getDeclareSignatures();
    const presentDeclarePositions = presentMethod.getDeclareOriginFullPositions();
    const presentImplSignature = presentMethod.getImplementationSignature();
    const newDeclareSignature = method.getDeclareSignatures();
    const newDeclarePositions = method.getDeclareOriginFullPositions();
    const newImplSignature = method.getImplementationSignature();

    if (presentDeclareSignatures !== null && presentImplSignature === null) {
        if (newDeclareSignature === null || presentMethod.getDeclareSignatureIndex(newDeclareSignature[0]) >= 0) {
            method.setDeclareSignatures(presentDeclareSignatures);
            if (presentDeclarePositions) {
                method.setDeclareOriginFullPositions(presentDeclarePositions);
            }
        } else {
            method.setDeclareSignatures(presentDeclareSignatures.concat(newDeclareSignature));
            if (presentDeclarePositions && newDeclarePositions) {
                method.setDeclareOriginFullPositions([...presentDeclarePositions, ...newDeclarePositions]);
            }
        }
        return;
    }
    if (presentDeclareSignatures === null && presentImplSignature !== null) {
        if (newImplSignature === null) {
            method.setImplementationSignature(presentImplSignature);
            const first = presentMethod.getImplStartPositionPacked();
            const last = presentMethod.getImplEndPositionPacked();
            if (first !== undefined && last !== undefined) {
                method.setImplOriginPositionPacked(first, last);
            }
        }
        return;
    }
}

export function replaceSuper2Constructor(constructor: ArkMethod): void {
    if (constructor.getName() !== CONSTRUCTOR_NAME) {
        return;
    }

    const startingBlock = constructor.getBody()?.getCfg().getStartingBlock();
    if (startingBlock === undefined) {
        return;
    }
    let superInvokeStmt: ArkInvokeStmt | null = null;
    for (const stmt of startingBlock.getStmts()) {
        if (stmt instanceof ArkInvokeStmt) {
            let invokeExpr = stmt.getInvokeExpr();
            const methodSignature = invokeExpr.getMethodSignature();
            if (methodSignature.getMethodSubSignature().getMethodName() === SUPER_NAME) {
                superInvokeStmt = stmt;
                break;
            }
        }
    }
    if (!superInvokeStmt) {
        return;
    }

    // If there are superInvokeStmt, then there must have constructor of its super class.
    const superClass = constructor.getDeclaringArkClass().getSuperClass();
    if (superClass === null) {
        logger.error(`Can not find super class for class ${constructor.getDeclaringArkClass().getSignature().toString()}`);
        return;
    }
    const superConstructor = superClass.getMethodWithName(CONSTRUCTOR_NAME) ?? superClass.getMethodWithName(CONSTRUCT_SIGNATURE_NAME);
    if (superConstructor === null) {
        if (needDefaultConstructorInClass(superClass)) {
            logger.error(`Can not find constructor method for class ${superClass.getSignature().toString()}`);
        }
        return;
    }
    let base = constructor.getBody()?.getLocalsStorage().get(THIS_NAME);
    if (base === undefined) {
        logger.error(`Can not find local this in constructor method ${constructor.getSignature().toString()}`);
        return;
    }

    // 替换埋葬：旧 super invoke expr 被整体替换且无后续持有者——其 (UNKNOWN, super) stub 的 temp 行在此显式 retire（原每显式 super() 构造调用
    // 留 1 行钉活到 dispose）。
    superInvokeStmt.getInvokeExpr().retireTemp();
    const newInvokeExpr = new ArkInstanceInvokeExpr(base, superConstructor.getSignature(), superInvokeStmt.getInvokeExpr().getArgs());
    superInvokeStmt.replaceInvokeExpr(newInvokeExpr);
    return;
}
