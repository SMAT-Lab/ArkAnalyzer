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

import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';
import { AbstractExpr, ArkInstanceInvokeExpr, ArkPtrInvokeExpr, ArkStaticInvokeExpr } from '../base/Expr';
import { Local } from '../base/Local';
import { AbstractFieldRef, AbstractRef, ArkArrayRef, ArkInstanceFieldRef, ArkParameterRef, ArkStaticFieldRef, GlobalRef } from '../base/Ref';
import { ArkAliasTypeDefineStmt, ArkAssignStmt, ArkReturnStmt, Stmt } from '../base/Stmt';
import {
    AliasType,
    AnnotationNamespaceType,
    AnyType,
    ArrayType,
    ArrayUnclearVisited,
    BigIntType,
    BooleanType,
    ClassType,
    EnumValueType,
    FunctionType,
    GenericType,
    getExistingID,
    internChild,
    IntersectionType,
    LiteralType,
    NeverType,
    NullType,
    NumberType,
    resolveChild,
    StringType,
    TupleType,
    Type,
    UnclearReferenceType,
    UnclearVisited,
    UndefinedType,
    UnionType,
    UnknownType,
    VoidType,
} from '../base/Type';
import { ArkMethod } from '../model/ArkMethod';
import { ArkExport } from '../model/ArkExport';
import { ArkClass, ClassCategory } from '../model/ArkClass';
import { ArkField, FieldCategory } from '../model/ArkField';
import { Value } from '../base/Value';
import { Constant } from '../base/Constant';
import { ArkNamespace } from '../model/ArkNamespace';
import {
    ALL,
    ANY_KEYWORD,
    BIGINT_KEYWORD,
    BOOLEAN_KEYWORD,
    CONSTRUCTOR_NAME,
    DEFAULT,
    GLOBAL_THIS_NAME,
    NEVER_KEYWORD,
    NULL_KEYWORD,
    NUMBER_KEYWORD,
    PROMISE,
    STRING_KEYWORD,
    SUPER_NAME,
    THIS_NAME,
    UNDEFINED_KEYWORD,
    VOID_KEYWORD,
} from './TSConst';
import { ModelUtils } from './ModelUtils';
import { Builtin } from './Builtin';
import { MethodSignature, MethodSubSignature, NamespaceSignature } from '../model/ArkSignature';
import {
    ANONYMOUS_CLASS_PREFIX,
    ANONYMOUS_METHOD_PREFIX,
    INSTANCE_INIT_METHOD_NAME,
    LEXICAL_ENV_NAME_PREFIX,
    STATIC_INIT_METHOD_NAME,
    UNKNOWN_FILE_NAME,
} from './Const';
import { EMPTY_STRING } from './ValueUtil';
import { ImportInfo } from '../model/ArkImport';
import { MethodParameter } from '../model/builder/ArkMethodBuilder';
import { IRInference } from './IRInference';
import { AbstractTypeExpr, KeyofTypeExpr, TypeQueryExpr } from '../base/TypeExpr';
import { SdkUtils } from './SdkUtils';
import { ModifierType } from '../model/ArkBaseModel';
import { Scene } from '../../Scene';
import { SignatureCanonicalizerRegistry } from './SignatureCanonicalizerRegistry';
import { signatureEquals } from './SignatureCanonicalizer';
import { TypeUtils } from '../../utils/TypeUtils';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'TypeInference');
const resolveUsesScratch: Value[] = [null as unknown as Value];
const inferVisited = new ArrayUnclearVisited();
// Builtin stub signatures carry FileSignature.DEFAULT whose fileName is UNKNOWN_FILE_NAME,
// so a single entry covers both unresolved references and builtin stubs.
const unknownFileName: string[] = [UNKNOWN_FILE_NAME];

const IS_ANY = (t: Type): boolean => t instanceof AnyType;
const IS_UNCLEAR_REF_OR_GENERIC = (t: Type): boolean => t instanceof UnclearReferenceType || t instanceof GenericType;
const CAN_RECURSE = (t: Type): boolean =>
    t instanceof ClassType ||
    t instanceof FunctionType ||
    t instanceof UnionType ||
    t instanceof IntersectionType ||
    t instanceof TupleType ||
    t instanceof ArrayType ||
    t instanceof AliasType ||
    t instanceof KeyofTypeExpr ||
    t instanceof TypeQueryExpr;

export class TypeInference {
    public static inferTypeInArkField(arkField: ArkField): void {
        const arkClass = arkField.getDeclaringArkClass();
        const stmts = arkField.getInitializer();
        const method =
            arkClass.getMethodWithName(INSTANCE_INIT_METHOD_NAME) ??
            arkClass.getMethodWithName(STATIC_INIT_METHOD_NAME) ??
            arkClass.getMethodWithName(CONSTRUCTOR_NAME);
        for (const stmt of stmts) {
            if (method) {
                this.resolveStmt(stmt, method);
            }
        }
        const beforeTypeID = arkField.getTypeID();
        if (!TypeUtils.isUnclear(beforeTypeID)) {
            return;
        }
        let rightTypeID: number | undefined;
        let fieldRef: ArkInstanceFieldRef | undefined;
        const lastStmt = stmts[stmts.length - 1];
        if (lastStmt instanceof ArkAssignStmt) {
            rightTypeID = lastStmt.getRightOp().getTypeID();
            if (lastStmt.getLeftOp() instanceof ArkInstanceFieldRef) {
                fieldRef = lastStmt.getLeftOp() as ArkInstanceFieldRef;
            }
        }
        let fieldTypeID: number | null = this.inferUnclearedTypeID(resolveChild(beforeTypeID), arkClass);
        if (fieldTypeID !== null) {
            arkField.getSignature().setTypeID(fieldTypeID);
            fieldRef?.graduateToFormal(arkField.getFieldSigID());
        } else if (rightTypeID && !TypeUtils.isUnclear(rightTypeID)) {
            arkField.getSignature().setTypeID(rightTypeID);
            fieldRef?.graduateToFormal(arkField.getFieldSigID());
        }
    }

    /**
     * Infer the canonical TypeID for a given unclear type.
     * @param leftOpType
     * @param declaringArkClass
     * @param visited
     * @param arkMethod - optional; propagated to unclear-name resolution so classes declared
     *        inside the method scope chain resolve deterministically (local-class lookup).
     * @returns
     */
    public static inferUnclearedTypeID(leftOpType: Type, declaringArkClass: ArkClass, visited?: UnclearVisited, arkMethod?: ArkMethod): number | null {
        if (visited !== undefined) {
            return this.inferUnclearedTypeWithVisited(leftOpType, declaringArkClass, visited, arkMethod);
        }
        const prevBase = inferVisited.enter();
        try {
            return this.inferUnclearedTypeWithVisited(leftOpType, declaringArkClass, inferVisited, arkMethod);
        } finally {
            inferVisited.leave(prevBase);
        }
    }

    private static inferUnclearedTypeWithVisited(
        leftOpType: Type,
        declaringArkClass: ArkClass,
        visited: UnclearVisited,
        arkMethod?: ArkMethod
    ): number | null {
        if (visited.has(leftOpType)) {
            return internChild(leftOpType);
        } else {
            visited.add(leftOpType);
        }
        if (leftOpType instanceof ClassType && unknownFileName.includes(leftOpType.getClassSignature().getDeclaringFileSignature().getFileName())) {
            const realTypes = leftOpType.getRealGenericTypes();
            const evolvedTypes = this.inferRealGenericTypes(realTypes, declaringArkClass);
            let newType = TypeInference.inferUnclearRefTypeIDByName(leftOpType.getClassSignature().getClassName(), declaringArkClass, arkMethod);
            if (newType !== null) {
                return internChild(this.replaceTypeWithReal(resolveChild(newType), evolvedTypes));
            }
            return null;
        }
        if (leftOpType instanceof TypeQueryExpr) {
            const evolvedTypes = this.inferRealGenericTypes(leftOpType.getGenerateTypes(), declaringArkClass);
            return TypeQueryExpr.getOrCreate(leftOpType.getOpValue(), leftOpType.getDeclaringKey(), evolvedTypes?.map(t => internChild(t)));
        }
        if (leftOpType instanceof TupleType) {
            const types = leftOpType.getTypes();
            const evolvedTypes = this.inferRealGenericTypes(types, declaringArkClass) ?? types;
            if (evolvedTypes !== types) {
                return TupleType.getOrCreate(evolvedTypes.map(t => internChild(t)), leftOpType.getReadonlyFlag());
            }
            return internChild(leftOpType);
        }
        if (leftOpType instanceof GenericType) {
            const evolved = this.inferGenericTypes([internChild(leftOpType)], declaringArkClass);
            return evolved[0];
        }
        if (leftOpType instanceof AnnotationNamespaceType) {
            return this.inferBaseTypeID(leftOpType.getOriginType(), declaringArkClass);
        }
        if (leftOpType instanceof UnclearReferenceType) {
            const evolvedTypeID = this.inferUnclearRefTypeID(leftOpType, declaringArkClass, arkMethod);
            if (evolvedTypeID !== null) {
                return evolvedTypeID;
            }
            return null;
        }
        return TypeInference.inferUnclearComplexType(leftOpType, declaringArkClass, visited, arkMethod);
    }

    private static inferUnclearComplexType(leftOpType: Type, declaringArkClass: ArkClass, visited: UnclearVisited, arkMethod?: ArkMethod): number | null {
        if (leftOpType instanceof UnionType || leftOpType instanceof IntersectionType || leftOpType instanceof TupleType) {
            const evolvedTypes: number[] = [...leftOpType.getTypeIDs()];
            let changed = false;
            for (let i = 0; i < evolvedTypes.length; i++) {
                const newTypeID = this.inferUnclearedTypeID(resolveChild(evolvedTypes[i]), declaringArkClass, visited, arkMethod);
                if (newTypeID !== null && newTypeID !== evolvedTypes[i]) {
                    evolvedTypes[i] = newTypeID;
                    changed = true;
                }
            }
            if (!changed) {
                return internChild(leftOpType);
            }
            if (leftOpType instanceof UnionType) {
                return UnionType.getOrCreate(evolvedTypes, leftOpType.getCurrTypeID());
            }
            if (leftOpType instanceof IntersectionType) {
                return IntersectionType.getOrCreate(evolvedTypes);
            }
            return TupleType.getOrCreate(evolvedTypes, leftOpType.getReadonlyFlag());
        }
        if (leftOpType instanceof ArrayType) {
            let baseTypeID = this.inferUnclearedTypeID(leftOpType.getBaseType(), declaringArkClass, visited, arkMethod);
            if (baseTypeID !== null && baseTypeID !== leftOpType.getBaseTypeID()) {
                return ArrayType.getOrCreate(baseTypeID, leftOpType.getDimension(), leftOpType.getReadonlyFlag());
            }
        }
        if (leftOpType instanceof AliasType) {
            const registry = SignatureCanonicalizerRegistry.getInstance();
            const defArkMethod = registry.getMethodBySig(leftOpType.getSignature().getDeclaringMethodSignature());
            const defArkClass = defArkMethod?.getDeclaringArkClass();
            const alignedInput = leftOpType.getLatestFromDeclaration();
            let baseTypeID = this.inferUnclearedTypeID(alignedInput.getOriginalType(), defArkClass ?? declaringArkClass, visited, defArkMethod);
            if (baseTypeID) {
                return AliasType.getOrCreate(alignedInput.getName(), baseTypeID, alignedInput.getSignature(), alignedInput.getGenericTypeIDs(),
                        alignedInput.getRealGenericTypeIDs()
                );
            }
        }
        if (leftOpType instanceof KeyofTypeExpr) {
            const baseTypeID = this.inferUnclearedTypeID(leftOpType.getOpType(), declaringArkClass, visited, arkMethod);
            if (baseTypeID) {
                return KeyofTypeExpr.getOrCreate(baseTypeID);
            }
        }
        return null;
    }

    public static inferTypeInMethod(arkMethod: ArkMethod): void {
        const arkClass = arkMethod.getDeclaringArkClass();
        const genericTypeIDs = arkMethod.getGenericTypeIDs();
        if (genericTypeIDs !== undefined && genericTypeIDs.length > 0) {
            arkMethod.setGenericTypeIDs(this.inferGenericTypes(genericTypeIDs, arkClass));
        }
        const signatures: MethodSignature[] = [];
        arkMethod.getDeclareSignatures()?.forEach(m => signatures.push(m));
        const impl = arkMethod.getImplementationSignature();
        if (impl) {
            signatures.push(impl);
        }
        signatures.forEach(s => {
            s.getMethodSubSignature()
                .getParameters()
                .forEach(p => {
                    this.inferParameterType(p, arkMethod);
                });
        });
        const body = arkMethod.getBody();
        if (!body) {
            signatures.forEach(s => this.inferSignatureReturnType(s, arkMethod));
            return;
        }
        body.getUsedGlobalsStorage()?.forEach((value, key) => {
            if (value instanceof GlobalRef && !value.getRef()) {
                const arkExport = ModelUtils.findGlobalRef(key, arkMethod);
                if (arkExport instanceof Local) {
                    const usedStmts = value.getUsedStmts();
                    for (let i = 0; i < usedStmts.length; i++) {
                        arkExport.addUsedStmt(usedStmts[i]);
                    }
                    value.setRef(arkExport);
                }
            }
        });
        const cfg = body.getCfg();
        cfg.forEachBlock(block => {
            for (const stmt of block.getStmts()) {
                this.resolveStmt(stmt, arkMethod);
            }
        });
        signatures.forEach(s => this.inferSignatureReturnType(s, arkMethod));
    }

    private static resolveStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        try {
            this.resolveTypeExprsInStmt(stmt, arkMethod);
            this.resolveExprsInStmt(stmt, arkMethod);
            this.resolveFieldRefsInStmt(stmt, arkMethod);
            this.resolveArkAssignStmt(stmt, arkMethod);
            this.resolveArkReturnStmt(stmt, arkMethod);
        } catch (e) {
            if (Logger.isWarnEnabled(logger)) {
                logger.warn('stmt is not correct: ' + stmt.toString());
            }
        }
    }

    /**
     * @Deprecated
     * @param arkMethod
     */
    public static inferSimpleTypeInMethod(arkMethod: ArkMethod): void {
        const body = arkMethod.getBody();
        if (!body) {
            logger.warn('empty body');
            return;
        }
        const cfg = body.getCfg();
        if (!cfg) {
            logger.warn('empty cfg');
            return;
        }
        cfg.forEachBlock(block => {
            for (const stmt of block.getStmts()) {
                TypeInference.inferSimpleTypeInStmt(stmt);
            }
        });
    }

    /**
     * infer type for Exprs in stmt which invoke method.
     * such as ArkInstanceInvokeExpr ArkStaticInvokeExpr ArkNewExpr
     */
    private static resolveExprsInStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        for (const expr of stmt.getExprs()) {
            const newExpr = expr.inferType(arkMethod);
            if (
                stmt.containsInvokeExpr() &&
                ((expr instanceof ArkInstanceInvokeExpr && newExpr instanceof ArkStaticInvokeExpr) || newExpr instanceof ArkPtrInvokeExpr)
            ) {
                stmt.replaceUse(expr, newExpr);
            }
        }
        if (stmt instanceof ArkAliasTypeDefineStmt && TypeUtils.isUnclear(stmt.getAliasType().getOriginalTypeID())) {
            const oldAliasType = stmt.getAliasType();
            const evolvedOriginalTypeID = stmt.getAliasTypeExpr().getTypeID();
            const evolvedAliasID = AliasType.getOrCreate(
                oldAliasType.getName(),
                evolvedOriginalTypeID,
                oldAliasType.getSignature(),
                oldAliasType.getGenericTypeIDs(),
                oldAliasType.getRealGenericTypeIDs()
            );
            const evolvedAlias = resolveChild(evolvedAliasID) as AliasType;
            evolvedAlias.setModifiers(oldAliasType.getModifiers());
            stmt.setAliasTypeID(evolvedAliasID);
            arkMethod.getBody()?.setAliasType(oldAliasType.getName(), evolvedAliasID, stmt);
        }
    }

    /**
     * infer value type for TypeExprs in stmt which specify the type such as TypeQueryExpr.
     * 演进写回按持有者分派：Local/GlobalRef 写自身，FieldRef 写其字段签名（签名层注册点）。
     */
    private static resolveTypeExprsInStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        for (const value of stmt.getDefAndUses()) {
            const valueTypeID = value.getTypeID();
            const valueType = resolveChild(valueTypeID);
            if (!(valueType instanceof AbstractTypeExpr)) {
                continue;
            }
            const evolvedTypeID = valueType.inferType(arkMethod);
            if (evolvedTypeID === valueTypeID) {
                continue;
            }
            if (value instanceof Local) {
                value.setTypeID(evolvedTypeID);
            } else if (value instanceof AbstractFieldRef) {
                value.getFieldSignature().setTypeID(evolvedTypeID);
            }
        }
    }

    /**
     * infer type for fieldRefs in stmt.
     */
    private static resolveFieldRefsInStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        while (resolveUsesScratch.length > 1) {
            resolveUsesScratch.pop();
        }
        stmt.getUses(resolveUsesScratch);
        for (let i = 1; i < resolveUsesScratch.length; i++) {
            const use = resolveUsesScratch[i];
            if (use instanceof AbstractRef) {
                this.processRef(use, stmt, arkMethod);
            }
        }
        const stmtDef = stmt.getDef();
        if (stmtDef && stmtDef instanceof AbstractRef) {
            if (
                arkMethod.getName() === INSTANCE_INIT_METHOD_NAME &&
                stmtDef instanceof ArkInstanceFieldRef &&
                stmtDef.getBase().getName() === THIS_NAME &&
                arkMethod.getDeclaringArkClass().isAnonymousClass() &&
                stmtDef.getFieldName().indexOf('.') === -1
            ) {
                return;
            }
            this.processRef(stmtDef, stmt, arkMethod, false);
        }
    }

    private static processRef(use: AbstractRef | ArkInstanceFieldRef, stmt: Stmt, arkMethod: ArkMethod, replaceUse: boolean = true): void {
        const fieldRef = use.inferType(arkMethod);
        if (fieldRef instanceof ArkStaticFieldRef && stmt instanceof ArkAssignStmt) {
            if (replaceUse) {
                stmt.replaceUse(use, fieldRef);
            } else {
                stmt.replaceDef(use, fieldRef);
            }
        } else if (use instanceof ArkInstanceFieldRef && fieldRef instanceof ArkArrayRef && stmt instanceof ArkAssignStmt) {
            const index = fieldRef.getIndex();
            if (index instanceof Constant && index.getTypeID() === StringType.getInstanceID()) {
                const local = this.getLocalFromMethodBody(index.getValue(), arkMethod);
                if (local) {
                    fieldRef.setIndex(local);
                }
            }
            if (replaceUse) {
                stmt.replaceUse(use, fieldRef);
            } else {
                stmt.replaceDef(use, fieldRef);
            }
        }
    }

    public static getLocalFromMethodBody(name: string, arkMethod: ArkMethod): Local | null {
        const local = arkMethod?.getBody()?.getLocalsStorage().get(name);
        if (local) {
            return local;
        }
        const globalRef = arkMethod?.getBody()?.getUsedGlobalsStorage()?.get(name);
        if (globalRef === undefined || !(globalRef instanceof GlobalRef)) {
            return null;
        }
        const ref = globalRef.getRef();
        if (ref !== null && ref instanceof Local) {
            return ref;
        }
        return null;
    }

    public static parseArkExport2TypeID(arkExport: ArkExport | undefined | null): number | null {
        if (!arkExport) {
            return null;
        }
        if (arkExport instanceof ArkClass) {
            return ClassType.getOrCreate(arkExport.getSignature(), arkExport.getGenericsTypeIDs());
        }
        if (arkExport instanceof ArkNamespace) {
            return AnnotationNamespaceType.getOrCreate(arkExport.getSignature());
        }
        if (arkExport instanceof ArkMethod) {
            const genericTypeIDs = arkExport.getGenericTypeIDs();
            if (genericTypeIDs === undefined || genericTypeIDs.length === 0) {
                return arkExport.getSignature().getFunctionTypeID();
            }
            return FunctionType.getOrCreate(arkExport.getSignature(), genericTypeIDs);
        }
        if (arkExport instanceof Local) {
            const typeID = arkExport.getTypeID();
            if (typeID === UnknownType.getInstanceID() || resolveChild(typeID) instanceof UnclearReferenceType) {
                return null;
            }
            return typeID;
        }
        if (arkExport instanceof AliasType) {
            return internChild(arkExport);
        }
        return null;
    }

    /** @deprecated Use {@link parseArkExport2TypeID}; retained for downstream API compatibility. */
    public static parseArkExport2Type(arkExport: ArkExport | undefined | null): Type | null {
        const typeID = this.parseArkExport2TypeID(arkExport);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link inferUnclearedTypeID}; retained for downstream API compatibility. */
    public static inferUnclearedType(leftOpType: Type, declaringArkClass: ArkClass, visited?: UnclearVisited, arkMethod?: ArkMethod): Type | null {
        const typeID = this.inferUnclearedTypeID(leftOpType, declaringArkClass, visited, arkMethod);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link buildTypeIDFromStr}; retained for downstream API compatibility. */
    public static buildTypeFromStr(typeStr: string): Type {
        return resolveChild(this.buildTypeIDFromStr(typeStr));
    }

    /** @deprecated Use {@link inferReturnTypeID}; retained for downstream API compatibility. */
    public static inferReturnType(arkMethod: ArkMethod): Type | null {
        const typeID = this.inferReturnTypeID(arkMethod);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link inferUnclearRefTypeID}; retained for downstream API compatibility. */
    public static inferUnclearRefType(urType: UnclearReferenceType, arkClass: ArkClass, arkMethod?: ArkMethod): Type | null {
        const typeID = this.inferUnclearRefTypeID(urType, arkClass, arkMethod);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link inferUnclearRefTypeIDByName}; retained for downstream API compatibility. */
    public static inferUnclearRefName(refName: string, arkClass: ArkClass, arkMethod?: ArkMethod): Type | null {
        const typeID = this.inferUnclearRefTypeIDByName(refName, arkClass, arkMethod);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link inferBaseTypeID}; retained for downstream API compatibility. */
    public static inferBaseType(baseName: string, arkClass: ArkClass): Type | null {
        const typeID = this.inferBaseTypeID(baseName, arkClass);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link inferBaseTypeIDs}; retained for downstream API compatibility. */
    public static inferBaseTypes(baseName: string, arkClass: ArkClass): Type[] {
        return this.inferBaseTypeIDs(baseName, arkClass).map(id => resolveChild(id));
    }

    /** @deprecated Use {@link inferTypeIDByName}; retained for downstream API compatibility. */
    public static inferTypeByName(typeName: string, arkClass: ArkClass): Type | null {
        const typeID = this.inferTypeIDByName(typeName, arkClass);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link getTypeIDByGlobalName}; retained for downstream API compatibility. */
    public static getTypeByGlobalName(globalName: string, arkMethod: ArkMethod): Type | null {
        const typeID = this.getTypeIDByGlobalName(globalName, arkMethod);
        return typeID === null ? null : resolveChild(typeID);
    }

    /** @deprecated Use {@link isTypeIDCanBeOverride}; retained for downstream API compatibility. */
    public static isTypeCanBeOverride(type: Type): boolean {
        return this.isTypeIDCanBeOverride(internChild(type));
    }

    /**
     * infer and pass type for ArkAssignStmt right and left
     * @param stmt
     * @param arkMethod
     */
    public static resolveArkAssignStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        if (!(stmt instanceof ArkAssignStmt)) {
            return;
        }
        const arkClass = arkMethod.getDeclaringArkClass();
        const rightOp = stmt.getRightOp();
        if (rightOp instanceof Local && rightOp.getTypeID() === UnknownType.getInstanceID()) {
            IRInference.inferLocal(rightOp, arkMethod);
        }
        const rightTypeID = rightOp.getTypeID();
        const rightType = resolveChild(rightTypeID);
        if (TypeUtils.isUnclear(rightTypeID)) {
            const evolvedTypeID = this.inferUnclearedTypeID(rightType, arkClass, new Set(), arkMethod);
            if (evolvedTypeID !== null) {
                this.setValueTypeID(rightOp, evolvedTypeID);
            }
        }
        TypeInference.resolveLeftOp(stmt, arkClass, rightType, arkMethod);
    }

    private static resolveLeftOp(stmt: ArkAssignStmt, arkClass: ArkClass, rightType: Type, arkMethod: ArkMethod): void {
        let leftTypeID = this.inferLeftOpType(stmt, arkClass, rightType, arkMethod);
        const leftOp = stmt.getLeftOp();
        if (leftTypeID !== null && !TypeUtils.isUnclear(leftTypeID)) {
            this.setValueTypeID(leftOp, leftTypeID);
            if (leftOp instanceof Local) {
                let localDef = ModelUtils.findDeclaredLocal(leftOp, arkMethod);
                if (localDef && TypeUtils.isUnclear(localDef.getTypeID())) {
                    localDef.setTypeID(leftTypeID);
                }
            }
            if (rightType) {
                IRInference.inferRightWithSdkType(resolveChild(leftTypeID), rightType, arkClass);
            }
            if (leftOp instanceof AbstractFieldRef) {
                const declaringSignature = leftOp.getFieldSignature().getDeclaringSignature();
                if (declaringSignature instanceof NamespaceSignature && declaringSignature.getNamespaceName() === GLOBAL_THIS_NAME) {
                    SdkUtils.computeGlobalThis(leftOp, arkMethod);
                }
            }
        }
    }

    private static inferLeftOpType(stmt: ArkAssignStmt, arkClass: ArkClass, rightType: Type, arkMethod: ArkMethod): number | null {
        const leftOp = stmt.getLeftOp();
        const leftTypeID: number = leftOp.getTypeID();
        const leftType = resolveChild(leftTypeID);
        const rightTypeID: number = internChild(rightType);
        if (TypeUtils.isUnclear(leftTypeID)) {
            const newLeftTypeID = this.inferUnclearedTypeID(leftType, arkClass, new Set(), arkMethod);
            if (newLeftTypeID !== null) {
                return newLeftTypeID;
            }
            if (!TypeUtils.isUnclear(rightTypeID)) {
                return rightTypeID;
            }
            return null;
        }
        if (leftOp instanceof Local && leftOp.getName() === THIS_NAME) {
            const thisLocal = IRInference.inferThisLocal(arkMethod);
            if (thisLocal) {
                stmt.setLeftOp(thisLocal);
                return null;
            }
            return rightTypeID;
        }
        if (
            leftType instanceof FunctionType &&
            !TypeUtils.isUnclear(rightTypeID) &&
            leftType.getMethodSignature().getMethodSubSignature().getMethodName().startsWith(ANONYMOUS_METHOD_PREFIX)
        ) {
            return rightTypeID;
        }
        return null;
    }

    public static setValueType(value: Value, type: Type): void {
        if (value instanceof Local || value instanceof ArkParameterRef) {
            value.setType(type);
        } else if (value instanceof AbstractFieldRef) {
            value.getFieldSignature().setType(type);
        }
    }

    public static setValueTypeID(value: Value, typeID: number): void {
        if (value instanceof Local || value instanceof ArkParameterRef) {
            value.setTypeID(typeID);
        } else if (value instanceof AbstractFieldRef) {
            value.getFieldSignature().setTypeID(typeID);
        }
    }

    public static isUnclearType(type: Type | null | undefined): boolean {
        // Thin delegate to the polymorphic Type.isUnclear() (each subclass owns its own criteria).
        // Null/undefined inputs stay unclear.
        return type === null || type === undefined ? true : type.isUnclear();
    }

    // This is the temporal function to check Type recursively and can be removed after typeInfer supports multiple candidate types.
    public static checkType(type: Type, check: (t: Type) => boolean, visited?: UnclearVisited): boolean {
        if (visited !== undefined) {
            if (visited.has(type)) {
                return false;
            }
            visited.add(type);
        } else if (!CAN_RECURSE(type)) {
            return check(type);
        }
        if (check(type)) {
            return true;
        }
        if (visited !== undefined) {
            return this.checkTypeRecursion(type, check, visited);
        }
        const prevBase = inferVisited.enter();
        inferVisited.add(type);
        try {
            return this.checkTypeRecursion(type, check, inferVisited);
        } finally {
            inferVisited.leave(prevBase);
        }
    }

    private static checkTypeRecursion(type: Type, check: (t: Type) => boolean, visited: UnclearVisited): boolean {
        if (type instanceof ClassType || type instanceof FunctionType) {
            const realGenericTypes = type.getRealGenericTypes();
            if (realGenericTypes !== undefined) {
                for (let i = 0; i < realGenericTypes.length; i++) {
                    if (this.checkType(realGenericTypes[i], check, visited)) {
                        return true;
                    }
                }
            }
            return false;
        } else if (type instanceof UnionType || type instanceof IntersectionType || type instanceof TupleType) {
            const types = type.getTypes();
            for (let i = 0; i < types.length; i++) {
                if (this.checkType(types[i], check, visited)) {
                    return true;
                }
            }
            return false;
        } else if (type instanceof ArrayType) {
            return this.checkType(type.getBaseType(), check, visited);
        } else if (type instanceof AliasType) {
            return this.checkType(type.getOriginalType(), check, visited);
        } else if (type instanceof KeyofTypeExpr) {
            return this.checkType(type.getOpType(), check, visited);
        } else if (type instanceof TypeQueryExpr) {
            return this.checkType(type.getType(), check, visited);
        }
        return false;
    }

    public static inferSimpleTypeInStmt(stmt: Stmt): void {
        if (stmt instanceof ArkAssignStmt) {
            const leftOp = stmt.getLeftOp();
            if (leftOp instanceof Local) {
                if (leftOp.getTypeID() === UnknownType.getInstanceID()) {
                    const rightOp = stmt.getRightOp();
                    leftOp.setTypeID(rightOp.getTypeID());
                }
            }
        }
    }

    /** Build a canonical TypeID from a simple keyword type string. */
    public static buildTypeIDFromStr(typeStr: string): number {
        switch (typeStr) {
            case BOOLEAN_KEYWORD:
                return BooleanType.getInstanceID();
            case NUMBER_KEYWORD:
                return NumberType.getInstanceID();
            case STRING_KEYWORD:
                return StringType.getInstanceID();
            case UNDEFINED_KEYWORD:
                return UndefinedType.getInstanceID();
            case NULL_KEYWORD:
                return NullType.getInstanceID();
            case ANY_KEYWORD:
                return AnyType.getInstanceID();
            case VOID_KEYWORD:
                return VoidType.getInstanceID();
            case NEVER_KEYWORD:
                return NeverType.getInstanceID();
            case BIGINT_KEYWORD:
                return BigIntType.getInstanceID();
            case 'RegularExpression': {
                const classSignature = Builtin.REGEXP_CLASS_SIGNATURE;
                return ClassType.getOrCreate(classSignature);
            }
            default:
                return UnclearReferenceType.getOrCreate(typeStr);
        }
    }

    public static inferValueType(value: Value, arkMethod: ArkMethod): Type | null {
        if (value instanceof ArkInstanceFieldRef || value instanceof ArkInstanceInvokeExpr) {
            this.inferValueType(value.getBase(), arkMethod);
        }
        if (value instanceof AbstractRef || value instanceof AbstractExpr || value instanceof Local) {
            value.inferType(arkMethod);
        }
        return value.getType();
    }

    public static inferParameterType(param: MethodParameter, arkMethod: ArkMethod): void {
        const pTypeID = param.getTypeID();
        const pType = resolveChild(pTypeID);
        const arkClass = arkMethod.getDeclaringArkClass();
        let typeID: number | null = null;
        if (pType instanceof AbstractTypeExpr) {
            const evolvedTypeID = pType.inferType(arkMethod);
            if (evolvedTypeID !== pTypeID) {
                param.setTypeID(evolvedTypeID);
            }
        } else if (param.getName() === 'value' && arkClass.hasComponentDecorator() && arkMethod.getName() === CONSTRUCTOR_NAME) {
            typeID = this.parseArkExport2TypeID(arkClass);
        } else {
            typeID = TypeInference.inferUnclearedTypeID(pType, arkClass);
        }
        if (typeID !== null) {
            param.setTypeID(typeID);
        }
    }

    public static inferSignatureReturnType(oldSignature: MethodSignature, arkMethod: ArkMethod): void {
        if (oldSignature.getMethodSubSignature().getMethodName() === CONSTRUCTOR_NAME) {
            const newReturnTypeID = ClassType.getOrCreate(oldSignature.getDeclaringClassSignature());
            oldSignature.getMethodSubSignature().setReturnTypeID(newReturnTypeID);
            return;
        }

        const currReturnTypeID = oldSignature.getReturnTypeID();
        if (!TypeUtils.isUnclear(currReturnTypeID)) {
            return;
        }

        const currReturnType = resolveChild(currReturnTypeID);

        if (currReturnType instanceof AbstractTypeExpr) {
            const evolvedTypeID = currReturnType.inferType(arkMethod);
            if (evolvedTypeID !== currReturnTypeID) {
                oldSignature.getMethodSubSignature().setReturnTypeID(evolvedTypeID);
            }
            return;
        }

        if (currReturnType instanceof ArrayType) {
            const baseTypeID = currReturnType.getBaseTypeID();
            const baseType = resolveChild(baseTypeID);
            if (baseType instanceof AbstractTypeExpr) {
                const evolvedBaseID = baseType.inferType(arkMethod);
                if (evolvedBaseID !== baseTypeID) {
                    const evolvedArrayTypeID = ArrayType.getOrCreate(evolvedBaseID, currReturnType.getDimension(), currReturnType.getReadonlyFlag());
                    oldSignature.getMethodSubSignature().setReturnTypeID(evolvedArrayTypeID);
                }
                return;
            }
        }

        const newReturnTypeID = this.inferUnclearedTypeID(currReturnType, arkMethod.getDeclaringArkClass());
        if (newReturnTypeID !== null) {
            oldSignature.getMethodSubSignature().setReturnTypeID(newReturnTypeID);
        }
    }

    public static inferReturnTypeID(arkMethod: ArkMethod): number | null {
        let firstTypeID: number | undefined;
        let typeIDSet: Set<number> | undefined;
        const collect = (evolvedID: number): void => {
            if (typeIDSet !== undefined) {
                typeIDSet.add(evolvedID);
            } else if (firstTypeID === undefined) {
                firstTypeID = evolvedID;
            } else {
                typeIDSet = new Set<number>([firstTypeID, evolvedID]);
            }
        };
        for (const returnValue of arkMethod.getReturnValues()) {
            const type = returnValue.getType();
            const memberIDs = type instanceof UnionType ? type.flatTypeIDs() : [returnValue.getTypeID()];
            for (const memberID of memberIDs) {
                const evolvedID = TypeInference.upgradeRetiredType(memberID);
                if (!TypeUtils.isUnclear(evolvedID)) {
                    collect(evolvedID);
                }
            }
        }
        let returnTypeID: number;
        if (typeIDSet !== undefined) {
            returnTypeID = UnionType.getOrCreate([...typeIDSet]);
        } else {
            returnTypeID = firstTypeID !== undefined ? firstTypeID : VoidType.getInstanceID();
        }

        // If the method is async and the return type is not Promise, wrap it with Promise
        if (arkMethod.containsModifier(ModifierType.ASYNC)) {
            const returnType = resolveChild(returnTypeID);
            if (!(returnType instanceof ClassType) || returnType.getClassSignature().getClassName() !== PROMISE) {
                const promise = SdkUtils.getSdkGlobal(PROMISE);
                if (promise instanceof ArkClass) {
                    return ClassType.getOrCreate(promise.getSignature(), [returnTypeID]);
                }
            }
        }
        return returnTypeID;
    }

    /**
     * @deprecated 请改用 {@link inferGenericTypes}——ID 形态演进（返回 TypeID 数组），省实例反查。
     * 演进泛形参组的 default/constraint（unclear → clear）。非变异：演进元素经工厂构造新 GenericType，
     * 返回演进后数组（任一元素演进时为新数组，否则返回原数组引用）。持有者（ArkClass/ArkMethod 的
     * genericTypes）由调用方接返回值写回——原位 setDefaultType/setConstraint 会变异 canonical 实例的身份字段（TY4）。
     */
    public static inferGenericType(types: GenericType[] | undefined, arkClass: ArkClass): GenericType[] | undefined {
        if (!types) {
            return undefined;
        }
        let changed = false;
        const evolved = types.map(type => {
            let defaultTypeID = type.getDefaultTypeID();
            if (defaultTypeID && TypeUtils.isUnclear(defaultTypeID)) {
                const defaultType = resolveChild(defaultTypeID);
                const newDefaultTypeID = TypeInference.inferUnclearedTypeID(defaultType, arkClass);
                if (newDefaultTypeID && newDefaultTypeID !== defaultTypeID) {
                    defaultTypeID = newDefaultTypeID;
                    changed = true;
                }
            }
            let constraintID = type.getConstraintID();
            if (constraintID && TypeUtils.isUnclear(constraintID)) {
                const constraint = resolveChild(constraintID);
                const newConstraintID = TypeInference.inferUnclearedTypeID(constraint, arkClass);
                if (newConstraintID && newConstraintID !== constraintID) {
                    constraintID = newConstraintID;
                    changed = true;
                }
            }
            if (defaultTypeID === type.getDefaultTypeID() && constraintID === type.getConstraintID()) {
                return type;
            }
            return resolveChild(GenericType.getOrCreate(type.getName(), defaultTypeID, constraintID, type.getIndex())) as GenericType;
        });
        return changed ? evolved : types;
    }

    /**
     * 演进泛形参组的 default/constraint（unclear → clear），由调用方负责接返回值写回。
     */
    public static inferGenericTypes(typeIDs: number[], arkClass: ArkClass): number[] {
        let evolved: number[] = typeIDs;
        for (let index = 0; index < evolved.length; index++) {
            let changed = false;
            const genericType = resolveChild(evolved[index]) as GenericType;
            let defaultTypeID = genericType.getDefaultTypeID();
            if (defaultTypeID && TypeUtils.isUnclear(defaultTypeID)) {
                const newDefaultTypeID = TypeInference.inferUnclearedTypeID(resolveChild(defaultTypeID), arkClass);
                if (newDefaultTypeID && newDefaultTypeID !== defaultTypeID) {
                    defaultTypeID = newDefaultTypeID;
                    changed = true;
                }
            }
            let constraintID = genericType.getConstraintID();
            if (constraintID && TypeUtils.isUnclear(constraintID)) {
                const newConstraintID = TypeInference.inferUnclearedTypeID(resolveChild(constraintID), arkClass);
                if (newConstraintID && newConstraintID !== constraintID) {
                    constraintID = newConstraintID;
                    changed = true;
                }
            }
            if (changed) {
                evolved[index] = GenericType.getOrCreate(genericType.getName(), defaultTypeID, constraintID, genericType.getIndex());
            }
        }
        return evolved;
    }

    /**
     * Infer the canonical TypeID for a given {@link UnclearReferenceType}.
     * @param urType
     * @param arkClass
     * @param arkMethod
     * @returns
     */
    public static inferUnclearRefTypeID(urType: UnclearReferenceType, arkClass: ArkClass, arkMethod?: ArkMethod): number | null {
        const realTypes = urType.getRealGenericTypes();
        const evolvedTypes = this.inferRealGenericTypes(realTypes, arkClass);
        if (urType.getName() === Builtin.ARRAY && evolvedTypes !== undefined && evolvedTypes.length > 0) {
            return ArrayType.getOrCreate(internChild(evolvedTypes[0]), 1);
        }
        const typeID = this.inferUnclearRefTypeIDByName(urType.getName(), arkClass, arkMethod);
        if (typeID !== null) {
            const type = resolveChild(typeID);
            const latest = type instanceof AliasType ? type.getLatestFromDeclaration() : type;
            return internChild(this.replaceTypeWithReal(latest, evolvedTypes));
        }
        // 名字解析失败时实参演进不丢弃（旧世界靠共享数组原位写穿传播——非变异化后需显式带回）：
        // 返回演进实参的同壳类型，供持有者保留已推进的部分结果；完全无演进才返回 null。
        if (evolvedTypes !== undefined && evolvedTypes !== realTypes) {
            return UnclearReferenceType.getOrCreate(urType.getName(), evolvedTypes.map(t => internChild(t)));
        }
        return null;
    }

    /**
     * Resolve the canonical TypeID for a given unclear reference type name.
     * @param refName
     * @param arkClass
     * @param arkMethod - optional; when provided, classes declared inside the method
     *        scope chain are resolved first (deterministic local-class lookup) before
     *        the generic file-level name search.
     * @returns
     */
    public static inferUnclearRefTypeIDByName(refName: string, arkClass: ArkClass, arkMethod?: ArkMethod): number | null {
        if (!refName) {
            return null;
        }
        if (refName.indexOf('.') < 0 && refName.indexOf(':') < 0 && refName.indexOf('-') < 0 && refName.indexOf('<') < 0) {
            return this.inferFirstNameType(refName, false, arkClass, arkMethod);
        }
        //split and iterate to infer each type. In C++, the operators used to access members also include :: and ->
        const singleNames = refName.indexOf(':') < 0 && refName.indexOf('-') < 0 ? refName.split('.') : refName.split(/\.|::|->/);
        let typeID: number | null = null;
        for (let i = 0; i < singleNames.length; i++) {
            const singleName = singleNames[i];
            let genericName: string = EMPTY_STRING;
            let name: string;
            const openIdx = singleName.indexOf('<');
            const closeIdx = singleName.lastIndexOf('>');
            if (openIdx >= 0 && closeIdx - openIdx >= 2) {
                name = singleName.slice(0, openIdx) + singleName.slice(closeIdx + 1);
                genericName = singleName.slice(openIdx + 1, closeIdx);
            } else {
                name = singleName;
            }
            if (i === 0) {
                typeID = this.inferFirstNameType(name, singleNames.length > 1, arkClass, arkMethod);
            } else if (typeID !== null) {
                typeID = this.inferFieldType(resolveChild(typeID), name, arkClass)?.[1] ?? null;
            }
            if (typeID === null) {
                return null;
            }
            if (genericName === EMPTY_STRING) {
                continue;
            }
            const realTypes = genericName.split(',').map(generic => {
                const realType = this.inferUnclearRefTypeIDByName(generic, arkClass, arkMethod);
                return realType ?? UnclearReferenceType.getOrCreate(generic);
            });
            const type = resolveChild(typeID);
            if (type instanceof ClassType) {
                typeID = ClassType.getOrCreate(type.getClassSignature(), realTypes);
            } else if (type instanceof FunctionType) {
                typeID = FunctionType.getOrCreate(type.getMethodSignature(), realTypes);
            }
        }
        return typeID;
    }

    /** 首段名解析：方法作用域链局部类优先（确定性查找），未命中回落限定名/单名的通用解析。 */
    private static inferFirstNameType(name: string, isQualifiedName: boolean, arkClass: ArkClass, arkMethod?: ArkMethod): number | null {
        if (arkMethod) {
            // Local-class references resolve deterministically along the method
            // scope chain before falling back to the file-level name search.
            const localClass = ModelUtils.findLocalClassInMethodChain(name, arkMethod);
            if (localClass) {
                return ClassType.getOrCreate(localClass.getSignature());
            }
        }
        return isQualifiedName ? this.inferBaseTypeID(name, arkClass) : this.inferTypeIDByName(name, arkClass);
    }

    /**
     * Find out the original object and type for a given base type and the field name.
     * It returns an array with 2 items, original object and original type.
     * The original object is null if there is no object, or it failed to find the object.
     * The original type is null if it failed to infer the type.
     * @param baseType
     * @param fieldName
     * @param declareClass
     * @returns
     */
    public static inferFieldType(baseType: Type, fieldName: string, declareClass: ArkClass): [any, number] | null {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        if (baseType instanceof AliasType) {
            baseType = baseType.getOriginalType();
        } else if (baseType instanceof UnionType && !baseType.getCurrType().isUnclear()) {
            // narrowing 快路径：currType 非默认（UnknownType 恒 truthy——须按 unclear 判定）时直取收窄类型。
            baseType = baseType.getCurrType();
        }
        let propertyAndType: [any, number] | null = null;
        if (baseType instanceof ClassType) {
            if (
                fieldName === Builtin.ITERATOR_RESULT_VALUE &&
                baseType.getClassSigID() === -1 &&
                baseType.getClassSignature().getClassName() === Builtin.ITERATOR_RESULT
            ) {
                const typeIDs = baseType.getRealGenericTypeIDs();
                if (typeIDs && typeIDs.length > 0) {
                    return [null, typeIDs[0]];
                }
                return null;
            }
            propertyAndType = this.inferClassFieldType(declareClass, baseType, fieldName);
        } else if (baseType instanceof ArrayType) {
            propertyAndType = this.inferArrayFieldType(declareClass, fieldName);
        } else if (baseType instanceof AnnotationNamespaceType) {
            const namespace = registry.getNamespaceBySig(baseType.getNamespaceSignature());
            if (namespace) {
                // 多实体探测：跨文件同名 ns（Intl 系）的后续文件实体持有该文件声明的成员
                const property = ModelUtils.findPropertyInNamespaces(fieldName, namespace);
                const propertyTypeID = this.parseArkExport2TypeID(property);
                if (propertyTypeID !== null) {
                    propertyAndType = [property, propertyTypeID];
                }
            }
        } else {
            if (Logger.isWarnEnabled(logger)) {
                logger.warn('infer unclear reference type fail: ' + fieldName);
            }
        }
        return propertyAndType;
    }

    private static inferClassFieldType(declareClass: ArkClass, baseType: ClassType, fieldName: string): [any, number] | null {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const arkClass = registry.getClassBySig(baseType.getClassSignature());
        if (!arkClass) {
            return null;
        }
        let property = ModelUtils.findPropertyInClass(fieldName, arkClass);
        let ownerClass = arkClass;
        if (!property) {
            // 多实体探测：字段在同名其他全局实体（跨文件 interface 增补 / var 构造器
            // 侧类）上时逐实体查找——命中者签名自然归属真实声明类（等价旧 copyMembers
            // 合并的成员可见性，但成员物理留在声明类）。
            for (const e of SdkUtils.getSdkGlobalMemberClasses(arkClass.getName())) {
                if (e === arkClass) {
                    continue;
                }
                property = ModelUtils.findPropertyInClass(fieldName, e);
                if (property) {
                    ownerClass = e;
                    break;
                }
            }
        }
        // ns 兄弟类探测：跨文件同名 namespace（Intl 系）中，后续文件的同名类持有
        // 该文件声明的成员（等价旧 copyNamespace 互拷的可见性）。
        if (!property) {
            for (const sibling of SdkUtils.getNamespacedSiblingClasses(arkClass)) {
                property = ModelUtils.findPropertyInClass(fieldName, sibling);
                if (property) {
                    ownerClass = sibling;
                    break;
                }
            }
        }
        let propertyTypeID: number | null = null;
        if (property instanceof ArkField) {
            if (ownerClass.getCategory() === ClassCategory.ENUM) {
                propertyTypeID = this.getEnumValueType(property);
            } else {
                this.repairFieldType(property, ownerClass);
                propertyTypeID = internChild(this.replaceTypeWithReal(property.getType(), baseType.getRealGenericTypes()));
            }
        } else if (property) {
            propertyTypeID = this.parseArkExport2TypeID(property);
        }
        if (propertyTypeID !== null) {
            return [property, propertyTypeID];
        } else if (arkClass.isAnonymousClass()) {
            const fieldTypeID = this.inferUnclearRefTypeIDByName(fieldName, arkClass);
            return fieldTypeID !== null ? [null, fieldTypeID] : null;
        }
        return null;
    }

    private static repairFieldType(property: ArkField, arkClass: ArkClass): void {
        const propertyTypeID = property.getTypeID();
        if (TypeUtils.isUnclear(propertyTypeID)) {
            const newTypeID = TypeInference.inferUnclearedTypeID(resolveChild(propertyTypeID), arkClass);
            if (newTypeID !== null) {
                property.getSignature().setTypeID(newTypeID);
            }
        }
    }

    public static getEnumValueType(property: ArkField): number | null {
        if (property.getCategory() !== FieldCategory.ENUM_MEMBER) {
            return null;
        }
        const typeID = property.getTypeID();
        if (resolveChild(typeID) instanceof EnumValueType) {
            return typeID;
        }
        const initStmts = property.getInitializer();
        const lastStmt = initStmts[initStmts.length - 1];
        let constant;
        if (lastStmt instanceof ArkAssignStmt) {
            const rightOp = lastStmt.getRightOp();
            constant = rightOp instanceof Constant ? rightOp : new Constant('unknown', rightOp.getTypeID());
        }
        const enumValueTypeID = EnumValueType.getOrCreate(property.getSignature(), constant);
        property.getSignature().setTypeID(enumValueTypeID);
        return enumValueTypeID;
    }

    private static inferArrayFieldType(declareClass: ArkClass, fieldName: string): [ArkField, number] | null {
        const arrayClass = SdkUtils.getSdkGlobal(Builtin.ARRAY);
        if (arrayClass instanceof ArkClass) {
            const property = ModelUtils.findPropertyInClass(fieldName, arrayClass);
            if (property instanceof ArkField) {
                return [property, property.getTypeID()];
            }
            return null;
        }
        return null;
    }

    /**
     * Resolve the canonical TypeID for a given base name.
     * @param baseName
     * @param arkClass
     * @returns
     */
    public static inferBaseTypeID(baseName: string, arkClass: ArkClass): number | null {
        if (SUPER_NAME === baseName) {
            return this.parseArkExport2TypeID(arkClass.getSuperClass());
        } else if (DEFAULT === baseName) {
            return this.parseArkExport2TypeID(arkClass.getDeclaringArkFile().getExportInfoBy(DEFAULT)?.getArkExport());
        }
        let arkExport: ArkExport | null =
            ModelUtils.findSymbolInFileWithName(baseName, arkClass) ?? ModelUtils.getArkExportInImportInfoWithName(baseName, arkClass.getDeclaringArkFile());
        if (!arkExport && !arkClass.getDeclaringArkFile().getImportInfoBy(baseName)) {
            arkExport = SdkUtils.getSdkGlobal(baseName);
        }
        return this.parseArkExport2TypeID(arkExport);
    }

    /**
     * Multi-candidate variant of {@link inferBaseTypeID}: expands the SDK-global tier
     * into ALL entities registered under the name (same-name multi-declaration, e.g.
     * `interface Object` + `declare var Object: ObjectConstructor`, or an interface
     * augmented across lib.es20XX files). Member resolution should probe each
     * candidate until a member is found — the hit entity's signature carries the
     * real declaring file. The file-local / import tiers stay single-valued (they
     * resolve to one symbol by scope semantics).
     */
    public static inferBaseTypeIDs(baseName: string, arkClass: ArkClass): number[] {
        if (SUPER_NAME === baseName) {
            const t = this.parseArkExport2TypeID(arkClass.getSuperClass());
            return t ? [t] : [];
        } else if (DEFAULT === baseName) {
            const t = this.parseArkExport2TypeID(arkClass.getDeclaringArkFile().getExportInfoBy(DEFAULT)?.getArkExport());
            return t ? [t] : [];
        }
        let arkExport: ArkExport | null =
            ModelUtils.findSymbolInFileWithName(baseName, arkClass) ?? ModelUtils.getArkExportInImportInfoWithName(baseName, arkClass.getDeclaringArkFile());
        if (arkExport) {
            const t = this.parseArkExport2TypeID(arkExport);
            return t ? [t] : [];
        }
        if (arkClass.getDeclaringArkFile().getImportInfoBy(baseName)) {
            return [];
        }
        const types: number[] = [];
        for (const entity of SdkUtils.getSdkGlobals(baseName)) {
            const t = this.parseArkExport2TypeID(entity);
            if (t) {
                types.push(t);
            }
        }
        return types;
    }

    public static inferTypeIDByName(typeName: string, arkClass: ArkClass): number | null {
        //look up from declared file, if not found then from imports
        const declaredArkFile = arkClass.getDeclaringArkFile();
        let arkExport: ArkExport | null =
            ModelUtils.findSymbolInFileWithName(typeName, arkClass, true) ?? ModelUtils.getArkExportInImportInfoWithName(typeName, declaredArkFile);
        //if not found or local in built-in then look up global in sdks
        if (
            (!arkExport || (arkExport instanceof Local && declaredArkFile.getProjectName() === SdkUtils.BUILT_IN_NAME)) &&
            !declaredArkFile.getImportInfoBy(typeName)
        ) {
            const globalVal = SdkUtils.getSdkGlobal(typeName);
            if (globalVal) {
                arkExport = globalVal;
            }
        }
        const typeID = this.parseArkExport2TypeID(arkExport);
        if (typeID !== null) {
            const type = resolveChild(typeID);
            if (type instanceof ClassType || type instanceof AliasType) {
                return typeID;
            }
        }

        return arkClass.getGenericTypeIDWithName(typeName) ?? null;
    }

    public static getTypeIDByGlobalName(globalName: string, arkMethod: ArkMethod): number | null {
        const arkExport: ArkExport | null = SdkUtils.getSdkGlobal(globalName);
        return this.parseArkExport2TypeID(arkExport);
    }

    /**
     * Evolve unclear members of a generic-argument array. Returns the evolved array (a new
     * array when any member evolved, otherwise the input reference). The input array is also
     * updated in place for non-ID-internalized holders (e.g. TypeQueryExpr.generateTypes)
     * whose getter still exposes the internal array; ID-internalized getters return copies
     * on which the in-place write is a no-op — callers holding such copies must use the
     * return value.
     */
    public static inferRealGenericTypes(realTypes: Type[] | undefined, arkClass: ArkClass): Type[] | undefined {
        if (!realTypes) {
            return undefined;
        }
        const evolved: Type[] = [...realTypes];
        let changed = false;
        for (let i = 0; i < evolved.length; i++) {
            const mayType = evolved[i];
            if (this.isUnclearType(mayType)) {
                const newTypeID = this.inferUnclearedTypeID(mayType, arkClass);
                if (newTypeID !== null && newTypeID !== internChild(mayType)) {
                    evolved[i] = resolveChild(newTypeID);
                    changed = true;
                }
            }
        }
        if (changed) {
            for (let i = 0; i < evolved.length; i++) {
                realTypes[i] = evolved[i];
            }
            return evolved;
        }
        return realTypes;
    }

    public static inferDynamicImportType(from: string, arkClass: ArkClass): Type | null {
        const importInfo = new ImportInfo();
        importInfo.setNameBeforeAs(ALL);
        importInfo.setImportClauseName(ALL);
        importInfo.setImportFrom(from);
        importInfo.setDeclaringArkFile(arkClass.getDeclaringArkFile());
        const typeID = TypeInference.parseArkExport2TypeID(importInfo.getLazyExportInfo()?.getArkExport());
        if (typeID !== null) {
            const promise = arkClass.getDeclaringArkFile().getScene().getSdkGlobal(PROMISE);
            if (promise instanceof ArkClass) {
                return resolveChild(ClassType.getOrCreate(promise.getSignature(), [typeID]));
            }
        }
        return null;
    }

    public static replaceTypeWithReal(type: Type, realTypes?: Type[], visited?: Set<Type>): Type {
        if (visited !== undefined) {
            if (visited.has(type)) {
                return type;
            }
            visited.add(type);
        }
        if (type instanceof GenericType) {
            const realType = realTypes?.[type.getIndex()] ?? type.getDefaultType() ?? type.getConstraint();
            return realType ?? type;
        } else if (type instanceof AnyType) {
            const realType = realTypes?.[0];
            return realType ?? type;
        }
        const childVisited = visited ?? new Set<Type>();
        childVisited.add(type);
        return this.replaceRecursiveType(type, childVisited, realTypes);
    }

    public static replaceRecursiveType(type: Type, visited: Set<Type>, realTypes?: Type[]): Type {
        if (type instanceof ClassType) {
            const replacedTypes = type.getRealGenericTypes()?.map(g => this.replaceTypeWithReal(g, realTypes, visited)) ?? realTypes;
            return replacedTypes && replacedTypes.length > 0
                ? resolveChild(ClassType.getOrCreate(type.getClassSignature(), replacedTypes.map(t => internChild(t))))
                : type;
        } else if (type instanceof FunctionType) {
            const replacedTypes = type.getRealGenericTypes()?.map(g => this.replaceTypeWithReal(g, realTypes, visited)) ?? realTypes;
            return replacedTypes && replacedTypes.length > 0
                ? resolveChild(FunctionType.getOrCreate(type.getMethodSignature(), replacedTypes.map(t => internChild(t))))
                : type;
        } else if (type instanceof AliasType && realTypes) {
            const newObjectType = this.replaceTypeWithReal(type.getOriginalType(), realTypes, visited);
            // 实参 map 独立 visited：originalType 递归会把（canonical 单实例的）形式泛参加入父集合，
            // 共享会把实参替换误判为环——别名自身实参是泛参叶子而非环回边，独立调用无环风险
            //（TS 声明中别名实参自引用非法，且 GenericType 分支直接替换即终止）。
            const replacedTypes = type.getRealGenericTypes()?.map(g => this.replaceTypeWithReal(g, realTypes)) ?? realTypes;
            if (replacedTypes.length > 0) {
                return resolveChild(
                    AliasType.getOrCreate(
                        type.getName(),
                        internChild(newObjectType),
                        type.getSignature(),
                        type.getGenericTypeIDs(),
                        replacedTypes.map(t => internChild(t))
                    )
                );
            }
        } else if (type instanceof UnionType && realTypes) {
            const types: Type[] = [];
            type.flatType().forEach(t => types.push(this.replaceTypeWithReal(t, realTypes, visited)));
            return resolveChild(
                UnionType.getOrCreate(types.map(t => internChild(t)), internChild(this.replaceTypeWithReal(type.getCurrType(), realTypes, visited)))
            );
        } else if (type instanceof IntersectionType && realTypes) {
            const types: Type[] = [];
            type.getTypes().forEach(t => types.push(this.replaceTypeWithReal(t, realTypes, visited)));
            return resolveChild(IntersectionType.getOrCreate(types.map(t => internChild(t))));
        } else if (type instanceof ArrayType && realTypes) {
            const replacedBaseType = this.replaceTypeWithReal(type.getBaseType(), realTypes, visited);
            return resolveChild(ArrayType.getOrCreate(internChild(replacedBaseType), type.getDimension()));
        } else if (type instanceof TupleType && realTypes) {
            let replacedTypes: Type[] = [];
            type.getTypes().forEach(t => replacedTypes.push(this.replaceTypeWithReal(t, realTypes, visited)));
            return resolveChild(TupleType.getOrCreate(replacedTypes.map(t => internChild(t))));
        }
        return type;
    }

    public static replaceAliasType(type: Type): Type {
        let aliasType = type;
        while (aliasType instanceof AliasType) {
            aliasType = aliasType.getOriginalType();
        }
        return aliasType;
    }

    public static inferFunctionType(argType: FunctionType, paramSubSignature: MethodSubSignature | undefined, realTypes: Type[] | undefined): void {
        const argTypeSubSig = argType.getMethodSignature().getMethodSubSignature();
        const declareTypeID = paramSubSignature?.getReturnTypeID();
        if (TypeUtils.isUnclear(argTypeSubSig.getReturnTypeID()) && declareTypeID && !TypeUtils.isUnclear(declareTypeID)) {
            argTypeSubSig.setReturnTypeID(declareTypeID);
        }
        const params = paramSubSignature?.getParameters();
        if (!params) {
            return;
        }
        argTypeSubSig.getParameters()
            .filter(p => !p.getName().startsWith(LEXICAL_ENV_NAME_PREFIX))
            .forEach((p, i) => {
                if (TypeUtils.isUnclear(p.getTypeID())) {
                    let type = params?.[i]?.getType();
                    if (type instanceof GenericType && realTypes) {
                        type = realTypes?.[type.getIndex()];
                    }
                    if (type) {
                        p.setType(type);
                    }
                }
            });
    }

    private static resolveArkReturnStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        if (!(stmt instanceof ArkReturnStmt)) {
            return;
        }
        this.inferValueType(stmt.getOp(), arkMethod);
        let returnType: Type | undefined = arkMethod.getSignature().getReturnType();
        if (returnType instanceof ClassType && returnType.getClassSignature().getClassName() === PROMISE) {
            returnType = returnType.getRealGenericTypes()?.[0];
        }
        if (returnType) {
            IRInference.inferRightWithSdkType(returnType, stmt.getOp().getType(), arkMethod.getDeclaringArkClass());
        }
    }

    public static isAnonType(argType: Type, projectName: string): boolean {
        const isAnonClassType =
            argType instanceof ClassType &&
            argType.getClassSignature().getClassName().startsWith(ANONYMOUS_CLASS_PREFIX) &&
            argType.getClassSignature().getDeclaringFileSignature().getProjectName() === projectName;
        if (isAnonClassType) {
            return true;
        }
        return (
            argType instanceof FunctionType &&
            argType.getMethodSignature().getMethodSubSignature().getMethodName().startsWith(ANONYMOUS_METHOD_PREFIX) &&
            argType.getMethodSignature().getDeclaringClassSignature().getDeclaringFileSignature().getProjectName() === projectName
        );
    }

    /** @internal 已迁移 temp 行升级为持 formal 签名的新行（读侧视图的实例形态，幂等命中同行）；非 retired 原样返回。树内容器的演进旧快照成员经递归升级后重建。 */
    public static upgradeRetiredType(typeID: number): number {
        if (!TypeUtils.isUnclear(typeID)) {
            return typeID;
        }
        const currType = resolveChild(typeID);
        if (currType instanceof ClassType && currType.getTempSigID() !== undefined && currType.getClassSigID() >= 0) {
            const formalSig = SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.get(currType.getClassSigID());
            if (formalSig !== undefined) {
                return ClassType.getOrCreate(formalSig, currType.getRealGenericTypeIDs());
            }
        }
        if (currType instanceof AliasType && TypeUtils.isUnclear(currType.getOriginalTypeID())) {
            return getExistingID(currType.getLatestFromDeclaration()) ?? typeID;
        }
        if (currType instanceof ArrayType) {
            const baseTypeID = currType.getBaseTypeID();
            const upgradedBaseTypeID = this.upgradeRetiredType(baseTypeID);
            if (upgradedBaseTypeID !== baseTypeID) {
                return ArrayType.getOrCreate(upgradedBaseTypeID, currType.getDimension(), currType.getReadonlyFlag());
            }
            return typeID;
        }
        if (currType instanceof UnionType || currType instanceof IntersectionType || currType instanceof TupleType) {
            return this.upgradeContainerType(currType, typeID);
        }
        return typeID;
    }

    /** @internal 容器成员递归升级后重建（全未变则原样返回）。 */
    private static upgradeContainerType(currType: UnionType | IntersectionType | TupleType, typeID: number): number {
        const memberIDs = currType.getTypeIDs();
        let changed = false;
        const upgradedIDs = memberIDs.map(memberID => {
            const upgradedID = this.upgradeRetiredType(memberID);
            if (upgradedID !== memberID) {
                changed = true;
                return upgradedID;
            }
            return memberID;
        });
        if (!changed) {
            return typeID;
        }
        if (currType instanceof UnionType) {
            return UnionType.getOrCreate(upgradedIDs, currType.getCurrTypeID());
        }
        if (currType instanceof IntersectionType) {
            return IntersectionType.getOrCreate(upgradedIDs);
        }
        return TupleType.getOrCreate(upgradedIDs, currType.getReadonlyFlag());
    }

    /**
     * @internal 刷新持有者类型：已迁移 temp 行就地写回 formal 形态新行（演进 = 新值 → 新 ID → 更新持有者），
     * 使后续覆盖/传播判定在最新形态上进行。幂等；非持有者形态或无迁移记录时静默跳过。
     */
    public static refreshHolderType(target: Value): void {
        if (target instanceof Local || target instanceof ArkParameterRef) {
            const currentID = target.getTypeID();
            const refreshedID = TypeInference.upgradeRetiredType(currentID);
            if (refreshedID !== currentID) {
                target.setTypeID(refreshedID);
            }
            return;
        }
        if (target instanceof AbstractFieldRef) {
            const currentID = target.getFieldSignature().getTypeID();
            const refreshedID = TypeInference.upgradeRetiredType(currentID);
            if (refreshedID !== currentID) {
                target.getFieldSignature().setTypeID(refreshedID);
            }
        }
    }

    public static isTypeIDCanBeOverride(typeID: number): boolean {
        const refreshedTypeID = TypeInference.upgradeRetiredType(typeID);
        const newType = resolveChild(refreshedTypeID);
        if (
            newType instanceof UnknownType ||
            newType instanceof NullType ||
            newType instanceof UndefinedType ||
            newType instanceof UnclearReferenceType ||
            newType instanceof GenericType
        ) {
            return true;
        }
        if (newType instanceof ClassType) {
            if (TypeUtils.isUnclear(refreshedTypeID)) {
                return true;
            }
            return !!newType.getRealGenericTypeIDs()?.find(r => this.isTypeIDCanBeOverride(r));
        }
        if (newType instanceof AliasType) {
            return this.isTypeIDCanBeOverride(newType.getOriginalTypeID()) || !!newType.getRealGenericTypeIDs()?.find(r => this.isTypeIDCanBeOverride(r));
        }
        if (newType instanceof ArrayType) {
            return TypeInference.checkType(newType.getBaseType(), IS_UNCLEAR_REF_OR_GENERIC);
        }
        return false;
    }

    public static union(type1: Type, type2: Type): Type {
        const leftType = TypeInference.replaceAliasType(type1);
        const rightType = TypeInference.replaceAliasType(type2);
        if (
            this.isSameType(leftType, rightType) ||
            TypeInference.checkType(
                rightType,
                t => t instanceof AnyType || (rightType instanceof ClassType && rightType.getClassSignature().getClassName().startsWith(ANONYMOUS_CLASS_PREFIX))
            )
        ) {
            return type1;
        } else if (leftType instanceof FunctionType) {
            return type1;
        } else if (leftType instanceof UnionType) {
            const isExist = leftType.getTypes().find(t => this.isSameType(t, rightType));
            if (!isExist) {
                leftType.getTypes().push(type2);
            }
            return type1;
        } else if (leftType instanceof IntersectionType) {
            const isExist = leftType.getTypes().find(t => !this.isSameType(t, rightType));
            if (!isExist) {
                return type1;
            }
        }
        return resolveChild(UnionType.getOrCreate([internChild(type1), internChild(type2)]));
    }

    public static isSameType(type1: Type, type2: Type): boolean {
        if (type1 instanceof ClassType && type2 instanceof ClassType) {
            return signatureEquals(type1.getClassSignature(), type2.getClassSignature());
        } else if (type1 instanceof LiteralType) {
            return typeof type1.getLiteralName() === type2.toString();
        } else if (type1 instanceof KeyofTypeExpr) {
            return type2 instanceof KeyofTypeExpr || type2 instanceof StringType;
        } else if (type1 instanceof TupleType) {
            return type2 instanceof TupleType || type2 instanceof ArrayType;
        }
        return type1.constructor === type2.constructor;
    }

    /**
     * Infers the refined type for a value based on its initializer.
     * If the value has an enum type, returns the enum type directly.
     * If the value's declared type is AnyType, returns the initializer type.
     * If the initializer type is a subtype or the same type as the declared type, returns the initializer type.
     * Otherwise, returns the declared type.
     */
    public static inferRefinedValueType(value: Value, scene: Scene): Type {
        const rightType = ModelUtils.findRefInitValue(value, scene).getType();
        if (rightType instanceof EnumValueType) {
            return rightType;
        }
        let leftType = value.getType();
        if (rightType && this.checkType(leftType, IS_ANY)) {
            return rightType;
        }
        if (!rightType || this.isAnonType(rightType, scene.getProjectName())) {
            return leftType;
        }
        if (this.isSubType(rightType, leftType, scene)) {
            return rightType;
        }
        return leftType;
    }

    /**
     * Checks if the child type is a subtype of the parent type or the same type.
     */
    public static isSubType(child: Type, parent: Type, scene: Scene): boolean {
        const real = child instanceof AliasType ? this.replaceAliasType(child) : child;
        const declare = parent instanceof AliasType ? this.replaceAliasType(parent) : parent;
        if (!(declare instanceof ClassType) || !(real instanceof ClassType)) {
            return false;
        }
        if (real.getClassSignature().getClassName() === declare.getClassSignature().getClassName()) {
            return false;
        }
        const fatherClass = scene.getClass(declare.getClassSignature());
        let childClass = scene.getClass(real.getClassSignature());
        while (childClass) {
            if (childClass === fatherClass) {
                return true;
            }
            childClass = childClass?.getSuperClass();
        }
        const objectClass = SdkUtils.getSdkGlobal(Builtin.OBJECT);
        return fatherClass === objectClass;
    }

    public static unwrapPromiseType(type: Type): Type {
        if (type instanceof ClassType && type.getClassSignature().getClassName() === PROMISE) {
            const innerType = type.getRealGenericTypes()?.[0];
            return innerType ? TypeInference.unwrapPromiseType(innerType) : type;
        } else if (type instanceof UnionType) {
            const types = type.getTypes().map(t => TypeInference.unwrapPromiseType(t));
            return resolveChild(UnionType.getOrCreate(types.map(t => internChild(t))));
        } else if (type instanceof UnclearReferenceType && type.getName() === PROMISE) {
            const innerType = type.getRealGenericTypes()?.[0];
            return innerType ? TypeInference.unwrapPromiseType(innerType) : type;
        }
        return type;
    }
}
