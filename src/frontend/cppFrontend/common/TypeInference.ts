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

import Logger, { LOG_MODULE_TYPE } from '../../../utils/logger';
import { AbstractExpr, ArkInstanceInvokeExpr, ArkNewExpr, ArkPtrInvokeExpr, ArkStaticInvokeExpr, AbstractInvokeExpr } from '../../../core/base/Expr';
import { Local } from '../../../core/base/Local';
import { AbstractFieldRef, AbstractRef, ArkArrayRef, ArkInstanceFieldRef, ArkParameterRef, ArkStaticFieldRef, GlobalRef } from '../../../core/base/Ref';
import { ArkAliasTypeDefineStmt, ArkAssignStmt, ArkInvokeStmt, ArkReturnStmt, Stmt } from '../../../core/base/Stmt';
import {
    AliasType,
    AnnotationNamespaceType,
    AnyType,
    ArrayType,
    BooleanType,
    ClassType,
    EnumValueType,
    FunctionType,
    GenericType,
    IntersectionType,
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
} from '../../../core/base/Type';
import {
    CxxCharType,
    CxxDoubleType,
    CxxFloatType,
    CxxIntType,
    CxxLongDoubleType,
    CxxLongLongType,
    CxxLongType,
    CxxShortType,
    CxxSizeTType,
    CxxStdTypeName,
    CxxTypeBitWidth,
    CxxTypeSigned,
    CxxWcharType,
    PointerType,
    ReferenceType,
    TypeInfo,
    AutoType,
} from '../base/Type';
import { ArkMethod } from '../../../core/model/ArkMethod';
import { ArkExport } from '../../../core/model/ArkExport';
import { ArkClass, ClassCategory } from '../../../core/model/ArkClass';
import { ArkField, FieldCategory } from '../../../core/model/ArkField';
import { Value } from '../../../core/base/Value';
import { Constant } from '../../../core/base/Constant';
import { ArkNamespace } from '../../../core/model/ArkNamespace';
import { ALL, CONSTRUCTOR_NAME, DEFAULT, GLOBAL_THIS_NAME, PROMISE, SUPER_NAME, THIS_NAME } from '../../../core/common/TSConst';
import { ModelUtils } from '../../../core/common/ModelUtils';
import { Builtin } from '../../../core/common/Builtin';
import { ClassSignature, MethodSignature, MethodSubSignature, NamespaceSignature } from '../../../core/model/ArkSignature';
import {
    ANONYMOUS_METHOD_PREFIX,
    INSTANCE_INIT_METHOD_NAME,
    LEXICAL_ENV_NAME_PREFIX,
    NAME_DELIMITER,
    STATIC_INIT_METHOD_NAME,
    UNKNOWN_FILE_NAME,
} from '../../../core/common/Const';
import { EMPTY_STRING } from '../../../core/common/ValueUtil';
import { ImportInfo } from '../../../core/model/ArkImport';
import { MethodParameter } from '../../../core/model/builder/ArkMethodBuilder';
import { IRInference } from './IRInference';
import { AbstractTypeExpr, KeyofTypeExpr, TypeQueryExpr } from '../../../core/base/TypeExpr';
import { SdkUtils } from '../../../core/common/SdkUtils';
import { ModifierType } from '../../../core/model/ArkBaseModel';
import { BuiltinCxx } from './Builtin';
import { CxxModelUtils, setTs2CxxFuncMapOfClass } from './ModelUtils';
import { Language } from '../../../core/model/ArkFile';
import { TypeUtils } from '../../../utils/TypeUtils';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'TypeInference');
// Builtin stub signatures carry FileSignature.DEFAULT whose fileName is UNKNOWN_FILE_NAME,
// so a single entry covers both unresolved references and builtin stubs.
const unknownFileName: string[] = [UNKNOWN_FILE_NAME];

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
        const beforeType = arkField.getType();
        if (!this.isUnclearType(beforeType)) {
            return;
        }
        let rightType: Type | undefined;
        let fieldRef: ArkInstanceFieldRef | undefined;
        const lastStmt = stmts[stmts.length - 1];
        if (lastStmt instanceof ArkAssignStmt) {
            rightType = lastStmt.getRightOp().getType();
            if (lastStmt.getLeftOp() instanceof ArkInstanceFieldRef) {
                fieldRef = lastStmt.getLeftOp() as ArkInstanceFieldRef;
            }
        }
        let fieldType;
        if (beforeType) {
            fieldType = this.inferUnclearedType(beforeType, arkClass);
        }
        if (fieldType) {
            arkField.getSignature().setType(fieldType);
            // A2 快路径：定义点 canonical 回写（ID 直读，graduateToFormal）。
            fieldRef?.graduateToFormal(arkField.getFieldSigID());
        } else if (rightType && this.isUnclearType(beforeType) && !this.isUnclearType(rightType)) {
            arkField.getSignature().setType(rightType);
            fieldRef?.graduateToFormal(arkField.getFieldSigID());
        }
    }

    /**
     * Infer type for a given unclear type.
     * It returns an array with 2 items, original object and original type.
     * The original object is null if there is no object, or it failed to find the object.
     * The original type is null if failed to infer the type.
     * @param leftOpType
     * @param declaringArkClass
     * @param visited
     * @returns
     */
    public static inferUnclearedType(leftOpType: Type, declaringArkClass: ArkClass, visited: Set<Type> = new Set()): Type | null | undefined {
        let typeWithoutPtrOrRef = leftOpType;
        if (typeWithoutPtrOrRef instanceof PointerType || typeWithoutPtrOrRef instanceof ReferenceType) {
            typeWithoutPtrOrRef = typeWithoutPtrOrRef.getBaseType();
        }
        if (visited.has(typeWithoutPtrOrRef)) {
            return typeWithoutPtrOrRef;
        } else {
            visited.add(typeWithoutPtrOrRef);
        }
        let type;
        if (
            typeWithoutPtrOrRef instanceof ClassType &&
            unknownFileName.includes(typeWithoutPtrOrRef.getClassSignature().getDeclaringFileSignature().getFileName())
        ) {
            const realTypes = typeWithoutPtrOrRef.getRealGenericTypes();
            this.inferRealGenericTypes(realTypes, declaringArkClass);
            let newType = this.inferUnclearRefName(typeWithoutPtrOrRef.getClassSignature().getClassName(), declaringArkClass);
            type = newType ? this.replaceTypeWithReal(newType, realTypes) : null;
        } else if (typeWithoutPtrOrRef instanceof TypeQueryExpr) {
            this.inferRealGenericTypes(typeWithoutPtrOrRef.getGenerateTypes(), declaringArkClass);
            type = typeWithoutPtrOrRef;
        } else if (typeWithoutPtrOrRef instanceof TupleType) {
            this.inferRealGenericTypes(typeWithoutPtrOrRef.getTypes(), declaringArkClass);
            type = typeWithoutPtrOrRef;
        } else if (typeWithoutPtrOrRef instanceof GenericType) {
            const evolved = this.inferGenericType([typeWithoutPtrOrRef], declaringArkClass);
            type = evolved![0];
        } else if (typeWithoutPtrOrRef instanceof AnnotationNamespaceType) {
            type = this.inferBaseType(typeWithoutPtrOrRef.getOriginType(), declaringArkClass);
        } else if (typeWithoutPtrOrRef instanceof UnclearReferenceType) {
            type = this.inferUnclearRefType(typeWithoutPtrOrRef, declaringArkClass);
        }
        if (type) {
            if (leftOpType instanceof PointerType || leftOpType instanceof ReferenceType) {
                leftOpType.setBaseType(type);
                return leftOpType;
            }
            return type;
        }
        type = this.inferUnclearComplexType(typeWithoutPtrOrRef, declaringArkClass, visited);
        if (type) {
            if (leftOpType instanceof PointerType || leftOpType instanceof ReferenceType) {
                leftOpType.setBaseType(type);
                return leftOpType;
            }
        }
        return type;
    }

    public static inferUnclearComplexType(leftOpType: Type, declaringArkClass: ArkClass, visited: Set<Type>): Type | undefined {
        let type;
        if (leftOpType instanceof ArrayType) {
            let baseType = this.inferUnclearedType(leftOpType.getBaseType(), declaringArkClass, visited);
            if (baseType) {
                type = resolveChild(ArrayType.getOrCreate(internChild(baseType), leftOpType.getDimension(), leftOpType.getReadonlyFlag()));
            }
        } else if (leftOpType instanceof AliasType) {
            const defArkClass = declaringArkClass
                .getDeclaringArkFile()
                .getScene()
                .getMethod(leftOpType.getSignature().getDeclaringMethodSignature())
                ?.getDeclaringArkClass();
            let baseType = this.inferUnclearedType(leftOpType.getOriginalType(), defArkClass ?? declaringArkClass, visited);
            if (baseType) {
                type = resolveChild(
                    AliasType.getOrCreate(
                        leftOpType.getName(),
                        internChild(baseType),
                        leftOpType.getSignature(),
                        leftOpType.getGenericTypeIDs(),
                        leftOpType.getRealGenericTypeIDs()
                    )
                );
            }
        }
        return type;
    }

    /**
     * Type information in inference method
     * @param arkMethod Ark method object for type inference
     */
    public static inferTypeInMethod(arkMethod: ArkMethod): void {
        const arkClass = arkMethod.getDeclaringArkClass();
        const evolvedGenericTypes = this.inferGenericType(arkMethod.getGenericTypes(), arkClass);
        if (evolvedGenericTypes) {
            arkMethod.setGenericTypes(evolvedGenericTypes);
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
        const usedGlobals = body.getUsedGlobals();
        if (usedGlobals !== undefined) {
            for (const key of usedGlobals.keys()) {
                const value = usedGlobals.get(key);
                if (!(value instanceof GlobalRef) || value.getRef()) {
                    continue;
                }
                const arkExport = ModelUtils.findGlobalRef(key, arkMethod);
                if (!(arkExport instanceof Local)) {
                    continue;
                }
                const usedStmts = value.getUsedStmts();
                for (let i = 0; i < usedStmts.length; i++) {
                    arkExport.addUsedStmt(usedStmts[i]);
                }
                value.setRef(arkExport);
            }
        }
        const cfg = body.getCfg();
        for (const block of cfg.getBlocks()) {
            for (const stmt of block.getStmts()) {
                this.resolveStmt(stmt, arkMethod);
            }
        }
        signatures.forEach(s => this.inferSignatureReturnType(s, arkMethod));
    }

    /**
     * Parse statement and process various references and expressions within it
     * @param stmt Statement object to be parsed
     * @param arkMethod Current Ark method context
     */
    private static resolveStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        try {
            this.resolveTypeExprsInStmt(stmt, arkMethod);
            this.resolveExprsInStmt(stmt, arkMethod);
            this.resolveFieldRefsInStmt(stmt, arkMethod);
            this.resolveArkAssignStmt(stmt, arkMethod);
            this.resolveArkReturnStmt(stmt, arkMethod);
        } catch (e) {
            logger.warn('stmt is not correct: ' + stmt.toString());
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
        for (const block of cfg.getBlocks()) {
            for (const stmt of block.getStmts()) {
                TypeInference.inferSimpleTypeInStmt(stmt);
            }
        }
    }

    /**
     * infer type for Exprs in stmt which invoke method.
     * such as ArkInstanceInvokeExpr ArkStaticInvokeExpr ArkNewExpr
     */
    private static resolveExprsInStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        for (const expr of stmt.getExprs()) {
            const newExpr = expr.inferType(arkMethod);
            if (
                (stmt.containsInvokeExpr() &&
                    ((expr instanceof ArkInstanceInvokeExpr && newExpr instanceof ArkStaticInvokeExpr) || newExpr instanceof ArkPtrInvokeExpr)) ||
                (newExpr instanceof ArkInstanceInvokeExpr && BuiltinCxx.isBuiltinClass(newExpr.getMethodSignature().getDeclaringClassSignature()))
            ) {
                stmt.replaceUse(expr, newExpr);
            }
            // After infer the invoke method, it should replace the super.foo() to this.foo() while the foo is with super class as declaring class.
            if (newExpr instanceof ArkInstanceInvokeExpr && newExpr.getBase().getName() === SUPER_NAME) {
                const thisLocal = arkMethod.getBody()?.getLocals().get(THIS_NAME);
                if (thisLocal) {
                    newExpr.setBase(thisLocal);
                    thisLocal.addUsedStmt(stmt);
                }
            }
        }
        if (stmt instanceof ArkAliasTypeDefineStmt && TypeUtils.isUnclear(stmt.getAliasType().getOriginalTypeID())) {
            const oldAliasType = stmt.getAliasType();
            const evolvedOriginal = stmt.getAliasTypeExpr().getType();
            const evolvedAliasID = AliasType.getOrCreate(
                oldAliasType.getName(),
                internChild(evolvedOriginal),
                oldAliasType.getSignature(),
                oldAliasType.getGenericTypeIDs(),
                oldAliasType.getRealGenericTypeIDs()
            );
            const evolvedAlias = resolveChild(evolvedAliasID) as AliasType;
            evolvedAlias.setModifiers(oldAliasType.getModifiers());
            stmt.setAliasTypeID(evolvedAliasID);
            arkMethod.getBody()?.setAliasType(oldAliasType.getName(), evolvedAliasID, stmt);
        }
        // 处理ts2cxxFuncMap
        if (stmt instanceof ArkInvokeStmt) {
            const invokeExpr = stmt.getInvokeExpr();
            if (!(invokeExpr instanceof ArkInstanceInvokeExpr)) {
                return;
            }
            const instInvokeExpr = invokeExpr as ArkInstanceInvokeExpr;
            const invokeBaseType = instInvokeExpr.getBase().getType();
            if (invokeBaseType instanceof ClassType && invokeBaseType.getClassSignature().getClassName() === 'napi_property_descriptor') {
                setTs2CxxFuncMapOfClass(instInvokeExpr.getArgs(), false, stmt.getCfg().getDeclaringMethod());
            }
        }
    }

    /**
     * infer value type for TypeExprs in stmt which specify the type such as TypeQueryExpr
     */
    private static resolveTypeExprsInStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        for (let typeExpr of stmt.getTypeExprs()) {
            typeExpr.inferType(arkMethod);
        }
    }

    /**
     * infer type for fieldRefs in stmt.
     */
    private static resolveFieldRefsInStmt(stmt: Stmt, arkMethod: ArkMethod): void {
        for (const use of stmt.getUses()) {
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

    /**
     *Process field references, perform corresponding conversion processing according to the reference type and statement type,
     * process static field references, process instance field references and field references as array references,
     * and try to replace them with local variables when the index is a string constant
     *@param use - abstract reference object, which may be a static field reference or an instance field reference
     *@param stmt - statement object, used to replace references
     *@param arkMethod - Ark method object, used to obtain method body information
     *@param replaceUse - is new fieldRef replace use
     */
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
            if (index instanceof Constant && index.getType() instanceof StringType) {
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

    private static getLocalFromMethodBody(name: string, arkMethod: ArkMethod): Local | null {
        const local = arkMethod?.getBody()?.getLocals().get(name);
        if (local) {
            return local;
        }
        const globalRef = arkMethod?.getBody()?.getUsedGlobals()?.get(name);
        if (globalRef === undefined || !(globalRef instanceof GlobalRef)) {
            return null;
        }
        const ref = globalRef.getRef();
        if (ref !== null && ref instanceof Local) {
            return ref;
        }
        return null;
    }

    /**
     * Parse ArkExport object into corresponding Type
     * @param arkExport - The ArkExport object to parse, may be undefined or null
     * @returns The parsed Type object, or null if it cannot be parsed
     */
    public static parseArkExport2Type(arkExport: ArkExport | undefined | null): Type | null {
        if (!arkExport) {
            return null;
        }
        if (arkExport instanceof ArkClass) {
            return resolveChild(ClassType.getOrCreate(arkExport.getSignature(), arkExport.getGenericsTypeIDs()));
        } else if (arkExport instanceof ArkNamespace) {
            return resolveChild(AnnotationNamespaceType.getOrCreate(arkExport.getSignature()));
        } else if (arkExport instanceof ArkMethod) {
            return arkExport.getSignature().getFunctionType();
        } else if (arkExport instanceof Local) {
            if (arkExport.getType() instanceof UnknownType || arkExport.getType() instanceof UnclearReferenceType) {
                return null;
            }
            return arkExport.getType();
        } else if (arkExport instanceof AliasType) {
            return arkExport;
        } else {
            return null;
        }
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
        // infer not only UnknowType but also other unclear types
        if (rightOp instanceof Local && this.isUnclearType(rightOp.getType())) {
            IRInference.inferLocal(rightOp, arkMethod);
        }
        let rightType: Type | null | undefined = rightOp.getType();
        let baseType: Type | null | undefined;
        if (rightType instanceof PointerType || rightType instanceof ReferenceType) {
            baseType = rightType.getBaseType();
            if (this.isUnclearType(baseType)) {
                baseType = this.inferUnclearedType(baseType, arkClass);
                if (baseType) {
                    rightType.setBaseType(baseType);
                }
            }
        }
        if (this.isUnclearType(rightType)) {
            rightType = this.inferUnclearedType(rightType, arkClass);
            if (rightType) {
                this.setValueType(rightOp, rightType);
            }
        }
        TypeInference.resolveLeftOp(stmt, arkClass, rightType, arkMethod);
    }

    /**
     * Resolve type inference and setting for the left operand of an assignment statement
     *
     * @param stmt Assignment statement node
     * @param arkClass The current Ark class
     * @param rightType Type of the right-hand expression in the assignment
     * @param arkMethod The current Ark method
     */
    private static resolveLeftOp(stmt: ArkAssignStmt, arkClass: ArkClass, rightType: Type | null | undefined, arkMethod: ArkMethod): void {
        let leftType = this.inferLeftOpType(stmt, arkClass, rightType, arkMethod);
        const leftOp = stmt.getLeftOp();
        if (leftType && !this.isUnclearType(leftType)) {
            this.setValueType(leftOp, leftType);
            if (leftOp instanceof Local) {
                let localDef = ModelUtils.findDeclaredLocal(leftOp, arkMethod);
                if (localDef && this.isUnclearType(localDef.getType())) {
                    localDef.setType(leftType);
                }
            }
            if (rightType) {
                IRInference.inferRightWithSdkType(leftType, rightType, arkClass);
            }
            if (leftOp instanceof AbstractFieldRef) {
                const declaringSignature = leftOp.getFieldSignature().getDeclaringSignature();
                if (declaringSignature instanceof NamespaceSignature && declaringSignature.getNamespaceName() === GLOBAL_THIS_NAME) {
                    SdkUtils.computeGlobalThis(leftOp, arkMethod);
                }
            }
        }
    }

    /**
     * Infer the type of the left operand in an assignment statement
     *
     * @param arkClass Current class object
     * @param rightType The type on the right side of the assignment statement
     * @param leftOp The operand on the left side of the assignment
     * @param arkMethod Current method object
     * @param stmt Assignment statement object
     * @returns The inferred left type, or null/undefined if it cannot be inferred
     */
    private static inferLeftOpType(stmt: ArkAssignStmt, arkClass: ArkClass, rightType: Type | null | undefined, arkMethod: ArkMethod): Type | null {
        const leftOp = stmt.getLeftOp();
        let leftType: Type | null | undefined = leftOp.getType();
        let baseType: Type | null | undefined = leftType;
        // If it is a Cxx pointer or reference type, it is necessary to obtain its baseType and determine whether type inference is required.
        if (leftType instanceof PointerType || leftType instanceof ReferenceType) {
            baseType = leftType.getBaseType();
        }
        if (this.isUnclearType(baseType)) {
            const newLeftType = this.inferUnclearedType(baseType, arkClass);
            if (!newLeftType && !this.isUnclearType(rightType)) {
                leftType = rightType;
            } else if (newLeftType) {
                if (leftType instanceof PointerType || leftType instanceof ReferenceType) {
                    leftType.setBaseType(newLeftType);
                } else {
                    leftType = newLeftType;
                }
            }
        } else if (leftOp instanceof Local && leftOp.getName() === THIS_NAME) {
            const thisLocal = IRInference.inferThisLocal(arkMethod);
            if (thisLocal) {
                stmt.setLeftOp(thisLocal);
            } else {
                leftType = rightType;
            }
        } else if (
            baseType instanceof FunctionType &&
            !this.isUnclearType(rightType) &&
            baseType.getMethodSignature().getMethodSubSignature().getMethodName().startsWith(ANONYMOUS_METHOD_PREFIX)
        ) {
            leftType = rightType;
        }
        return leftType || null;
    }

    /**
     * Set the type of value
     *
     * @param value The value object whose type needs to be set
     * @param type The type to be set
     */
    private static setValueType(value: Value, type: Type): void {
        if (value instanceof Local || value instanceof ArkParameterRef) {
            value.setType(type);
        } else if (value instanceof AbstractFieldRef) {
            value.getFieldSignature().setType(type);
        } else if (value instanceof ArkNewExpr && type instanceof AliasType && type.getOriginalType() instanceof ClassType) {
            value.setClassTypeID(ClassType.getOrCreate((type.getOriginalType() as ClassType).getClassSignature()));
        }
    }

    /**
     * Determine if the given type is an unclear type
     * @param type The type to check, which can be null or undefined
     * @returns true if the type is unclear, otherwise false
     */
    public static isUnclearType(type: Type | null | undefined): boolean {
        // Thin delegate to the polymorphic Type.isUnclear() — the cpp-specific instanceof chain (including the PointerType/ReferenceType recursion,
        // now owned by those classes) has converged with the core semantics. The unified implementation checks TypeQueryExpr.generateTypes
        // (intentional convergence with core semantics).
        return type === null || type === undefined ? true : type.isUnclear();
    }

    /**
     * This is the temporal function to check Type recursively and can be removed after typeInfer supports multiple candidate types.
     * @param type The type to check
     * @param check Condition checking function that takes a type parameter and returns a boolean
     * @param visited Set of visited types to prevent infinite recursion from circular references, defaults to empty set
     * @returns true if the type meets the condition, otherwise false
     */
    public static checkType(type: Type, check: (t: Type) => boolean, visited: Set<Type> = new Set()): boolean {
        if (visited.has(type)) {
            return false;
        } else {
            visited.add(type);
        }
        if (check(type)) {
            return true;
        } else if (type instanceof ClassType) {
            return !!type.getRealGenericTypes()?.find(t => this.checkType(t, check, visited));
        } else if (type instanceof UnionType || type instanceof IntersectionType || type instanceof TupleType) {
            return !!type.getTypes().find(t => this.checkType(t, check, visited));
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

    /**
     * Infer simple types in a statement
     * @param stmt The statement to perform type inference on
     */
    public static inferSimpleTypeInStmt(stmt: Stmt): void {
        if (stmt instanceof ArkAssignStmt) {
            const leftOp = stmt.getLeftOp();
            if (leftOp instanceof Local) {
                const leftOpType = leftOp.getType();
                if (leftOpType instanceof UnknownType) {
                    const rightOp = stmt.getRightOp();
                    leftOp.setType(rightOp.getType());
                }
            }
        }
    }

    /**
     * Build corresponding Type object based on TypeScript type string
     * Deal only with simple situations
     * @param tsTypeStr TypeScript type string used to identify basic types
     * @param cxxTypeStr Optional C++ type string used for detailed type information of number and string types
     * @returns Returns the Type instance corresponding to the input string
     */
    public static buildTypeFromStr(tsTypeStr: string, cxxTypeStr?: string): Type {
        switch (tsTypeStr) {
            case 'boolean':
                return BooleanType.getInstance();
            case 'number':
                return this.buildTypeFromCxxNumberStr(cxxTypeStr);
            case 'string':
                return this.buildTypeFromCxxStringStr(cxxTypeStr);
            case 'undefined':
                return UndefinedType.getInstance();
            case 'null':
                return NullType.getInstance();
            case 'any':
                return AnyType.getInstance();
            case 'void':
                return VoidType.getInstance();
            case 'never':
                return NeverType.getInstance();
            case 'RegularExpression': {
                const classSignature = Builtin.REGEXP_CLASS_SIGNATURE;
                return resolveChild(classSignature.getClassTypeID());
            }
            case 'type_info':
                return new TypeInfo('type_info', resolveChild(UnclearReferenceType.getOrCreate(tsTypeStr)));
            case 'auto':
                return AutoType.getInstance();
            default:
                return resolveChild(UnclearReferenceType.getOrCreate(tsTypeStr));
        }
    }

    public static buildTypeFromCxxNumberStr(cxxTypeStr?: string): Type {
        if (!cxxTypeStr) {
            return NumberType.getInstance();
        }
        cxxTypeStr = cxxTypeStr.replace(BuiltinCxx.CXXSTDREF, '');
        switch (cxxTypeStr) {
            case 'short':
                return CxxShortType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.SIXTEEN_BITS, CxxStdTypeName.SHORT);
            case 'unsigned short':
                return CxxShortType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.SIXTEEN_BITS, CxxStdTypeName.UNSIGNED_SHORT);
            case 'int':
                return CxxIntType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.THIRTY_TWO_BITS, CxxStdTypeName.INT);
            case 'unsigned int':
                return CxxIntType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.THIRTY_TWO_BITS, CxxStdTypeName.UNSIGNED_INT);
            case 'int8_t':
                return CxxIntType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.EIGHT_BITS, CxxStdTypeName.INT8_T);
            case 'uint8_t':
                return CxxIntType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.EIGHT_BITS, CxxStdTypeName.UINT8_T);
            case 'int16_t':
                return CxxIntType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.SIXTEEN_BITS, CxxStdTypeName.INT16_T);
            case 'uint16_t':
                return CxxIntType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.SIXTEEN_BITS, CxxStdTypeName.UINT16_T);
            case 'int32_t':
                return CxxIntType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.THIRTY_TWO_BITS, CxxStdTypeName.INT32_T);
            case 'uint32_t':
                return CxxIntType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.THIRTY_TWO_BITS, CxxStdTypeName.UINT32_T);
            case 'int64_t':
                return CxxIntType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.SIXTY_FOUR_BITS, CxxStdTypeName.INT64_T);
            case 'uint64_t':
                return CxxIntType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.SIXTY_FOUR_BITS, CxxStdTypeName.UINT64_T);
            case 'intptr_t':
                return CxxIntType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.UNKNOWN, CxxStdTypeName.INTPTR_T);
            case 'uintptr_t':
                return CxxIntType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.UNKNOWN, CxxStdTypeName.UINTPTR_T);
            case 'size_t':
                return CxxSizeTType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.UNKNOWN, CxxStdTypeName.SIZE_T);
            case 'long':
                return CxxLongType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.THIRTY_TWO_BITS, CxxStdTypeName.LONG);
            case 'unsigned long':
                return CxxLongType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.THIRTY_TWO_BITS, CxxStdTypeName.UNSIGNED_LONG);
            case 'long long':
                return CxxLongLongType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.SIXTY_FOUR_BITS, CxxStdTypeName.LONG_LONG);
            case 'unsigned long long':
                return CxxLongLongType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.SIXTY_FOUR_BITS, CxxStdTypeName.UNSIGNED_LONG_LONG);
            case 'float':
                return CxxFloatType.getInstance();
            case 'double':
                return CxxDoubleType.getInstance();
            case 'long double':
                return CxxLongDoubleType.getInstance();
            default:
                return resolveChild(UnclearReferenceType.getOrCreate(cxxTypeStr));
        }
    }

    public static buildTypeFromCxxStringStr(cxxTypeStr?: string): Type {
        if (!cxxTypeStr) {
            return StringType.getInstance();
        }
        switch (cxxTypeStr) {
            case 'string':
            case 'std::string':
            case 'std::basic_string<char>':
                return StringType.getInstance();
            case 'char':
                return CxxCharType.getInstance(CxxTypeSigned.UNKNOWN, CxxTypeBitWidth.EIGHT_BITS, CxxStdTypeName.CHAR);
            case 'signed char':
                return CxxCharType.getInstance(CxxTypeSigned.SIGNED, CxxTypeBitWidth.EIGHT_BITS, CxxStdTypeName.SIGNED_CHAR);
            case 'unsigned char':
                return CxxCharType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.EIGHT_BITS, CxxStdTypeName.UNSIGNED_CHAR);
            case 'unsignedchar':
                return CxxCharType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.EIGHT_BITS, CxxStdTypeName.UNSIGNED_CHAR);
            case 'char16_t':
                return CxxCharType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.SIXTEEN_BITS, CxxStdTypeName.CHAR16_T);
            case 'char32_t':
                return CxxCharType.getInstance(CxxTypeSigned.UNSIGNED, CxxTypeBitWidth.THIRTY_TWO_BITS, CxxStdTypeName.CHAR32_T);
            case 'wchar_t':
                return CxxWcharType.getInstance(CxxTypeSigned.UNKNOWN, CxxTypeBitWidth.UNKNOWN, CxxStdTypeName.WCHAR_T);
            default:
                return resolveChild(UnclearReferenceType.getOrCreate(cxxTypeStr));
        }
    }

    /**
     * Infer the type of value
     * @param value The value whose type needs to be inferred
     * @param arkMethod The current method context
     * @returns The inferred type, or null if it cannot be inferred
     */
    public static inferValueType(value: Value, arkMethod: ArkMethod): Type | null {
        if (value instanceof ArkInstanceFieldRef || value instanceof ArkInstanceInvokeExpr) {
            this.inferValueType(value.getBase(), arkMethod);
        }
        if (value instanceof AbstractRef || value instanceof AbstractExpr || value instanceof Local) {
            value.inferType(arkMethod);
            // If the type of value is functionType and the current file is a CXX file,
            // it should be represented as a CXX function pointer type ==> PointerType(FunctionType, 1).
            const valueType = value.getType();
            if (arkMethod.getLanguage() === Language.CXX && valueType instanceof FunctionType) {
                if (value instanceof ArkParameterRef || value instanceof Local) {
                    value.setType(new PointerType(valueType, 1));
                }
            }
        }
        return value.getType();
    }

    /**
     * Infer the type of method parameters and update the parameter's type information.
     *
     * @param param - The parameter object whose type needs to be inferred
     * @param arkMethod - The method object that the parameter belongs to
     */
    public static inferParameterType(param: MethodParameter, arkMethod: ArkMethod): void {
        const pTypeID = param.getTypeID();
        const pType = resolveChild(pTypeID);
        const arkClass = arkMethod.getDeclaringArkClass();
        let type;
        if (pType instanceof AbstractTypeExpr) {
            const evolvedTypeID = pType.inferType(arkMethod);
            if (evolvedTypeID !== pTypeID) {
                param.setTypeID(evolvedTypeID);
            }
        } else if (param.getName() === 'value' && arkClass.hasComponentDecorator() && arkMethod.getName() === CONSTRUCTOR_NAME) {
            type = this.parseArkExport2Type(arkClass);
        } else {
            type = TypeInference.inferUnclearedType(pType, arkClass);
        }
        if (type) {
            param.setType(type);
        }
    }

    /**
     * Infer the return type of method signature and update the return type information in the signature.
     *
     * @param oldSignature - The method signature object whose return type needs to be inferred
     * @param arkMethod - The method object that corresponds to the signature
     */
    public static inferSignatureReturnType(oldSignature: MethodSignature, arkMethod: ArkMethod): void {
        if (oldSignature.getMethodSubSignature().getMethodName() === CONSTRUCTOR_NAME) {
            const newReturnTypeID = oldSignature.getDeclaringClassSignature().getClassTypeID();
            oldSignature.getMethodSubSignature().setReturnTypeID(newReturnTypeID);
            return;
        }
        const currReturnTypeID = oldSignature.getReturnTypeID();
        const currReturnType = resolveChild(currReturnTypeID)
        let retTypeWithoutPtrOrRef = currReturnType;
        // If it is a Cxx pointer or reference type, it is necessary to obtain its baseType and determine whether type inference is required.
        if (retTypeWithoutPtrOrRef instanceof PointerType || retTypeWithoutPtrOrRef instanceof ReferenceType) {
            retTypeWithoutPtrOrRef = retTypeWithoutPtrOrRef.getBaseType();
        }
        if (!this.isUnclearType(retTypeWithoutPtrOrRef)) {
            return;
        }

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

        let newReturnType = this.inferUnclearedType(retTypeWithoutPtrOrRef, arkMethod.getDeclaringArkClass());
        if (newReturnType && (currReturnType instanceof PointerType || currReturnType instanceof ReferenceType)) {
            currReturnType.setBaseType(newReturnType);
            newReturnType = currReturnType;
        }
        if (newReturnType) {
            oldSignature.getMethodSubSignature().setReturnType(newReturnType);
        } else if (arkMethod.getBody()) {
            const returnType = TypeInference.inferReturnType(arkMethod);
            if (returnType) {
                oldSignature.getMethodSubSignature().setReturnType(returnType);
            }
        }
    }

    /**
     * Infer the return type of method and update the return type information in the method.
     *
     * @param arkMethod - The method object whose return type needs to be inferred
     */
    private static inferReturnType(arkMethod: ArkMethod): Type | null {
        const typeMap: Map<string, Type> = new Map();
        for (let returnValue of arkMethod.getReturnValues()) {
            const type = returnValue.getType();
            if (type instanceof UnionType) {
                type.flatType()
                    .filter(t => !TypeInference.isUnclearType(t))
                    .forEach(t => typeMap.set(t.toString(), t));
            } else if (type instanceof PointerType || type instanceof ReferenceType) {
                if (!TypeInference.isUnclearType(type.getBaseType())) {
                    typeMap.set(type.toString(), type);
                }
            } else if (!TypeInference.isUnclearType(type)) {
                typeMap.set(type.toString(), type);
            }
        }
        if (typeMap.size > 0) {
            const types: Type[] = Array.from(typeMap.values());
            let returnType = types.length === 1 ? types[0] : resolveChild(UnionType.getOrCreate(types.map(t => internChild(t))));
            if (arkMethod.containsModifier(ModifierType.ASYNC)) {
                const promise = SdkUtils.getSdkGlobal(PROMISE);
                if (promise instanceof ArkClass) {
                    returnType = resolveChild(ClassType.getOrCreate(promise.getSignature(), [internChild(returnType)]));
                }
            }
            return returnType;
        }
        return null;
    }

    /**
     * Infer the type of generic type and update the generic type information.
     *
     * @param types - The generic type array that needs to be inferred
     * @param arkClass - The class object that the generic type belongs to
     */
    public static inferGenericType(types: GenericType[] | undefined, arkClass: ArkClass): GenericType[] | undefined {
        if (!types) {
            return undefined;
        }
        let changed = false;
        const evolved = types.map(type => {
            let defaultTypeID = type.getDefaultTypeID();
            const defaultType = type.getDefaultType();
            if (defaultType && this.isUnclearType(defaultType)) {
                const newDefaultType = TypeInference.inferUnclearedType(defaultType, arkClass);
                if (newDefaultType) {
                    const replacedID = internChild(this.replaceTypeWithReal(newDefaultType));
                    if (replacedID !== defaultTypeID) {
                        defaultTypeID = replacedID;
                        changed = true;
                    }
                }
            }
            let constraintID = type.getConstraintID();
            const constraint = type.getConstraint();
            if (constraint && this.isUnclearType(constraint)) {
                const newConstraint = TypeInference.inferUnclearedType(constraint, arkClass);
                if (newConstraint) {
                    const replacedID = internChild(this.replaceTypeWithReal(newConstraint));
                    if (replacedID !== constraintID) {
                        constraintID = replacedID;
                        changed = true;
                    }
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
     * Infer type for a given {@link UnclearReferenceType} type.
     * It returns original type.
     * The original type is null if it failed to infer the type.
     * @param urType
     * @param arkClass
     * @returns
     */
    public static inferUnclearRefType(urType: UnclearReferenceType, arkClass: ArkClass): Type | null {
        const realTypeIDs = urType.getRealGenericTypeIDs();
        if (urType.getName() === Builtin.ARRAY) {
            return resolveChild(ArrayType.getOrCreate(realTypeIDs?.[0] ?? AnyType.getInstanceID(), 1));
        }
        let realTypes: Type[] | undefined;
        if (realTypeIDs !== undefined) {
            realTypes = urType.getRealGenericTypes();
            this.inferRealGenericTypes(realTypes, arkClass);
        }
        const type = this.inferUnclearRefName(urType.getName(), arkClass);
        return type ? this.replaceTypeWithReal(type, realTypes) : null;
    }

    /**
     * Find out the original object and type for a given unclear reference type name.
     * It returns original type.
     * The original type is null if it failed to infer the type.
     * @param refName
     * @param arkClass
     * @returns
     */
    public static inferUnclearRefName(refName: string, arkClass: ArkClass): Type | null {
        if (!refName) {
            return null;
        }
        //split and iterate to infer each type
        const singleNames = refName.split(/\.|::|->/);
        let type = null;
        for (let i = 0; i < singleNames.length; i++) {
            let genericName: string = EMPTY_STRING;
            const name = singleNames[i].replace(/<(\w+)>/, (match, group1) => {
                genericName = group1;
                return EMPTY_STRING;
            });
            if (i === 0) {
                type = singleNames.length > 1 ? this.inferBaseType(name, arkClass) : this.inferTypeByName(name, arkClass);
            } else if (type) {
                type = this.inferFieldType(type, name, arkClass)?.[1];
            }
            if (!type) {
                return null;
            }
            if (genericName) {
                const realTypeIDs = genericName.split(',').map(generic => {
                    const realType = this.inferUnclearRefName(generic, arkClass);
                    if (realType) {
                        return internChild(realType);
                    }
                    return UnclearReferenceType.getOrCreate(generic);
                });
                if (type instanceof ClassType) {
                    type = resolveChild(ClassType.getOrCreate(type.getClassSignature(), realTypeIDs));
                } else if (type instanceof FunctionType) {
                    type = resolveChild(FunctionType.getOrCreate(type.getMethodSignature(), realTypeIDs));
                }
            }
        }
        return type;
    }

    /**
     *Inferred field type
     *@ param baseType Base Type
     *@ param fieldName
     *@ param declareClass Declare the class
     *@ returns a tuple of attributes and types. If the inference fails, null is returned
     */
    public static inferFieldType(baseType: Type, fieldName: string, declareClass: ArkClass): [any, Type] | null {
        if (baseType instanceof AliasType) {
            baseType = baseType.getOriginalType();
        } else if (baseType instanceof UnionType && baseType.getCurrType()) {
            baseType = baseType.getCurrType();
        }
        let propertyAndType: [any, Type] | null = null;
        let typeWithoutPtrOrRef = baseType;
        // If it is a Cxx pointer or reference type, it is necessary to obtain its baseType and determine whether type inference is required.
        if (baseType instanceof PointerType || baseType instanceof ReferenceType) {
            typeWithoutPtrOrRef = baseType.getBaseType();
        }
        if (typeWithoutPtrOrRef instanceof ClassType) {
            if (
                fieldName === Builtin.ITERATOR_RESULT_VALUE &&
                typeWithoutPtrOrRef.getClassSigID() === -1 &&
                typeWithoutPtrOrRef.getClassSignature().getClassName() === BuiltinCxx.ITERATOR_RESULT
            ) {
                const types = typeWithoutPtrOrRef.getRealGenericTypes();
                if (types && types.length > 0) {
                    return [null, types[0]];
                }
                return null;
            }
            propertyAndType =
                this.inferClassFieldType(declareClass, typeWithoutPtrOrRef, fieldName) ??
                this.inferNestedClassType(declareClass, typeWithoutPtrOrRef, fieldName);
        } else if (typeWithoutPtrOrRef instanceof ArrayType) {
            propertyAndType = this.inferArrayFieldType(declareClass, fieldName);
        } else if (typeWithoutPtrOrRef instanceof AnnotationNamespaceType) {
            const namespace = declareClass.getDeclaringArkFile().getScene().getNamespace(typeWithoutPtrOrRef.getNamespaceSignature());
            if (namespace) {
                const property = CxxModelUtils.findPropertyInNamespace(fieldName, namespace);
                const propertyType = this.parseArkExport2Type(property);
                if (propertyType) {
                    propertyAndType = [property, propertyType];
                }
            }
        } else {
            logger.warn('infer unclear reference type fail: ' + fieldName);
        }
        return propertyAndType;
    }

    /**
     *Infer type information of class fields
     *@ param declareClass Declare the class object
     *@ param baseType Basic class type
     *@ param fieldName
     *@ returns a tuple containing property and type information. If it cannot be inferred, it returns null
     */
    private static inferClassFieldType(declareClass: ArkClass, baseType: ClassType, fieldName: string): [any, Type] | null {
        const arkClass = declareClass.getDeclaringArkFile().getScene().getClass(baseType.getClassSignature());
        if (!arkClass) {
            return null;
        }
        const property = CxxModelUtils.findPropertyInClass(fieldName, arkClass);
        let propertyType: Type | null = null;
        if (property instanceof ArkField) {
            if (arkClass.getCategory() === ClassCategory.ENUM) {
                propertyType = this.getEnumValueType(property);
            } else {
                propertyType = this.replaceTypeWithReal(property.getType(), baseType.getRealGenericTypes());
            }
        } else if (property) {
            propertyType = this.parseArkExport2Type(property);
        }
        if (propertyType) {
            return [property, propertyType];
        } else if (arkClass.isAnonymousClass()) {
            const fieldType = this.inferUnclearRefName(fieldName, arkClass);
            return fieldType ? [null, fieldType] : null;
        }
        return null;
    }

    public static getEnumValueType(property: ArkField): EnumValueType | null {
        if (property.getCategory() !== FieldCategory.ENUM_MEMBER) {
            return null;
        }
        const type = property.getType();
        if (type instanceof EnumValueType) {
            return type;
        }
        const initStmts = property.getInitializer();
        const lastStmt = initStmts[initStmts.length - 1];
        let constant;
        if (lastStmt instanceof ArkAssignStmt) {
            const rightOp = lastStmt.getRightOp();
            constant = rightOp instanceof Constant ? rightOp : new Constant('unknown', rightOp.getType());
        }
        const enumValueType = resolveChild(EnumValueType.getOrCreate(property.getSignature(), constant)) as EnumValueType;
        property.getSignature().setType(enumValueType);
        return enumValueType;
    }

    private static inferArrayFieldType(declareClass: ArkClass, fieldName: string): [ArkField, Type] | null {
        const arrayClass = SdkUtils.getSdkGlobal(Builtin.ARRAY);
        if (arrayClass instanceof ArkClass) {
            const property = CxxModelUtils.findPropertyInClass(fieldName, arrayClass);
            if (property instanceof ArkField) {
                return [property, property.getType()];
            }
            return null;
        }
        return null;
    }

    /**
     *Infer Base Type
     *@ param baseName
     *@ param arkClass Ark class object
     *@ returns the inferred type. If it cannot be inferred, it returns null
     */
    public static inferBaseType(baseName: string, arkClass: ArkClass): Type | null {
        if (SUPER_NAME === baseName) {
            return this.parseArkExport2Type(arkClass.getSuperClass());
        } else if (DEFAULT === baseName) {
            return this.parseArkExport2Type(arkClass.getDeclaringArkFile().getExportInfoBy(DEFAULT)?.getArkExport());
        }
        let arkExport: ArkExport | null =
            CxxModelUtils.findSymbolInFileWithName(baseName, arkClass) ??
            CxxModelUtils.getArkExportInImportInfoWithName(baseName, arkClass.getDeclaringArkFile(), arkClass);
        if (!arkExport && !arkClass.getDeclaringArkFile().getImportInfoBy(baseName)) {
            arkExport = SdkUtils.getSdkGlobal(baseName);
        }
        return this.parseArkExport2Type(arkExport);
    }

    /**
     *Infer type information based on type name
     *@ param typeName - the type name to infer
     *@ param arkClass - the current Ark class object
     *@ returns The type object inferred. If it cannot be inferred, null is returned
     */
    public static inferTypeByName(typeName: string, arkClass: ArkClass): Type | null {
        //look up from declared file, if not found then from imports
        const declaredArkFile = arkClass.getDeclaringArkFile();
        let arkExport: ArkExport | null =
            CxxModelUtils.findSymbolInFileWithName(typeName, arkClass, true) ??
            CxxModelUtils.getArkExportInImportInfoWithName(typeName, declaredArkFile, arkClass);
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
        const type = this.parseArkExport2Type(arkExport);
        if (type instanceof ClassType || type instanceof AliasType) {
            return type;
        }
        return arkClass.getGenericsTypes()?.find(g => g.getName() === typeName) || null;
    }

    /**
     * Infer real generic types
     *
     * This function iterates through the passed type array, infers unclear types,
     * and replaces the unclear types in the original array with the inferred concrete types.
     *
     * @param realTypes - Type array that may contain unclear types, returns directly if undefined
     * @param arkClass - ArkClass object used for type inference
     */
    public static inferRealGenericTypes(realTypes: Type[] | undefined, arkClass: ArkClass): Type[] | undefined {
        if (!realTypes) {
            return undefined;
        }
        let evolved = false;
        for (let i = 0; i < realTypes.length; i++) {
            const mayType = realTypes[i];
            if (this.isUnclearType(mayType)) {
                const newType = this.inferUnclearedType(mayType, arkClass);
                if (newType) {
                    realTypes[i] = newType;
                    evolved = true;
                }
            }
        }
        return evolved ? realTypes : undefined;
    }

    /**
     *Infer type information of dynamic import
     *@ param from - import source path
     *@ param arkClass - Ark class information
     *@ returns The type information obtained by parsing. If it cannot be parsed, null is returned
     */
    public static inferDynamicImportType(from: string, arkClass: ArkClass): Type | null {
        const importInfo = new ImportInfo();
        importInfo.setNameBeforeAs(ALL);
        importInfo.setImportClauseName(ALL);
        importInfo.setImportFrom(from);
        importInfo.setDeclaringArkFile(arkClass.getDeclaringArkFile());
        return TypeInference.parseArkExport2Type(importInfo.getLazyExportInfo()?.getArkExport());
    }

    /**
     *Replace generic parameters in type with actual types
     *@ param type - the original type to be replaced
     *@ param realTypes - array of actual types, used to replace generic parameters
     *@ param visited - the accessed type collection, used to prevent circular references
     *@ returns The actual type after replacement
     */
    public static replaceTypeWithReal(type: Type, realTypes?: Type[], visited: Set<Type> = new Set()): Type {
        if (visited.has(type)) {
            return type;
        } else {
            visited.add(type);
        }
        if (type instanceof GenericType) {
            const realType = realTypes?.[type.getIndex()] ?? type.getDefaultType() ?? type.getConstraint();
            return realType ?? type;
        } else if (type instanceof AnyType) {
            const realType = realTypes?.[0];
            return realType ?? type;
        }
        return this.replaceRecursiveType(type, visited, realTypes);
    }

    /**
     * Recursively replace generic parameters in types with actual types.
     *
     * @param type The original type to process
     * @param visited Set of visited types to prevent infinite recursion
     * @param realTypes List of actual types used to replace generic parameters
     * @returns The replaced type
     */
    public static replaceRecursiveType(type: Type, visited: Set<Type>, realTypes?: Type[]): Type {
        if (type instanceof ClassType) {
            const replacedTypes = type.getRealGenericTypes()?.map(g => this.replaceTypeWithReal(g, realTypes, visited)) ?? realTypes;
            return replacedTypes && replacedTypes.length > 0
                ? resolveChild(ClassType.getOrCreate(type.getClassSignature(), replacedTypes.map(t => internChild(t))))
                : type;
        }
        if (type instanceof FunctionType) {
            const replacedTypes = type.getRealGenericTypes()?.map(g => this.replaceTypeWithReal(g, realTypes, visited)) ?? realTypes;
            return replacedTypes && replacedTypes.length > 0
                ? resolveChild(FunctionType.getOrCreate(type.getMethodSignature(), replacedTypes.map(t => internChild(t))))
                : type;
        }
        if (realTypes === undefined) {
            return type;
        }
        if (type instanceof AliasType) {
            const newObjectType = this.replaceTypeWithReal(type.getOriginalType(), realTypes, visited);
            const replacedTypes = type.getRealGenericTypes()?.map(g => this.replaceTypeWithReal(g, realTypes, visited)) ?? realTypes;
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
        }
        if (type instanceof UnionType) {
            const types: Type[] = [];
            type.flatType().forEach(t => types.push(this.replaceTypeWithReal(t, realTypes, visited)));
            return resolveChild(
                UnionType.getOrCreate(types.map(t => internChild(t)), internChild(this.replaceTypeWithReal(type.getCurrType(), realTypes, visited)))
            );
        }
        if (type instanceof IntersectionType) {
            const types: Type[] = [];
            type.getTypes().forEach(t => types.push(this.replaceTypeWithReal(t, realTypes, visited)));
            return resolveChild(IntersectionType.getOrCreate(types.map(t => internChild(t))));
        }
        if (type instanceof ArrayType) {
            const replacedBaseType = this.replaceTypeWithReal(type.getBaseType(), realTypes, visited);
            return resolveChild(ArrayType.getOrCreate(internChild(replacedBaseType), type.getDimension()));
        }
        if (type instanceof TupleType) {
            let replacedTypes: Type[] = [];
            type.getTypes().forEach(t => replacedTypes.push(this.replaceTypeWithReal(t, realTypes, visited)));
            return resolveChild(TupleType.getOrCreate(replacedTypes.map(t => internChild(t))));
        }
        return type;
    }

    /**
     * Replace alias types with their original types
     *
     * This function recursively resolves alias types by following the chain of type aliases
     * until it reaches the original underlying type. If the input type is an alias type,
     * it will trace through to the non-alias type.
     *
     * @param type - The type to be replaced, which may be an alias type
     * @returns Returns the resolved original type; if the input is not an alias type, it returns the original type directly
     */
    public static replaceAliasType(type: Type): Type {
        let aliasType = type;
        while (aliasType instanceof AliasType) {
            aliasType = aliasType.getOriginalType();
        }
        return aliasType;
    }

    /**
     * Infer function type for generic type inference
     * @param argType Function argument type
     * @param paramSubSignature Parameter sub-signature
     * @param realTypes Array of real types
     */
    public static inferFunctionType(argType: FunctionType, paramSubSignature: MethodSubSignature | undefined, realTypes: Type[] | undefined): void {
        const returnType = argType.getMethodSignature().getMethodSubSignature().getReturnType();
        const declareType = paramSubSignature?.getReturnType();
        if (
            declareType instanceof GenericType &&
            realTypes &&
            !realTypes[declareType.getIndex()] &&
            !this.isUnclearType(returnType) &&
            !(returnType instanceof VoidType)
        ) {
            realTypes[declareType.getIndex()] = returnType;
        }
        const params = paramSubSignature?.getParameters();
        if (!params) {
            return;
        }
        argType
            .getMethodSignature()
            .getMethodSubSignature()
            .getParameters()
            .filter(p => !p.getName().startsWith(LEXICAL_ENV_NAME_PREFIX))
            .forEach((p, i) => {
                if (this.isUnclearType(p.getType())) {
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

    /**
     * Resolve Ark return statement, perform type inference processing
     * @param stmt The statement object that needs to be parsed
     * @param arkMethod The current Ark method
     */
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

    public static inferMethodFromImportNamespace(
        baseType: Type,
        expr: AbstractInvokeExpr,
        arkMethod: ArkMethod,
        methodName: string
    ): AbstractInvokeExpr | null {
        if (!(baseType instanceof AnnotationNamespaceType)) {
            return null;
        }
        const im = arkMethod.getDeclaringArkFile().getImportInfoBy(baseType.getNamespaceSignature().getNamespaceName());
        if (!im || !(im.getLazyExportInfo()?.getArkExport() instanceof ArkNamespace)) {
            return null;
        }
        const matchedNamespace = im.getLazyExportInfo()?.getArkExport() as ArkNamespace;
        const foundMethod = CxxModelUtils.findPropertyInNamespace(methodName, matchedNamespace);
        if (foundMethod instanceof ArkMethod) {
            let signature = foundMethod.matchMethodSignature(expr.getArgs());
            TypeInference.inferSignatureReturnType(signature, foundMethod);
            expr.setMethodSignature(signature);
            return expr instanceof ArkInstanceInvokeExpr ? new ArkStaticInvokeExpr(signature, expr.getArgs(), expr.getRealGenericTypes()) : expr;
        }
        return null;
    }

    public static inferNestedClassType(declareClass: ArkClass, baseType: ClassType, fieldName: string): [ArkClass, Type] | null {
        const arkClass = declareClass.getDeclaringArkFile().getScene().getClass(baseType.getClassSignature());
        if (!arkClass) {
            return null;
        }
        // 嵌套类以完整存储名 'field$Outer' 挂在 baseType 类的声明作用域顶层，
        // 拼归属签名直查（查询名含 $，原前缀模糊匹配本就不可命中，精确等价）
        const nestedClassName = fieldName + NAME_DELIMITER + baseType.getClassSignature().getClassName();
        const declNamespace = arkClass.getDeclaringArkNamespace();
        const nestedClass = declNamespace
            ? declNamespace.getClass(new ClassSignature(nestedClassName, declNamespace.getDeclaringFileID(), declNamespace.getNamespaceSigID()))
            : arkClass.getDeclaringArkFile().getClass(new ClassSignature(nestedClassName, arkClass.getDeclaringArkFile().getFileSigID()));
        if (!nestedClass) {
            return null;
        }
        const type = this.parseArkExport2Type(nestedClass);
        if (type) {
            return [nestedClass, type];
        }
        return null;
    }
}
