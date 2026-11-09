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

import { TypeInference } from '../common/TypeInference';
import { BasicBlock } from '../graph/BasicBlock';
import { MethodSignature } from '../model/ArkSignature';
import { SignatureCanonicalizerRegistry } from '../common/SignatureCanonicalizerRegistry';
import { SdkUtils } from '../common/SdkUtils';
import { Local } from './Local';
import {
    AliasType,
    AnyType,
    ArrayType,
    BigIntType,
    BooleanType,
    ClassType,
    EnumValueType,
    FunctionType,
    GenericType,
    NullType,
    NumberType,
    StringType,
    Type,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    expandHeldTypeIDs,
    internChild,
    resolveChild,
    getExistingID,
} from './Type';
import { EMPTY_USES, Value } from './Value';
import { AbstractFieldRef, AbstractRef, ArkInstanceFieldRef, ArkStaticFieldRef } from './Ref';
import { EMPTY_STRING, ValueUtil } from '../common/ValueUtil';
import { ArkMethod } from '../model/ArkMethod';
import { CONSTRUCT_SIGNATURE_NAME, UNKNOWN_FILE_NAME } from '../common/Const';
import { IRInference } from '../common/IRInference';
import { ImportInfo } from '../model/ArkImport';
import { ArkClass, ClassCategory } from '../model/ArkClass';
import { ArkField } from '../model/ArkField';
import { ModelUtils } from '../common/ModelUtils';
import { PointerType } from '../../frontend/cppFrontend/base/Type';
import { getCxxSourceFileExtensionSet } from '../../frontend/cppFrontend/utils/cppUtils';
import { ArkAssignStmt } from './Stmt';
import { FullPosition } from './Position';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'Expr');

const CXX_SOURCE_EXTENSION_SET = getCxxSourceFileExtensionSet();

function isCxxLikeFileName(fileName: string): boolean {
    const normalized = fileName.toLowerCase();
    for (const extension of CXX_SOURCE_EXTENSION_SET) {
        if (normalized.endsWith(extension)) {
            return true;
        }
    }
    return false;
}

/**
 * @category core/base/expr
 */
const IS_GENERIC_OR_ANY = (t: Type): boolean => t instanceof GenericType || t instanceof AnyType;

export abstract class AbstractExpr implements Value {
    abstract getUses(acc?: Value[]): Value[];

    abstract getType(): Type;

    abstract getTypeID(): number;

    abstract toString(): string;

    public getHeldTypeIDs(): number[] | undefined {
        return undefined;
    }

    public inferType(arkMethod: ArkMethod): AbstractExpr {
        return this;
    }
}

export abstract class AbstractInvokeExpr extends AbstractExpr {
    /** @internal formal MethodSigID。-1 = 未注册（temp-held）。*/
    private methodSigID!: number;
    /** @internal temp MethodSigID（索引表）。undefined = 纯 formal 路径。*/
    private tempMethodSigID?: number;
    private args: Value[];
    private realGenericTypeIDs?: number[];
    private spreadFlags?: boolean[]; // flags to indicate whether the argument is spread, which is undefined  when no spread argument exists.
    /** Absolute `name(...)` span captured from the CallExpression AST at IR construction. */
    private invokeFullPosition?: FullPosition;

    constructor(methodSignature: MethodSignature, args: Value[], realGenericTypes?: Type[], spreadFlags?: boolean[]);
    constructor(methodSignature: MethodSignature, args: Value[], realGenericTypeIDs?: number[], spreadFlags?: boolean[]);
    constructor(methodSignature: MethodSignature, args: Value[], realGenericArgs?: Type[] | number[], spreadFlags?: boolean[]) {
        super();
        this.args = args;
        if (realGenericArgs !== undefined) {
            if (typeof realGenericArgs[0] === 'number') {
                this.realGenericTypeIDs = [...(realGenericArgs as number[])];
            } else {
                this.realGenericTypeIDs = (realGenericArgs as Type[]).map(t => internChild(t));
            }
        }
        this.spreadFlags = spreadFlags;
        this.route(methodSignature);
    }

    private route(methodSignature: MethodSignature): void {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (methodSignature.isUnclear()) {
            this.methodSigID = -1;
            this.tempMethodSigID = reg.tempMethodSigCanonicalizer.register(methodSignature);
            return;
        }
        const existingId = reg.methodSigCanonicalizer.getExistingId(methodSignature);
        if (existingId !== -1) {
            if (this.tempMethodSigID !== undefined) {
                reg.tempMethodSigCanonicalizer.retireWithReplacement(this.tempMethodSigID, existingId);
            }
            this.methodSigID = existingId;
            this.tempMethodSigID = undefined;
        } else {
            logger.error(`AbstractInvokeExpr: clear MethodSignature not interned (route) — routing to temp defensively: ${methodSignature.toString()}`);
            this.methodSigID = -1;
            this.tempMethodSigID = reg.tempMethodSigCanonicalizer.register(methodSignature);
        }
    }

    /**
     * Returns the absolute full position of `methodName(...)` captured from the AST,
     * or undefined when this invoke was synthesized during IR construction.
     */
    public getInvokeFullPosition(): FullPosition | undefined {
        return this.invokeFullPosition;
    }

    public setInvokeFullPosition(invokeFullPosition: FullPosition): void {
        this.invokeFullPosition = invokeFullPosition;
    }

    /**
     * Get method Signature. The method signature is consist of ClassSignature and MethodSubSignature.
     * It is the unique flag of a method. It is usually used to compose a expression string in ArkIRTransformer.
     * @returns The class method signature, such as ArkStaticInvokeExpr.
     * @example
     * 1. 3AC information composed of getMethodSignature ().

     ```typescript
     let strs: string[] = [];
     strs.push('staticinvoke <');
     strs.push(this.getMethodSignature().toString());
     strs.push('>(');
     ```
     */
    public getMethodSignature(): MethodSignature {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        if (this.methodSigID >= 0) {
            return reg.methodSigCanonicalizer.get(this.methodSigID)!;
        }
        if (this.tempMethodSigID !== undefined) {
            const sig = reg.tempMethodSigCanonicalizer.get(this.tempMethodSigID);
            if (sig !== undefined) {
                return sig;
            }
            const formalId = reg.tempMethodSigCanonicalizer.getReplacement(this.tempMethodSigID);
            if (formalId !== -1) {
                const formalSig = reg.methodSigCanonicalizer.get(formalId);
                if (formalSig !== undefined) {
                    this.methodSigID = formalId;
                    return formalSig;
                }
            }
        }
        throw new Error('AbstractInvokeExpr has no signature');
    }

    public setMethodSignature(newMethodSignature: MethodSignature): void {
        this.route(newMethodSignature);
    }

    /** @internal Get the formal MethodSigID. Returns -1 if not interned (temp-held). */
    public getMethodSigID(): number {
        return this.methodSigID;
    }

    /** @internal Get the temp MethodSigID for the unresolved-signature registration. */
    public getTempSigID(): number | undefined {
        return this.tempMethodSigID;
    }

    /** @internal 纯 retire，新签名依旧是temp，且会在别处构造。*/
    public retireTemp(): void {
        if (this.methodSigID === -1 && this.tempMethodSigID !== undefined) {
            SignatureCanonicalizerRegistry.getInstance().tempMethodSigCanonicalizer.retire(this.tempMethodSigID);
        }
    }

    /**
     * Returns an argument used in the expression according to its index.
     * @param index - the index of the argument.
     * @returns An argument used in the expression.
     */
    public getArg(index: number): Value {
        return this.args[index];
    }

    /**
     * Returns an **array** of arguments used in the expression.
     * @returns An **array** of arguments used in the expression.
     * @example
     * 1. get args number.

     ```typescript
     const argsNum = expr.getArgs().length;
     if (argsNum < 5) {
     ... ...
     }
     ```

     2. iterate arg based on expression

     ```typescript
     for (const arg of this.getArgs()) {
     strs.push(arg.toString());
     strs.push(', ');
     }
     ```
     */
    public getArgs(): Value[] {
        return this.args;
    }

    public setArgs(newArgs: Value[]): void {
        this.args = newArgs;
    }

    public getType(): Type {
        const type = this.getMethodSignature().getType();
        if (TypeInference.checkType(type, IS_GENERIC_OR_ANY) && this.realGenericTypeIDs) {
            return TypeInference.replaceTypeWithReal(type, this.getRealGenericTypes());
        }
        return type;
    }

    public getTypeID(): number {
        return internChild(this.getType());
    }

    public getRealGenericTypes(): Type[] | undefined {
        return this.realGenericTypeIDs?.map(id => resolveChild(id));
    }

    public getRealGenericTypeIDs(): number[] | undefined {
        return this.realGenericTypeIDs ? [...this.realGenericTypeIDs] : undefined;
    }

    public getHeldTypeIDs(): number[] | undefined {
        if (this.realGenericTypeIDs === undefined) {
            return undefined;
        }
        return this.realGenericTypeIDs.flatMap(expandHeldTypeIDs);
    }

    public setRealGenericTypes(realTypes: Type[] | undefined): void {
        if (realTypes) {
            this.realGenericTypeIDs = realTypes.map(t => internChild(t));
        }
    }

    public setRealGenericTypeIDs(ids: number[] | undefined): void {
        if (ids) {
            this.realGenericTypeIDs = [...ids];
        }
    }

    public getSpreadFlags(): boolean[] | undefined {
        return this.spreadFlags;
    }

    public getUses(acc: Value[] = []): Value[] {
        const args = this.args;
        for (let i = 0; i < args.length; i++) {
            acc.push(args[i]);
        }
        for (let i = 0; i < args.length; i++) {
            args[i].getUses(acc);
        }
        return acc;
    }

    /**
     *Convert parameter list to string representation
     *@ returns the formatted parameter string, including parentheses and parameter list
     */
    protected argsToString(): string {
        const strs: string[] = [];
        strs.push('(');
        if (this.getArgs().length > 0) {
            for (let i = 0; i < this.getArgs().length; i++) {
                if (this.spreadFlags && this.spreadFlags[i]) {
                    strs.push('...');
                }
                strs.push(this.getArgs()[i].toString());
                strs.push(', ');
            }
            strs.pop();
        }
        strs.push(')');
        return strs.join('');
    }
}

export class ArkInstanceInvokeExpr extends AbstractInvokeExpr {
    private base: Local;

    constructor(base: Local, methodSignature: MethodSignature, args: Value[], realGenericTypes?: Type[] | number[], spreadFlags?: boolean[]) {
        super(methodSignature, args, realGenericTypes as Type[] | undefined, spreadFlags);
        this.base = base;
    }

    /**
     * Returns the local of the instance of invoke expression.
     * @returns The local of the invoke expression's instance..
     */
    public getBase(): Local {
        return this.base;
    }

    public setBase(newBase: Local): void {
        this.base = newBase;
    }

    /**
     * Returns an **array** of values used in this invoke expression,
     * including all arguments and values each argument used.
     * For {@link ArkInstanceInvokeExpr}, the return also contains the caller base and uses of base.
     * @returns An **array** of arguments used in the invoke expression.
     */
    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.base);
        this.base.getUses(acc);
        const args = this.getArgs();
        for (let i = 0; i < args.length; i++) {
            acc.push(args[i]);
        }
        for (let i = 0; i < args.length; i++) {
            args[i].getUses(acc);
        }
        return acc;
    }

    public toString(): string {
        let strs: string[] = [];
        strs.push('instanceinvoke ');
        strs.push(this.base.toString());
        strs.push('.<');
        strs.push(this.getMethodSignature().toString());
        strs.push('>');
        strs.push(super.argsToString());
        return strs.join('');
    }

    public inferType(arkMethod: ArkMethod): AbstractInvokeExpr {
        return IRInference.inferInstanceInvokeExpr(this, arkMethod);
    }
}

export class ArkStaticInvokeExpr extends AbstractInvokeExpr {
    constructor(methodSignature: MethodSignature, args: Value[], realGenericTypes?: Type[] | number[], spreadFlags?: boolean[]) {
        super(methodSignature, args, realGenericTypes as Type[] | undefined, spreadFlags);
    }

    public toString(): string {
        let strs: string[] = [];
        strs.push('staticinvoke <');
        strs.push(this.getMethodSignature().toString());
        strs.push('>');
        strs.push(super.argsToString());
        return strs.join('');
    }

    public inferType(arkMethod: ArkMethod): AbstractInvokeExpr {
        return IRInference.inferStaticInvokeExpr(this, arkMethod);
    }
}

/**
 *     1. Local PtrInvokeExpr
 *
 *      ```typescript
 *      func foo():void {
 *      }
 *      let ptr = foo;
 *      ptr();
 *      ```
 *     2. FieldRef PtrInvokeExpr
 *
 *      ```typescript
 *      class A {
 *          b:()=> void()
 *      }
 *      new A().b()
 *      ```
 */
export class ArkPtrInvokeExpr extends AbstractInvokeExpr {
    private funPtr: Local | AbstractFieldRef;

    constructor(methodSignature: MethodSignature, ptr: Local | AbstractFieldRef, args: Value[], realGenericTypes?: Type[] | number[], spreadFlags?: boolean[]) {
        super(methodSignature, args, realGenericTypes as Type[] | undefined, spreadFlags);
        this.funPtr = ptr;
    }

    public setFunPtrLocal(ptr: Local | AbstractFieldRef): void {
        this.funPtr = ptr;
    }

    public getFuncPtrLocal(): Local | AbstractFieldRef {
        return this.funPtr;
    }

    /**
     *Infer the type of function call expression
     *@ param arkMethod - Ark method object currently analyzed
     *@ returns The abstract calling expression after inference
     */
    public inferType(arkMethod: ArkMethod): AbstractInvokeExpr {
        this.getArgs().forEach(arg => TypeInference.inferValueType(arg, arkMethod));
        // CXX: If it is a Cxx function pointer, it is necessary to obtain its baseType to get method signature.
        let typeWithoutPtr = this.funPtr.getType();
        if (typeWithoutPtr instanceof PointerType) {
            typeWithoutPtr = typeWithoutPtr.getBaseType();
        }
        if (typeWithoutPtr instanceof FunctionType) {
            this.setMethodSignature(typeWithoutPtr.getMethodSignature());
        }
        IRInference.inferArgs(this, arkMethod);
        return IRInference.inferStaticInvokeExpr(this, arkMethod);
    }

    public toString(): string {
        let strs: string[] = [];
        strs.push('ptrinvoke ');
        let sig = this.getMethodSignature();
        const sigFileName = sig.getDeclaringClassSignature().getDeclaringFileSignature().getFileName();
        if (sigFileName === UNKNOWN_FILE_NAME) {
            let ptrType = this.funPtr.getType();
            if (ptrType instanceof PointerType) {
                ptrType = ptrType.getBaseType();
            }
            if (ptrType instanceof FunctionType) {
                const ptrSig = ptrType.getMethodSignature();
                const ptrFileName = ptrSig.getDeclaringClassSignature().getDeclaringFileSignature().getFileName().toLowerCase();
                const isCxxPtrSig = isCxxLikeFileName(ptrFileName);
                if (isCxxPtrSig) {
                    sig = ptrSig;
                }
            }
        }
        const fileName = sig.getDeclaringClassSignature().getDeclaringFileSignature().getFileName().toLowerCase();
        const isCxxFile = isCxxLikeFileName(fileName);
        const ptrDeclFileName =
            this.funPtr instanceof Local
                ? (this.funPtr.getDeclaringStmt()?.getCfg()?.getDeclaringMethod()?.getDeclaringArkFile().getName().toLowerCase() ?? '')
                : '';
        const isCxxPtrDecl = isCxxLikeFileName(ptrDeclFileName);
        const isUnknownCxxLike = sigFileName === UNKNOWN_FILE_NAME && isCxxPtrDecl;
        let ptrName: string = '';
        if (this.funPtr instanceof Local) {
            ptrName = this.funPtr.getName();
        } else if (this.funPtr instanceof ArkInstanceFieldRef) {
            ptrName = this.funPtr.getBase().getName() + '.' + this.funPtr.getFieldName();
        } else if (this.funPtr instanceof ArkStaticFieldRef) {
            ptrName = this.funPtr.getFieldName();
        }
        if (!isCxxFile && !isUnknownCxxLike) {
            strs.push(ptrName);
        }
        strs.push('<');
        // C++ function-pointer calls should render the dynamic callee variable/member name (ptrName),
        // because the static method signature name is often generic or unknown at this point.
        // TS/ArkTS keeps the declared signature name directly and does not need this pointer-name rewrite.
        if ((isCxxFile || isUnknownCxxLike) && ptrName) {
            strs.push(sig.toString().replace(/\.([^.()]+)\(/, `.${ptrName}(`));
        } else {
            strs.push(sig.toString());
        }
        strs.push('>');
        strs.push(super.argsToString());
        return strs.join('');
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.getFuncPtrLocal());
        const args = this.getArgs();
        for (let i = 0; i < args.length; i++) {
            acc.push(args[i]);
        }
        for (let i = 0; i < args.length; i++) {
            args[i].getUses(acc);
        }
        return acc;
    }
}

export class ArkNewExpr extends AbstractExpr {
    private classTypeID: number;

    constructor(classType: ClassType);
    constructor(classTypeID: number);
    constructor(classTypeOrID: ClassType | number) {
        super();
        if (typeof classTypeOrID === 'number') {
            this.classTypeID = classTypeOrID;
        } else {
            this.classTypeID = internChild(classTypeOrID);
        }
    }

    public getClassType(): ClassType {
        return resolveChild(this.classTypeID) as ClassType;
    }

    public getUses(acc?: Value[]): Value[] {
        return acc ?? EMPTY_USES;
    }

    public getType(): Type {
        return this.getClassType();
    }

    public getTypeID(): number {
        return this.classTypeID;
    }

    /** @internal 持有写回——非变异化演进的演进端（对齐 inferType 的自写形态）。 */
    public setClassTypeID(id: number): void {
        this.classTypeID = id;
    }

    public getHeldTypeIDs(): number[] {
        return expandHeldTypeIDs(this.classTypeID);
    }

    public toString(): string {
        return 'new ' + this.getClassType();
    }

    /**
     *Inference type method
     *@ param arkMethod - Ark method object, the context used for type inference
     *@ returns the ArkNewExpr instance of the current object
     */
    public inferType(arkMethod: ArkMethod): ArkNewExpr {
        const classSignature = this.getClassType().getClassSignature();
        if (classSignature.getDeclaringFileSignature().getFileName() !== UNKNOWN_FILE_NAME) {
            return this;
        }
        const className = classSignature.getClassName();
        const typeID: number | undefined = ModelUtils.findDeclaredLocalType(className, arkMethod, 1);
        let type: Type | undefined | null = typeID ? resolveChild(typeID) : undefined;
        if (TypeInference.isUnclearType(type)) {
            // Deterministic local-class resolution along the method scope chain before
            // the file-level fuzzy name search.
            const localClass = ModelUtils.findLocalClassInMethodChain(className, arkMethod);
            if (localClass) {
                type = localClass.getSignature().getClassType();
            }
        }
        if (TypeInference.isUnclearType(type)) {
            const evolvedTypeID = TypeInference.inferUnclearRefName(className, arkMethod.getDeclaringArkClass(), arkMethod);
            if (evolvedTypeID) {
                type = resolveChild(evolvedTypeID);
            }
        }
        // If the type is an alias type, replace with the original type
        if (type instanceof AliasType) {
            const originalType = TypeInference.replaceAliasType(type);
            if (originalType instanceof FunctionType) {
                type = originalType.getMethodSignature().getMethodSubSignature().getReturnType();
            } else {
                type = originalType;
            }
        }
        if (type && type instanceof ClassType) {
            const instanceType = this.constructorSignature(type, arkMethod) ?? type;
            const currentRealTypes = this.getClassType().getRealGenericTypes();
            const evolvedTypes = TypeInference.inferRealGenericTypes(currentRealTypes, arkMethod.getDeclaringArkClass());
            const realTypeIDs = evolvedTypes !== undefined ? evolvedTypes.map(t => internChild(t)) : undefined;
            this.classTypeID = ClassType.getOrCreate(instanceType.getClassSignature(), realTypeIDs);
        }
        return this;
    }

    private constructorSignature(type: ClassType, arkMethod: ArkMethod): ClassType | undefined {
        const scene = arkMethod.getDeclaringArkFile().getScene();
        const classConstructor = scene.getClass(type.getClassSignature());
        if (classConstructor?.getCategory() === ClassCategory.INTERFACE) {
            // interface 的 construct-signature 可能在 var 侧构造器类上（如interface Object 的构造签名在 ObjectConstructor）——多实体探测
            const candidates = [classConstructor, ...SdkUtils.getSdkGlobalMemberClasses(classConstructor.getName())];
            for (const candidate of candidates) {
                const returnType = candidate.getMethodWithName(CONSTRUCT_SIGNATURE_NAME)?.getReturnType();
                if (returnType) {
                    const replaced = TypeInference.replaceAliasType(returnType);
                    return replaced instanceof ClassType ? replaced : undefined;
                }
            }
        }
        return undefined;
    }
}

export class ArkNewArrayExpr extends AbstractExpr {
    private baseTypeID: number;
    private size: Value;

    private fromLiteral: boolean;

    constructor(baseType: Type, size: Value, fromLiteral?: boolean);
    constructor(baseTypeID: number, size: Value, fromLiteral?: boolean);
    constructor(baseTypeOrID: Type | number, size: Value, fromLiteral: boolean = false) {
        super();
        if (typeof baseTypeOrID === 'number') {
            this.baseTypeID = baseTypeOrID;
        } else {
            this.baseTypeID = internChild(baseTypeOrID);
        }
        this.size = size;
        this.fromLiteral = fromLiteral;
    }

    public getSize(): Value {
        return this.size;
    }

    public setSize(newSize: Value): void {
        this.size = newSize;
    }

    public getTypeID(): number {
        return ArrayType.getOrCreate(this.baseTypeID, 1);
    }

    public getHeldTypeIDs(): number[] {
        return expandHeldTypeIDs(this.baseTypeID);
    }

    public getType(): ArrayType {
        return resolveChild(this.getTypeID()) as ArrayType;
    }

    public getBaseType(): Type {
        return resolveChild(this.baseTypeID);
    }

    public setBaseType(newType: Type): void {
        this.baseTypeID = internChild(newType);
    }

    public setBaseTypeID(id: number): void {
        this.baseTypeID = id;
    }

    public isFromLiteral(): boolean {
        return this.fromLiteral;
    }

    public inferType(arkMethod: ArkMethod): ArkNewArrayExpr {
        const type = TypeInference.inferUnclearedType(this.getBaseType(), arkMethod.getDeclaringArkClass());
        if (type) {
            this.baseTypeID = type;
        }
        return this;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.size);
        this.size.getUses(acc);
        return acc;
    }

    public toString(): string {
        return 'newarray (' + this.getBaseType() + ')[' + this.size + ']';
    }
}

/**
 * delete expression in TS/ArkTS/C++
 *  1. TS/ArkTS: delete a.b
 *  2. c++: delete a / delete a.b / delete a->b
 */
export class ArkDeleteExpr extends AbstractExpr {
    private field: AbstractFieldRef | Value;

    constructor(field: AbstractFieldRef | Value) {
        super();
        this.field = field;
    }

    public getField(): AbstractFieldRef | Value {
        return this.field;
    }

    public setField(newField: AbstractFieldRef | Value): void {
        this.field = newField;
    }

    public getType(): Type {
        return BooleanType.getInstance();
    }

    public getTypeID(): number {
        return BooleanType.getInstanceID();
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.field);
        this.field.getUses(acc);
        return acc;
    }

    public toString(): string {
        return 'delete ' + this.field;
    }
}

export class ArkAwaitExpr extends AbstractExpr {
    private promise: Value;

    constructor(promise: Value) {
        super();
        this.promise = promise;
    }

    public getPromise(): Value {
        return this.promise;
    }

    public setPromise(newPromise: Value): void {
        this.promise = newPromise;
    }

    public getType(): Type {
        return TypeInference.unwrapPromiseType(this.promise.getType());
    }

    public getTypeID(): number {
        return internChild(this.getType());
    }

    public inferType(arkMethod: ArkMethod): ArkAwaitExpr {
        TypeInference.inferValueType(this.promise, arkMethod);
        return this;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.promise);
        this.promise.getUses(acc);
        return acc;
    }

    public toString(): string {
        const str = 'await ' + this.promise;
        return str;
    }
}

export class ArkYieldExpr extends AbstractExpr {
    private yieldValue: Value;

    constructor(yieldValue: Value) {
        super();
        this.yieldValue = yieldValue;
    }

    public getYieldValue(): Value {
        return this.yieldValue;
    }

    public setYieldValue(newYieldValue: Value): void {
        this.yieldValue = newYieldValue;
    }

    public getType(): Type {
        return this.yieldValue.getType();
    }

    public getTypeID(): number {
        return this.yieldValue.getTypeID();
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.yieldValue);
        this.yieldValue.getUses(acc);
        return acc;
    }

    public toString(): string {
        const str = 'yield ' + this.yieldValue;
        return str;
    }
}

export enum NormalBinaryOperator {
    // TODO: unfold it
    NullishCoalescing = '??',

    // arithmetic
    Exponentiation = '**',
    Division = '/',
    Addition = '+',
    Subtraction = '-',
    Multiplication = '*',
    Remainder = '%',

    // shift
    LeftShift = '<<',
    RightShift = '>>',
    UnsignedRightShift = '>>>',

    // Bitwise
    BitwiseAnd = '&',
    BitwiseOr = '|',
    BitwiseXor = '^',

    // Logical
    LogicalAnd = '&&',
    LogicalOr = '||',
}

export enum RelationalBinaryOperator {
    LessThan = '<',
    LessThanOrEqual = '<=',
    GreaterThan = '>',
    GreaterThanOrEqual = '>=',
    Equality = '==',
    InEquality = '!=',
    StrictEquality = '===',
    StrictInequality = '!==',
    isPropertyOf = 'in',
}

export type BinaryOperator = NormalBinaryOperator | RelationalBinaryOperator;

// Binary operation expression
export abstract class AbstractBinopExpr extends AbstractExpr {
    protected op1: Value;
    protected op2: Value;
    protected operator: BinaryOperator;

    protected typeID: number = 0;

    constructor(op1: Value, op2: Value, operator: BinaryOperator) {
        super();
        this.op1 = op1;
        this.op2 = op2;
        this.operator = operator;
    }

    /**
     * Returns the first operand in the binary operation expression.
     * For example, the first operand in `a + b;` is `a`.
     * @returns The first operand in the binary operation expression.
     */
    public getOp1(): Value {
        return this.op1;
    }

    public setOp1(newOp1: Value): void {
        this.op1 = newOp1;
    }

    /**
     * Returns the second operand in the binary operation expression.
     * For example, the second operand in `a + b;` is `b`.
     * @returns The second operand in the binary operation expression.
     */
    public getOp2(): Value {
        return this.op2;
    }

    public setOp2(newOp2: Value): void {
        this.op2 = newOp2;
    }

    /**
     * Get the binary operator from the statement.
     * The binary operator can be divided into two categories,
     * one is the normal binary operator and the other is relational binary operator.
     * @returns The binary operator from the statement.
     * @example
     ```typescript
     if (expr instanceof AbstractBinopExpr) {
     let op1: Value = expr.getOp1();
     let op2: Value = expr.getOp2();
     let operator: string = expr.getOperator();
     ... ...
     }
     ```
     */
    public getOperator(): BinaryOperator {
        return this.operator;
    }

    public getType(): Type {
        if (this.typeID === 0) {
            this.setType();
        }
        return resolveChild(this.typeID);
    }

    public getTypeID(): number {
        if (this.typeID === 0) {
            this.setType();
        }
        return this.typeID;
    }

    public getHeldTypeIDs(): number[] {
        return expandHeldTypeIDs(this.typeID);
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.op1);
        this.op1.getUses(acc);
        acc.push(this.op2);
        this.op2.getUses(acc);
        return acc;
    }

    public toString(): string {
        return this.op1 + ' ' + this.operator + ' ' + this.op2;
    }

    protected inferOpType(op: Value, arkMethod: ArkMethod): void {
        TypeInference.inferValueType(op, arkMethod);
    }

    private parseType(op: Type): Type {
        if (op instanceof UnionType) {
            return op.getCurrType();
        } else if (op instanceof EnumValueType) {
            return op.getConstant()?.getType() || op;
        }
        return op;
    }

    public setType(): void {
        let op1Type = this.parseType(this.op1.getType());
        let op2Type = this.parseType(this.op2.getType());
        let type: Type = UnknownType.getInstance();
        switch (this.operator) {
            case '+':
                if (op1Type === StringType.getInstance() || op2Type === StringType.getInstance()) {
                    type = StringType.getInstance();
                }
                if (op1Type === NumberType.getInstance() && op2Type === NumberType.getInstance()) {
                    type = NumberType.getInstance();
                }
                if (op1Type === BigIntType.getInstance() && op2Type === BigIntType.getInstance()) {
                    type = BigIntType.getInstance();
                }
                break;
            case '-':
            case '*':
            case '/':
            case '%':
            case '**':
                if (op1Type === BigIntType.getInstance() || op2Type === BigIntType.getInstance()) {
                    type = BigIntType.getInstance();
                } else {
                    type = NumberType.getInstance();
                }
                break;
            case '!=':
            case '!==':
            case '<':
            case '>':
            case '<=':
            case '>=':
            case '&&':
            case '||':
            case '==':
            case '===':
            case 'in':
                type = BooleanType.getInstance();
                break;
            case '&':
            case '|':
            case '^':
            case '<<':
            case '>>':
                if (op1Type === NumberType.getInstance() && op2Type === NumberType.getInstance()) {
                    type = NumberType.getInstance();
                }
                if (op1Type === BigIntType.getInstance() && op2Type === BigIntType.getInstance()) {
                    type = BigIntType.getInstance();
                }
                break;
            case '>>>':
                if (op1Type === NumberType.getInstance() && op2Type === NumberType.getInstance()) {
                    type = NumberType.getInstance();
                }
                break;
            case '??':
                if (op1Type === UnknownType.getInstance() || op1Type === UndefinedType.getInstance() || op1Type === NullType.getInstance()) {
                    type = op2Type;
                } else {
                    type = op1Type;
                }
                break;
            default:
        }
        this.typeID = internChild(type);
    }

    public setOperator(operator: BinaryOperator): void {
        this.operator = operator;
    }

    public inferType(arkMethod: ArkMethod): AbstractBinopExpr {
        this.inferOpType(this.op1, arkMethod);
        this.inferOpType(this.op2, arkMethod);
        this.setType();
        return this;
    }
}

export class ArkConditionExpr extends AbstractBinopExpr {
    constructor(op1: Value, op2: Value, operator: RelationalBinaryOperator) {
        super(op1, op2, operator);
    }

    public inferType(arkMethod: ArkMethod): ArkConditionExpr {
        this.inferOpType(this.op1, arkMethod);
        const op1Type = this.op1.getType();
        this.typeID = internChild(BooleanType.getInstance());
        if (this.operator !== RelationalBinaryOperator.InEquality || this.op2 !== ValueUtil.getOrCreateNumberConst(0)) {
            this.inferOpType(this.getOp2(), arkMethod);
            return this;
        }
        if (op1Type instanceof StringType) {
            this.op2 = ValueUtil.createStringConst(EMPTY_STRING);
        } else if (op1Type instanceof BooleanType) {
            this.op2 = ValueUtil.getBooleanConstant(false);
        } else if (op1Type instanceof ClassType || op1Type instanceof UnknownType || op1Type instanceof UnclearReferenceType) {
            const newOp1 = this.isValueAssignWithLogicalNotExpr(this.op1);
            if (newOp1) {
                this.op1 = newOp1;
                this.operator = RelationalBinaryOperator.Equality;
            }
            this.op2 = ValueUtil.getUndefinedConst();
        } else if (op1Type instanceof UnionType) {
            if (this.isClassTypeUnionNullUndefined(op1Type)) {
                const newOp1 = this.isValueAssignWithLogicalNotExpr(this.op1);
                if (newOp1) {
                    this.op1 = newOp1;
                    this.operator = RelationalBinaryOperator.Equality;
                }
                this.op2 = ValueUtil.getUndefinedConst();
            }
        }
        return this;
    }

    public fillType(): void {
        this.typeID = internChild(BooleanType.getInstance());
    }

    private isValueAssignWithLogicalNotExpr(op: Value): Value | null {
        if (!(op instanceof Local)) {
            return null;
        }
        const declaringStmt = op.getDeclaringStmt();
        if (!declaringStmt || !(declaringStmt instanceof ArkAssignStmt)) {
            return null;
        }
        const rightOp = declaringStmt.getRightOp();
        if (rightOp instanceof ArkUnopExpr && rightOp.getOperator() === UnaryOperator.LogicalNot) {
            return rightOp.getOp();
        }
        return null;
    }

    private isClassTypeUnionNullUndefined(unionType: UnionType): boolean {
        const types = unionType.getTypes();
        let findClassType = false;
        for (const t of types) {
            if (t instanceof NullType || t instanceof UndefinedType) {
                continue;
            }
            if (t instanceof ClassType) {
                if (findClassType) {
                    return false;
                }
                findClassType = true;
                continue;
            }
            return false;
        }
        return findClassType;
    }
}

export class ArkNormalBinopExpr extends AbstractBinopExpr {
    constructor(op1: Value, op2: Value, operator: NormalBinaryOperator) {
        super(op1, op2, operator);
    }
}

export class ArkTypeOfExpr extends AbstractExpr {
    private op: Value;

    constructor(op: Value) {
        super();
        this.op = op;
    }

    public getOp(): Value {
        return this.op;
    }

    public setOp(newOp: Value): void {
        this.op = newOp;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.op);
        this.op.getUses(acc);
        return acc;
    }

    public getType(): Type {
        return this.op.getType();
    }

    public getTypeID(): number {
        return this.op.getTypeID();
    }

    public toString(): string {
        return 'typeof ' + this.op;
    }

    public inferType(arkMethod: ArkMethod): AbstractExpr {
        if (this.op instanceof AbstractRef || this.op instanceof AbstractExpr) {
            this.op.inferType(arkMethod);
        }
        return this;
    }
}

export class ArkInstanceOfExpr extends AbstractExpr {
    private op: Value;
    private checkTypeID: number;

    constructor(op: Value, checkType: Type);
    constructor(op: Value, checkTypeID: number);
    constructor(op: Value, checkTypeOrID: Type | number) {
        super();
        this.op = op;
        if (typeof checkTypeOrID === 'number') {
            this.checkTypeID = checkTypeOrID;
        } else {
            this.checkTypeID = internChild(checkTypeOrID);
        }
    }

    public getOp(): Value {
        return this.op;
    }

    public setOp(newOp: Value): void {
        this.op = newOp;
    }

    public getCheckType(): Type {
        return resolveChild(this.checkTypeID);
    }

    public getHeldTypeIDs(): number[] {
        return expandHeldTypeIDs(this.checkTypeID);
    }

    public setCheckType(type: Type): void {
        this.checkTypeID = internChild(type);
    }

    public setCheckTypeID(id: number): void {
        this.checkTypeID = id;
    }

    public getType(): Type {
        return BooleanType.getInstance();
    }

    public getTypeID(): number {
        return BooleanType.getInstanceID();
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.op);
        this.op.getUses(acc);
        return acc;
    }

    public toString(): string {
        return this.op + ' instanceof ' + this.getCheckType();
    }

    public inferType(arkMethod: ArkMethod): AbstractExpr {
        TypeInference.inferValueType(this.op, arkMethod);
        if (TypeInference.isUnclearType(this.getCheckType())) {
            const newTypeID = TypeInference.inferUnclearedType(this.getCheckType(), arkMethod.getDeclaringArkClass());
            if (newTypeID) {
                this.checkTypeID = newTypeID;
            }
        }
        return this;
    }
}

// Type conversion
export class ArkCastExpr extends AbstractExpr {
    private op: Value;
    private typeID: number;

    constructor(op: Value, type: Type);
    constructor(op: Value, typeID: number);
    constructor(op: Value, typeOrID: Type | number) {
        super();
        this.op = op;
        if (typeof typeOrID === 'number') {
            this.typeID = typeOrID;
        } else {
            this.typeID = internChild(typeOrID);
        }
    }

    public getOp(): Value {
        return this.op;
    }

    public setOp(newOp: Value): void {
        this.op = newOp;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.op);
        this.op.getUses(acc);
        return acc;
    }

    public getType(): Type {
        return resolveChild(this.typeID);
    }

    public getTypeID(): number {
        return this.typeID;
    }

    public getHeldTypeIDs(): number[] {
        return expandHeldTypeIDs(this.typeID);
    }

    public setType(type: Type): void {
        this.typeID = internChild(type);
    }

    public setTypeID(id: number): void {
        this.typeID = id;
    }

    public inferType(arkMethod: ArkMethod): AbstractExpr {
        if (TypeInference.isUnclearType(this.getType())) {
            const typeID = TypeInference.inferUnclearedType(this.getType(), arkMethod.getDeclaringArkClass()) ?? this.op.getTypeID();
            if (typeID > 0) {
                this.typeID = typeID;
                IRInference.inferRightWithSdkType(resolveChild(typeID), this.op.getType(), arkMethod.getDeclaringArkClass());
            }
        }
        return this;
    }

    public toString(): string {
        return '<' + this.getType() + '>' + this.op;
    }
}

export class ArkPhiExpr extends AbstractExpr {
    private args: Local[];
    private argToBlock: Map<Local, BasicBlock>;

    constructor() {
        super();
        this.args = [];
        this.argToBlock = new Map();
    }

    public getUses(acc: Value[] = []): Value[] {
        const args = this.args;
        for (let i = 0; i < args.length; i++) {
            acc.push(args[i]);
        }
        return acc;
    }

    public getArgs(): Local[] {
        return this.args;
    }

    public setArgs(args: Local[]): void {
        this.args = args;
    }

    public getArgToBlock(): Map<Local, BasicBlock> {
        return this.argToBlock;
    }

    public setArgToBlock(argToBlock: Map<Local, BasicBlock>): void {
        this.argToBlock = argToBlock;
    }

    public getType(): Type {
        return this.args[0].getType();
    }

    public getTypeID(): number {
        return this.args[0].getTypeID();
    }

    public toString(): string {
        let strs: string[] = [];
        strs.push('phi(');
        if (this.args.length > 0) {
            for (const arg of this.args) {
                strs.push(arg.toString());
                strs.push(', ');
            }
            strs.pop();
        }
        strs.push(')');
        return strs.join('');
    }
}

export enum UnaryOperator {
    Neg = '-',
    BitwiseNot = '~',
    LogicalNot = '!',
    // The following are C++ specific unary operator.
    Addr = '&', // address-of operator
    Deref = '*', // dereference operator
}

// unary operation expression
export class ArkUnopExpr extends AbstractExpr {
    private op: Value;
    private operator: UnaryOperator;

    constructor(op: Value, operator: UnaryOperator) {
        super();
        this.op = op;
        this.operator = operator;
    }

    public getUses(acc: Value[] = []): Value[] {
        acc.push(this.op);
        this.op.getUses(acc);
        return acc;
    }

    public getOp(): Value {
        return this.op;
    }

    public setOp(newOp: Value): void {
        this.op = newOp;
    }

    public getType(): Type {
        return this.op.getType();
    }

    public getTypeID(): number {
        return this.op.getTypeID();
    }

    /**
     * Get the unary operator from the statement, such as `-`,`~`,`!`.
     * @returns the unary operator of a statement.
     */
    public getOperator(): UnaryOperator {
        return this.operator;
    }

    public toString(): string {
        return this.operator + this.op;
    }
}

export type AliasTypeOriginalModel = Type | ImportInfo | Local | ArkClass | ArkMethod | ArkField;

/**
 * Expression of the right hand of the type alias definition statement.
 * @category core/base/expr
 * @extends AbstractExpr
 * @example
 ```typescript
 let a: number = 123;
 type ABC = typeof a;
 ```
 * The AliasTypeExpr of the previous statement is with local 'a' as the 'originalObject' and 'transferWithTypeOf' is true.
 *
 * The Following case: import type with no clause name is not supported now,
 * whose 'originalObject' is {@link ImportInfo} with 'null' 'lazyExportInfo'.
 ```typescript
 let a = typeof import('./abc');
 ```
 */
export class AliasTypeExpr extends AbstractExpr {
    private originalTypeID?: number;
    private originalObject: AliasTypeOriginalModel;
    private readonly transferWithTypeOf: boolean = false;
    private realGenericTypeIDs?: number[];

    constructor(originalObject: AliasTypeOriginalModel, transferWithTypeOf?: boolean) {
        super();
        this.originalObject = originalObject;
        if (transferWithTypeOf !== undefined) {
            this.transferWithTypeOf = transferWithTypeOf;
        }
    }

    public getOriginalObject(): AliasTypeOriginalModel {
        return this.originalObject;
    }

    public setOriginalObject(object: AliasTypeOriginalModel): void {
        this.originalObject = object;
    }

    public getTransferWithTypeOf(): boolean {
        return this.transferWithTypeOf;
    }

    public setRealGenericTypes(realGenericTypes: Type[]): void;
    public setRealGenericTypes(realGenericTypeIDs: number[] | undefined): void;
    public setRealGenericTypes(realGenericArgs: Type[] | number[] | undefined): void {
        if (realGenericArgs === undefined) {
            this.realGenericTypeIDs = undefined;
            return;
        }
        this.realGenericTypeIDs =
            typeof realGenericArgs[0] === 'number' ? [...(realGenericArgs as number[])] : (realGenericArgs as Type[]).map(t => internChild(t));
    }

    public getRealGenericTypes(): Type[] | undefined {
        return this.realGenericTypeIDs?.map(id => resolveChild(id));
    }

    public getOriginalType(): Type | undefined {
        return this.originalTypeID !== undefined ? resolveChild(this.originalTypeID) : undefined;
    }

    public getHeldTypeIDs(): number[] | undefined {
        const own: number[] = [];
        if (this.originalTypeID !== undefined) {
            own.push(this.originalTypeID);
        }
        if (this.realGenericTypeIDs !== undefined) {
            own.push(...this.realGenericTypeIDs);
        }
        if (this.originalObject instanceof Type) {
            const id = getExistingID(this.originalObject);
            if (id !== null) {
                own.push(id);
            }
        }
        if (own.length === 0) {
            return undefined;
        }
        return own.flatMap(expandHeldTypeIDs);
    }

    public setOriginalType(type: Type): Type {
        this.originalTypeID = type !== undefined ? internChild(type) : undefined;
        return type;
    }

    public setOriginalTypeID(id: number): void {
        this.originalTypeID = id;
    }

    public getTypeID(): number {
        function getTypeOfImportInfo(importInfo: ImportInfo): number {
            const arkExport = importInfo.getLazyExportInfo()?.getArkExport();
            const importClauseName = importInfo.getImportClauseName();
            let type;
            if (importClauseName.includes('.') && arkExport instanceof ArkClass) {
                type = TypeInference.inferUnclearRefName(importClauseName, arkExport);
            } else if (arkExport) {
                type = TypeInference.parseArkExport2Type(arkExport);
            }
            return type ?? UnknownType.getInstanceID();
        }

        const operator = this.getOriginalObject();
        if (!this.getTransferWithTypeOf()) {
            if (operator instanceof Type) {
                return internChild(TypeInference.replaceTypeWithReal(operator, this.getRealGenericTypes()));
            }
            if (operator instanceof ImportInfo) {
                return getTypeOfImportInfo(operator);
            }
            if (operator instanceof ArkClass) {
                return internChild(
                    TypeInference.replaceTypeWithReal(
                        resolveChild(ClassType.getOrCreate(operator.getSignature(), operator.getGenericsTypeIDs())),
                        this.getRealGenericTypes()
                    )
                );
            }
            return UnknownType.getInstanceID();
        }

        if (operator instanceof ImportInfo) {
            return getTypeOfImportInfo(operator);
        }
        if (operator instanceof Local || operator instanceof ArkField) {
            return operator.getTypeID();
        }
        if (operator instanceof ArkClass) {
            return internChild(
                TypeInference.replaceTypeWithReal(
                    resolveChild(ClassType.getOrCreate(operator.getSignature(), operator.getGenericsTypeIDs())),
                    this.getRealGenericTypes()
                )
            );
        }
        if (operator instanceof ArkMethod) {
            return internChild(
                TypeInference.replaceTypeWithReal(
                    resolveChild(FunctionType.getOrCreate(operator.getSignature(), operator.getGenericTypeIDs())),
                    this.getRealGenericTypes()
                )
            );
        }
        return UnknownType.getInstanceID();
    }

    public getType(): Type {
        return resolveChild(this.getTypeID());
    }

    public inferType(arkMethod: ArkMethod): AbstractExpr {
        return IRInference.inferAliasTypeExpr(this, arkMethod);
    }

    /**
     * Returns all used values which mainly used for def-use chain analysis.
     * @returns Always returns empty array because her is the alias type definition which has no relationship with value flow.
     */
    public getUses(acc: Value[] = []): Value[] {
        if (this.originalObject instanceof Local) {
            acc.push(this.originalObject);
            return acc;
        }
        return acc;
    }

    public toString(): string {
        let typeOf = '';
        if (this.getTransferWithTypeOf()) {
            typeOf = 'typeof ';
        }

        const typeObject = this.getOriginalObject();
        if (typeObject instanceof AliasType && this.getRealGenericTypes()) {
            return `${typeOf}${typeObject.getSignature().toString()}<${this.getRealGenericTypes()!.join(',')}>`;
        }
        if (typeObject instanceof Type) {
            // Prefer the inferred original type when available: unresolved stub types (e.g. builtin Object stubs living in the temp canonicalizer)
            // are replaced by the real signatures during type inference, and the display should reflect that.
            const inferred = this.getOriginalType();
            if (inferred && inferred !== typeObject) {
                return `${typeOf}${inferred.toString()}`;
            }
            return `${typeOf}${typeObject.toString()}`;
        }
        if (typeObject instanceof ImportInfo) {
            let res = `${typeOf}import('${typeObject.getFrom()}')`;
            if (typeObject.getImportClauseName() !== '') {
                res = `${res}.${typeObject.getImportClauseName()}`;
            }
            return res;
        }
        if (typeObject instanceof Local) {
            return `${typeOf}${typeObject.toString()}`;
        }
        if (typeObject instanceof ArkClass || typeObject instanceof ArkMethod) {
            let res = `${typeOf}${typeObject.getSignature().toString()}`;
            if (this.getRealGenericTypes() && typeObject instanceof ArkClass) {
                res += `<${this.getRealGenericTypes()!.join(',')}>`;
            } else if (this.getRealGenericTypes() && typeObject instanceof ArkMethod) {
                const genericTypes = this.getRealGenericTypes()!.join(',');
                res = res.replace('(', `<${genericTypes}>(`).replace(/\([^)]*\)/g, `(${genericTypes})`);
            }
            return res;
        }
        return `${typeOf}${typeObject.getName()}`;
    }

    public static isAliasTypeOriginalModel(object: any): object is AliasTypeOriginalModel {
        return (
            object instanceof Type ||
            object instanceof ImportInfo ||
            object instanceof Local ||
            object instanceof ArkClass ||
            object instanceof ArkMethod ||
            object instanceof ArkField
        );
    }
}
