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
import fs from 'fs';
import path, { normalize } from 'path';
import { IRInference as CoreIRInference, FieldSigResolution } from '../../../core/common/IRInference';
import { SignatureCanonicalizerRegistry } from '../../../core/common/SignatureCanonicalizerRegistry';

import { getCxxImplementationFileExtensions } from '../utils/cppUtils';
import { ArkMethod } from '../../../core/model/ArkMethod';
import {
    AliasType,
    AnnotationNamespaceType,
    AnyType,
    ArrayType,
    ClassType,
    FunctionType,
    GenericType,
    LexicalEnvType,
    NullType,
    Type,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    internChild,
    resolveChild,
} from '../../../core/base/Type';
import { Local } from '../../../core/base/Local';
import { TypeInference } from './TypeInference';
import { AbstractExpr, AbstractInvokeExpr, AliasTypeExpr, ArkInstanceInvokeExpr, ArkPtrInvokeExpr, ArkStaticInvokeExpr } from '../../../core/base/Expr';
import Logger, { LOG_MODULE_TYPE } from '../../../utils/logger';
import { Scene } from '../../../Scene';
import { ArkClass } from '../../../core/model/ArkClass';
import { findArkExport, ModelUtils } from '../../../core/common/ModelUtils';
import { ArkField, FieldCategory } from '../../../core/model/ArkField';
import { CALL_BACK } from '../../../core/common/EtsConst';
import {
    AliasClassSignature,
    ClassSignature,
    EMPTY_METHOD_PARAMETERS,
    FileSignature,
    MethodSignature,
    MethodSubSignature,
    NamespaceSignature,
    internAliasMethodSignature,
} from '../../../core/model/ArkSignature';
import { CONSTRUCTOR_NAME, FUNCTION, IMPORT, SUPER_NAME, THIS_NAME } from '../../../core/common/TSConst';
import { Builtin } from '../../../core/common/Builtin';
import { ArkBody } from '../../../core/model/ArkBody';
import { ArkAssignStmt, ArkInvokeStmt } from '../../../core/base/Stmt';
import { AbstractFieldRef, AbstractRef, ArkArrayRef, ArkInstanceFieldRef, ArkParameterRef, ArkStaticFieldRef } from '../../../core/base/Ref';
import { Value } from '../../../core/base/Value';
import { Constant } from '../../../core/base/Constant';
import {
    ANONYMOUS_CLASS_PREFIX,
    CALL_SIGNATURE_NAME,
    DEFAULT_ARK_CLASS_NAME,
    LEXICAL_ENV_NAME_PREFIX,
    NAME_DELIMITER,
    NAME_PREFIX,
    UNKNOWN_CLASS_NAME,
    UNKNOWN_FILE_NAME,
    INSTANCE_INIT_METHOD_NAME,
    STATIC_INIT_METHOD_NAME,
} from '../../../core/common/Const';
import { ValueUtil } from '../../../core/common/ValueUtil';
import { ArkFile } from '../../../core/model/ArkFile';
import { AbstractTypeExpr, KeyofTypeExpr, TypeQueryExpr } from '../../../core/base/TypeExpr';
import { ArkBaseModel } from '../../../core/model/ArkBaseModel';
import { getFileAbsPath } from '../../../utils/FileUtils';
import { ImportInfo } from '../../../core/model/ArkImport';
import { PointerType, ReferenceType } from '../base/Type';
import { SdkUtils } from '../../../core/common/SdkUtils';
import { ArkNamespace } from '../../../core/model/ArkNamespace';
import { ArkExport } from '../../../core/model/ArkExport';
import { CxxModelUtils } from './ModelUtils';
import { BuiltinCxx } from './Builtin';
import { TypeUtils } from '../../../utils/TypeUtils';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'IRInference');

/** 类型树中是否含泛型形参（模块级谓词，避免 getRealTypes 每轮创建闭包）。 */
const isGenericType = (t: Type): boolean => t instanceof GenericType;

export class IRInference {
    private static inferExportInfos(file: ArkFile): void {
        file.getExportInfos().forEach(exportInfo => {
            if (exportInfo.getArkExport() === undefined) {
                let arkExport = findArkExport(exportInfo);
                exportInfo.setArkExport(arkExport);
                if (arkExport) {
                    exportInfo.setExportClauseType(arkExport.getExportType());
                }
            }
        });
        file.getNamespaces().forEach(namespace => {
            namespace.getExportInfos().forEach(exportInfo => {
                if (exportInfo.getArkExport() === undefined) {
                    let arkExport = findArkExport(exportInfo);
                    exportInfo.setArkExport(arkExport);
                    arkExport !== null ? exportInfo.setExportClauseType(arkExport.getExportType()) : true;
                }
            });
        });
    }

    private static inferImportInfos(file: ArkFile): void {
        file.getImportInfos().forEach(importInfo => {
            importInfo.getLazyExportInfo();
        });
    }

    public static inferFile(file: ArkFile): void {
        this.inferImportInfos(file);
        ModelUtils.getAllClassesInFile(file).forEach(arkClass => {
            const evolvedGenericTypes = TypeInference.inferGenericType(arkClass.getGenericsTypes(), arkClass);
            if (evolvedGenericTypes) {
                arkClass.setGenericsTypes(evolvedGenericTypes);
            }
            arkClass.getAllHeritageClasses();
            arkClass.getFields().forEach(arkField => TypeInference.inferTypeInArkField(arkField));
            const methods = arkClass.getMethods().sort((a, b) => {
                const name = a.getName().split(NAME_DELIMITER).reverse().join();
                const anotherName = b.getName().split(NAME_DELIMITER).reverse().join();
                if (name.startsWith(anotherName)) {
                    return 1;
                } else if (anotherName.startsWith(name)) {
                    return -1;
                }
                return 0;
            });
            methods.forEach(arkMethod => TypeInference.inferTypeInMethod(arkMethod));
        });
        this.inferExportInfos(file);
    }

    public static inferStaticInvokeExpr(expr: ArkStaticInvokeExpr, arkMethod: ArkMethod): AbstractInvokeExpr {
        // Builtin stubs carry FileSignature.DEFAULT (FileSigID 0), so the ID > 0 check lets
        // real files through to inference (the old reference comparison against the core
        // ES2015 virtual signature was always true for CXX/std signatures — dead condition, now removed).
        // Pure field read: FileSigID 0 = DEFAULT (internDefaults 固化), > 0 = real file.
        const fileSigID = expr.getMethodSignature().getDeclaringClassSignature().getDeclaringFileSigID();
        if (fileSigID > 0) {
            return expr;
        }
        const arkClass = arkMethod.getDeclaringArkClass();
        const methodName = expr.getMethodSignature().getMethodSubSignature().getMethodName();
        expr.getArgs().forEach(arg => TypeInference.inferValueType(arg, arkMethod));
        if (methodName === IMPORT) {
            const arg = expr.getArg(0);
            let type;
            if (arg instanceof Constant) {
                type = TypeInference.inferDynamicImportType(arg.getValue(), arkClass);
            }
            if (type) {
                expr.getMethodSignature().getMethodSubSignature().setReturnType(type);
            }
            return expr;
        } else if (methodName === SUPER_NAME) {
            const superClass = arkClass.getSuperClass();
            if (superClass !== null) {
                const newMethodSignature = new MethodSignature(superClass.getClassSigID(), expr.getMethodSignature().getMethodSubSignature());
                expr.setMethodSignature(newMethodSignature);
            }
            return expr;
        }
        const className = expr.getMethodSignature().getDeclaringClassSignature().getClassName();
        if (className && className !== UNKNOWN_CLASS_NAME) {
            const baseType = TypeInference.inferBaseType(className, arkClass);
            if (baseType) {
                let result = this.inferInvokeExpr(expr, baseType, methodName, arkClass.getDeclaringArkFile().getScene());
                if (result) {
                    this.inferArgs(result, arkMethod);
                    return result;
                }
            }
            return expr;
        }
        return this.inferStaticInvokeExprByMethodName(methodName, arkMethod, expr);
    }

    public static inferStaticInvokeExprByMethodName(methodName: string, arkMethod: ArkMethod, expr: AbstractInvokeExpr): AbstractInvokeExpr {
        const arkClass = arkMethod.getDeclaringArkClass();
        const arkExport =
            CxxModelUtils.getStaticMethodWithName(methodName, arkClass) ??
            arkMethod.getFunctionLocal(methodName) ??
            ModelUtils.findDeclaredLocal(new Local(methodName), arkMethod) ??
            CxxModelUtils.getArkExportInImportInfoWithName(methodName, arkClass.getDeclaringArkFile(), arkClass) ??
            SdkUtils.getSdkGlobal(methodName);
        let { mtd: method, sig: signature } = this.processArkExportForMethodAndSignature(arkExport, arkClass);
        if (method) {
            signature = method.matchMethodSignature(expr.getArgs());
            // Handle Standard Operator Overloading
            if (
                [BuiltinCxx.OPERATOR_ISTREAM, BuiltinCxx.OPERATOR_OSTREAM].includes(methodName) &&
                !CxxModelUtils.isIOStreamObjectMatched(
                    signature.getMethodSubSignature().getParameters(),
                    expr.getArgs(),
                    method.getDeclaringArkFile().getScene()
                )
            ) {
                signature = undefined;
            }
            if (signature) {
                TypeInference.inferSignatureReturnType(signature, method);
            }
        }
        if (signature) {
            if (arkExport instanceof Local) {
                expr = new ArkPtrInvokeExpr(signature, arkExport, expr.getArgs(), expr.getRealGenericTypes());
            } else {
                expr.setMethodSignature(signature);
            }
            this.inferArgs(expr, arkMethod);
        }
        return expr;
    }

    private static processArkExportForMethodAndSignature(
        arkExport: ArkExport | null,
        arkClass: ArkClass
    ): { mtd: ArkMethod | undefined | null; sig: MethodSignature | undefined } {
        let method: ArkMethod | undefined | null;
        let signature: MethodSignature | undefined;
        if (arkExport instanceof ArkMethod) {
            method = arkExport;
        } else if (arkExport instanceof ArkClass) {
            method = arkExport.getMethodWithName(CONSTRUCTOR_NAME);
        } else if (arkExport instanceof Local) {
            const type = TypeInference.replaceAliasType(arkExport.getType());
            if (type instanceof ClassType) {
                const cls = arkClass.getDeclaringArkFile().getScene().getClass(type.getClassSignature());
                method = cls?.getMethodWithName(CONSTRUCTOR_NAME) ?? cls?.getMethodWithName(CALL_SIGNATURE_NAME);
            } else if (type instanceof FunctionType) {
                signature = type.getMethodSignature();
            } else if (type instanceof PointerType && type.getBaseType() instanceof FunctionType) {
                // The type of a function pointer in CXX is 'PointerType(FunctionType, 1)'
                signature = (type.getBaseType() as FunctionType).getMethodSignature();
            }
        } else if (arkExport instanceof AliasType && arkExport.getOriginalType() instanceof FunctionType) {
            signature = (arkExport.getOriginalType() as FunctionType).getMethodSignature();
        }
        return { mtd: method, sig: signature };
    }

    public static inferInstanceInvokeExpr(expr: ArkInstanceInvokeExpr, arkMethod: ArkMethod): AbstractInvokeExpr {
        const arkClass = arkMethod.getDeclaringArkClass();
        const evolvedRealTypes = TypeInference.inferRealGenericTypes(expr.getRealGenericTypes(), arkClass);
        if (evolvedRealTypes !== undefined) {
            expr.setRealGenericTypes(evolvedRealTypes);
        }
        this.inferBase(expr, arkMethod);

        const baseType: Type = TypeInference.replaceAliasType(expr.getBase().getType());
        let methodName = expr.getMethodSignature().getMethodSubSignature().getMethodName();
        if (
            methodName === CONSTRUCTOR_NAME &&
            expr.getMethodSignature().getDeclaringClassSignature().getDeclaringFileSignature().getFileName() !== UNKNOWN_FILE_NAME
        ) {
            return expr;
        }
        if (methodName.startsWith(NAME_PREFIX)) {
            const declaringStmt = arkMethod.getBody()?.getLocals().get(methodName)?.getDeclaringStmt();
            if (declaringStmt instanceof ArkAssignStmt && declaringStmt.getRightOp() instanceof ArkInstanceFieldRef) {
                const rightOp = declaringStmt.getRightOp() as ArkInstanceFieldRef;
                methodName = rightOp.getBase().getName() + '.' + rightOp.getFieldName();
            }
        }
        const scene = arkClass.getDeclaringArkFile().getScene();
        if (methodName === 'forEach' && baseType instanceof ArrayType) {
            this.processForEach(expr.getArg(0), baseType, scene);
            return expr;
        }
        expr.getArgs().forEach(arg => TypeInference.inferValueType(arg, arkMethod));
        let result = this.inferInvokeExpr(expr, baseType, methodName, scene) ?? this.processExtendFunc(expr, arkMethod, methodName);
        if (result) {
            this.inferArgs(result, arkMethod);
            return result;
        }
        logger.warn('invoke ArkInstanceInvokeExpr MethodSignature type fail: ', expr.toString());
        return expr;
    }

    /**
     * process arkUI function with Annotation @Extend @Styles @AnimatableExtend
     * @param expr
     * @param arkMethod
     * @param methodName
     */
    private static processExtendFunc(expr: AbstractInvokeExpr, arkMethod: ArkMethod, methodName: string): AbstractInvokeExpr | null {
        const type = TypeInference.inferBaseType(methodName, arkMethod.getDeclaringArkClass());
        if (type instanceof FunctionType) {
            const methodSignature = type.getMethodSignature();
            // because of last stmt is ArkReturnVoidStmt, the ArkInvokeStmt at -2 before ArkReturnVoidStmt.
            const stmts = arkMethod.getDeclaringArkFile().getScene().getMethod(methodSignature)?.getCfg()?.getStmts();
            if (stmts) {
                const endStmt = stmts[stmts.length - 2];
                if (endStmt instanceof ArkInvokeStmt) {
                    methodSignature.getMethodSubSignature().setReturnType(endStmt.getInvokeExpr().getType());
                }
            }
            expr.setMethodSignature(methodSignature);
            return expr;
        }
        return null;
    }

    public static inferFieldRef(ref: ArkInstanceFieldRef, arkMethod: ArkMethod): AbstractRef {
        this.inferBase(ref, arkMethod);
        const baseType: Type = TypeInference.replaceAliasType(ref.getBase().getType());
        if (baseType instanceof ArrayType && ref.getFieldName() !== 'length') {
            // 本 ref 即将被 ArkArrayRef 替换。temp 行钉活（产物无字段归宿可记）。
            SignatureCanonicalizerRegistry.getInstance().pinFieldSig(ref.getTempSigID());
            return new ArkArrayRef(ref.getBase(), ValueUtil.createConst(ref.getFieldName()));
        }

        // 判别联合消费——终态执行统一走 core 的 applyFieldResolution（formal：graduate/static 转换；params：static probe 转换/就地演进）。
        const resolution = this.generateNewFieldSignature(ref, arkMethod.getDeclaringArkClass(), baseType);
        return CoreIRInference.applyFieldResolution(ref, resolution);
    }

    private static inferBase(instance: ArkInstanceFieldRef | ArkInstanceInvokeExpr, arkMethod: ArkMethod): void {
        const base = instance.getBase();
        if (base.getName() === THIS_NAME) {
            const name =
                instance instanceof ArkInstanceFieldRef ? instance.getFieldName() : instance.getMethodSignature().getMethodSubSignature().getMethodName();
            if (name.includes('.')) {
                return;
            }
            const declaringArkClass = arkMethod.getDeclaringArkClass();
            if (declaringArkClass.isAnonymousClass()) {
                let newBase = this.inferThisLocal(arkMethod);
                if (newBase) {
                    instance.setBase(newBase);
                }
            } else if (base.getType() instanceof UnknownType) {
                base.setTypeID(ClassType.getOrCreate(declaringArkClass.getSignature(), declaringArkClass.getRealTypeIDs()));
            }
        } else {
            this.inferLocal(instance.getBase(), arkMethod);
        }
    }

    public static inferThisLocal(arkMethod: ArkMethod): Local | null {
        const arkClass = arkMethod.getDeclaringArkClass();
        if (!arkClass.isAnonymousClass()) {
            return null;
        }

        const value = arkMethod.getBody()?.getUsedGlobals()?.get(THIS_NAME);
        if (value instanceof Local) {
            return value;
        } else {
            const thisType = TypeInference.inferBaseType(arkClass.getSignature().getDeclaringClassName(), arkClass);
            if (thisType instanceof ClassType) {
                const newBase = new Local(THIS_NAME, thisType);
                let usedGlobals = arkMethod.getBody()?.getUsedGlobals();
                if (!usedGlobals) {
                    usedGlobals = new Map();
                    arkMethod.getBody()?.setUsedGlobals(usedGlobals);
                }
                usedGlobals.set(THIS_NAME, newBase);
                return newBase;
            }
        }
        return null;
    }

    public static inferArgs(expr: AbstractInvokeExpr, arkMethod: ArkMethod): void {
        const scene = arkMethod.getDeclaringArkFile().getScene();
        const parameters = expr.getMethodSignature().getMethodSubSignature().getParameters();
        let realTypes: Type[] = [];
        const len = expr.getArgs().length;
        for (let index = 0; index < len; index++) {
            const arg = expr.getArg(index);
            if (index >= parameters.length) {
                break;
            }
            const argType = arg.getType();
            const paramType = parameters[index].getType();
            this.inferArg(expr, argType, paramType, scene, realTypes);
        }
        if (realTypes.length > 0 && !expr.getRealGenericTypes()) {
            expr.setRealGenericTypes(realTypes);
        }
    }

    private static inferArg(expr: AbstractInvokeExpr, argType: Type, paramType: Type, scene: Scene, realTypes: Type[]): void {
        if (paramType instanceof UnionType) {
            paramType.getTypes().forEach(t => this.inferArg(expr, argType, t, scene, realTypes));
        } else if (paramType instanceof AliasType) {
            this.inferArg(expr, argType, paramType.getOriginalType(), scene, realTypes);
        } else if (paramType instanceof ArrayType && argType instanceof ArrayType) {
            this.inferArg(expr, argType.getBaseType(), paramType.getBaseType(), scene, realTypes);
        } else if (expr instanceof ArkInstanceInvokeExpr && expr.getBase().getType() instanceof ArrayType) {
            if (paramType instanceof ArrayType && paramType.getBaseType() instanceof GenericType) {
                this.inferArg(expr, argType, (expr.getBase().getType() as ArrayType).getBaseType(), scene, realTypes);
            }
        }

        if (paramType instanceof ClassType && scene.getProjectSdkMap().has(paramType.getClassSignature().getDeclaringFileSignature().getProjectName())) {
            this.inferArgTypeWithSdk(paramType, scene, argType);
        } else if (paramType instanceof GenericType || paramType instanceof AnyType) {
            realTypes.push(argType);
        } else if (paramType instanceof FunctionType && argType instanceof FunctionType) {
            const returnType = paramType.getMethodSignature().getReturnType();
            if (paramType.getMethodSignature().getParamLength() > 0 && returnType instanceof GenericType) {
                const paramMethod = scene.getMethod(expr.getMethodSignature());
                const argMethod = scene.getMethod(argType.getMethodSignature());
                if (argMethod && paramMethod?.getGenericTypes()?.find(t => t === returnType)) {
                    TypeInference.inferTypeInMethod(argMethod);
                }
            }
            const realTypes = expr.getRealGenericTypes();
            TypeInference.inferFunctionType(argType, paramType.getMethodSignature().getMethodSubSignature(), realTypes);
        }
    }

    public static inferRightWithSdkType(leftType: Type, rightType: Type, ackClass: ArkClass): void {
        if (leftType instanceof AliasType) {
            this.inferRightWithSdkType(TypeInference.replaceAliasType(leftType), rightType, ackClass);
        } else if (leftType instanceof UnionType) {
            leftType.getTypes().forEach(t => this.inferRightWithSdkType(t, rightType, ackClass));
        } else if (leftType instanceof ClassType) {
            IRInference.inferArgTypeWithSdk(leftType, ackClass.getDeclaringArkFile().getScene(), rightType);
        } else if (rightType instanceof ArrayType && leftType instanceof ArrayType) {
            const baseType = TypeInference.replaceAliasType(leftType.getBaseType());
            if (baseType instanceof ClassType) {
                IRInference.inferArgTypeWithSdk(baseType, ackClass.getDeclaringArkFile().getScene(), rightType.getBaseType());
            }
        }
    }

    public static inferArgTypeWithSdk(sdkType: ClassType, scene: Scene, argType: Type): void {
        const sdkProjectName = sdkType.getClassSignature().getDeclaringFileSignature().getProjectName();
        const className = sdkType.getClassSignature().getClassName();

        // When leftOp is local with Function annotation, the rightOp is a lambda function, which should be inferred as method later.
        if (!scene.getProjectSdkMap().has(sdkProjectName) || (sdkProjectName === SdkUtils.BUILT_IN_NAME && className === 'Function')) {
            return;
        }
        if (argType instanceof UnionType) {
            argType.getTypes().forEach(t => this.inferArgTypeWithSdk(sdkType, scene, t));
        } else if (argType instanceof ClassType && argType.getClassSignature().getClassName().startsWith(ANONYMOUS_CLASS_PREFIX)) {
            this.inferAnonymousClass(scene.getClass(argType.getClassSignature()), sdkType.getClassSignature());
        } else if (argType instanceof FunctionType) {
            const param = scene.getClass(sdkType.getClassSignature())?.getMethodWithName(CALL_SIGNATURE_NAME)?.getSignature().getMethodSubSignature();
            const realTypes = sdkType.getRealGenericTypes();
            TypeInference.inferFunctionType(argType, param, realTypes);
        }
    }

    private static inferInvokeExpr(expr: AbstractInvokeExpr, baseType: Type, methodName: string, scene: Scene): AbstractInvokeExpr | null {
        let typeWithoutPtrOrRef = baseType;
        // If it is a Cxx pointer or reference type, it is necessary to obtain its baseType and determine whether type inference is required.
        if (baseType instanceof PointerType || baseType instanceof ReferenceType) {
            typeWithoutPtrOrRef = baseType.getBaseType();
        }
        if (typeWithoutPtrOrRef instanceof AliasType) {
            return this.inferInvokeExpr(expr, typeWithoutPtrOrRef.getOriginalType(), methodName, scene);
        } else if (typeWithoutPtrOrRef instanceof UnionType) {
            for (let type of typeWithoutPtrOrRef.flatType()) {
                if (type instanceof UndefinedType || type instanceof NullType) {
                    continue;
                }
                let result = this.inferInvokeExpr(expr, type, methodName, scene);
                if (result) {
                    return result;
                }
            }
        }
        if (typeWithoutPtrOrRef instanceof ClassType) {
            return this.inferInvokeExprWithDeclaredClass(expr, typeWithoutPtrOrRef, methodName, scene);
        } else if (typeWithoutPtrOrRef instanceof AnnotationNamespaceType) {
            const namespace = scene.getNamespace(typeWithoutPtrOrRef.getNamespaceSignature());
            if (namespace) {
                const foundMethod = CxxModelUtils.findPropertyInNamespace(methodName, namespace);
                if (foundMethod instanceof ArkMethod) {
                    let signature = foundMethod.matchMethodSignature(expr.getArgs());
                    TypeInference.inferSignatureReturnType(signature, foundMethod);
                    expr.setMethodSignature(signature);
                    return expr instanceof ArkInstanceInvokeExpr ? new ArkStaticInvokeExpr(signature, expr.getArgs(), expr.getRealGenericTypes()) : expr;
                }
            }
        } else if (typeWithoutPtrOrRef instanceof FunctionType) {
            return IRInference.inferInvokeExprWithFunction(methodName, expr, typeWithoutPtrOrRef, scene);
        } else if (typeWithoutPtrOrRef instanceof ArrayType) {
            return IRInference.inferInvokeExprWithArray(methodName, expr, typeWithoutPtrOrRef, scene);
        }
        return null;
    }

    private static inferInvokeExprWithArray(methodName: string, expr: AbstractInvokeExpr, baseType: ArrayType, scene: Scene): AbstractInvokeExpr | null {
        const arrayInterface = SdkUtils.getSdkGlobal(Builtin.ARRAY);
        if (arrayInterface instanceof ArkClass) {
            return this.inferInvokeExpr(
                expr,
                resolveChild(ClassType.getOrCreate(arrayInterface.getSignature(), [internChild(baseType.getBaseType())])),
                methodName,
                scene
            );
        } else if (methodName === Builtin.ITERATOR_FUNCTION) {
            expr.getMethodSignature().getMethodSubSignature().setReturnTypeID(Builtin.ITERATOR_CLASS_TYPE_ID);
            expr.setRealGenericTypes([baseType.getBaseType()]);
            return expr;
        }
        return null;
    }

    private static inferInvokeExprWithFunction(methodName: string, expr: AbstractInvokeExpr, baseType: FunctionType, scene: Scene): AbstractInvokeExpr | null {
        if (methodName === CALL_SIGNATURE_NAME) {
            expr.setMethodSignature(baseType.getMethodSignature());
            return expr;
        }
        const funcInterface = SdkUtils.getSdkGlobal(FUNCTION);
        if (funcInterface instanceof ArkClass) {
            const method = ModelUtils.findPropertyInClass(methodName, funcInterface);
            if (method instanceof ArkMethod) {
                expr.setRealGenericTypes([baseType]);
                expr.setMethodSignature(method.getSignature());
                return expr;
            }
        }
        return null;
    }

    private static inferInvokeExprWithDeclaredClass(
        expr: AbstractInvokeExpr,
        baseType: ClassType,
        methodName: string,
        scene: Scene
    ): AbstractInvokeExpr | null {
        let declaredClass = scene.getClass(baseType.getClassSignature());
        if (!declaredClass) {
            const globalClass = SdkUtils.getSdkGlobal(baseType.getClassSignature().getClassName());
            if (globalClass instanceof ArkClass) {
                declaredClass = globalClass;
            }
        }
        const method = declaredClass ? ModelUtils.findPropertyInClass(methodName, declaredClass) : null;
        if (method instanceof ArkMethod) {
            const methodSignature = method.matchMethodSignature(expr.getArgs());
            TypeInference.inferSignatureReturnType(methodSignature, method);
            expr.setMethodSignature(this.replaceMethodSignature(expr.getMethodSignature(), methodSignature));
            expr.setRealGenericTypes(IRInference.getRealTypes(expr, declaredClass, baseType, method));
            if (method.isStatic() && expr instanceof ArkInstanceInvokeExpr) {
                return new ArkStaticInvokeExpr(methodSignature, expr.getArgs(), expr.getRealGenericTypes());
            }
            return expr;
        } else if (method instanceof ArkField) {
            return this.changePtrInvokeExpr(method, scene, expr) ?? expr;
        } else if (methodName === CONSTRUCTOR_NAME) {
            const constructor = declaredClass?.getMethodWithName('construct-signature') ?? declaredClass?.getMethodWithName(CALL_SIGNATURE_NAME);
            if (constructor) {
                const methodSignature = constructor.matchMethodSignature(expr.getArgs());
                TypeInference.inferSignatureReturnType(methodSignature, constructor);
                expr.setMethodSignature(this.replaceMethodSignature(expr.getMethodSignature(), methodSignature));
                expr.setRealGenericTypes(IRInference.getRealTypes(expr, declaredClass, baseType, constructor));
            } else {
                const subSignature = new MethodSubSignature(methodName, EMPTY_METHOD_PARAMETERS, baseType.getClassSignature().getClassTypeID());
                // getClassSignature() (not getClassSigID()): the class may still be unclear and live in
                // the temp canonicalizer; the object overload interns it properly.
                expr.setMethodSignature(new MethodSignature(baseType.getClassSignature(), subSignature));
            }
            return expr;
        } else if (
            methodName === Builtin.ITERATOR_NEXT &&
            baseType.getClassSigID() === -1 &&
            baseType.getClassSignature().getClassName() === Builtin.ITERATOR
        ) {
            // Fires only on the UNRESOLVED iterator stub (old: virtual 'CXX/std' project check).
            expr.getMethodSignature().getMethodSubSignature().setReturnTypeID(Builtin.ITERATOR_RESULT_CLASS_TYPE_ID);
            expr.setRealGenericTypes(baseType.getRealGenericTypes());
            return expr;
        }
        return null;
    }

    private static changePtrInvokeExpr(method: ArkField, scene: Scene, expr: AbstractInvokeExpr | ArkInstanceInvokeExpr): ArkPtrInvokeExpr | null {
        const type = method.getType();
        let methodSignature;
        if (type instanceof FunctionType) {
            methodSignature = type.getMethodSignature();
        } else if (type instanceof ClassType && type.getClassSignature().getClassName().endsWith(CALL_BACK)) {
            const callback = scene.getClass(type.getClassSignature())?.getMethodWithName(CALL_SIGNATURE_NAME);
            if (callback) {
                methodSignature = callback.getSignature();
            }
        }
        if (methodSignature) {
            const ptr =
                expr instanceof ArkInstanceInvokeExpr
                    ? new ArkInstanceFieldRef(expr.getBase(), method.getSignature())
                    : new ArkStaticFieldRef(method.getSignature());
            return new ArkPtrInvokeExpr(methodSignature, ptr, expr.getArgs(), expr.getRealGenericTypes());
        }
        return null;
    }

    private static getRealTypes(expr: AbstractInvokeExpr, declaredClass: ArkClass | null, baseType: ClassType, method: ArkMethod): Type[] | undefined {
        const genericTypeIDs = method.getGenericTypeIDs();
        if (genericTypeIDs !== undefined && genericTypeIDs.length > 0) {
            const parameters = expr.getMethodSignature().getMethodSubSignature().getParameters();
            const args = expr.getArgs();
            const genericArgTypes: Type[] = [];
            // lexical-env 形参不在调用实参里：形参与实参各自推进，跳过 lexical-env 时不消耗 argIndex。
            let argIndex = 0;
            for (const parameter of parameters) {
                if (parameter.getName().startsWith(LEXICAL_ENV_NAME_PREFIX)) {
                    continue;
                }
                const arg = args[argIndex];
                argIndex++;
                if (arg !== undefined && TypeInference.checkType(parameter.getType(), isGenericType)) {
                    genericArgTypes.push(arg.getType());
                }
            }
            if (genericArgTypes.length > 0) {
                return genericArgTypes;
            }
        }
        if (declaredClass?.hasComponentDecorator()) {
            return [resolveChild(declaredClass.getSignature().getClassTypeID())];
        }
        return baseType.getRealGenericTypes() ?? declaredClass?.getRealTypes();
    }

    public static replaceMethodSignature(init: MethodSignature, declared: MethodSignature): MethodSignature {
        const className = init.getDeclaringClassSignature().getClassName();
        let classSignature;
        // display 归一化：仅当 init 类名有信息量（非 %unk——组件 create/pop 的 init 由组件名直构）时包 alias。普通 interface 解析（init 为 %unk stub，
        // 如 TestInterface.callf）直接用 declared——alias 会把显示退化为 %unk。
        if (className !== UNKNOWN_CLASS_NAME && declared.getDeclaringClassSignature().getClassName().endsWith('Interface')) {
            classSignature = new AliasClassSignature(className, declared.getDeclaringClassSignature());
        }
        let newSubSignature;
        if (classSignature || newSubSignature) {
            const result = new MethodSignature(classSignature ?? declared.getDeclaringClassSignature(), newSubSignature ?? declared.getMethodSubSignature());
            // display 归一化：alias 产物 intern formal + 双注册 declared 的 ArkMethod model——expr 的 route() formal 命中持 SigID（display 由 formal
            // canonical 自持，不再依赖 expr 锚定传入实例）。
            if (classSignature !== undefined) {
                internAliasMethodSignature(result, declared);
            }
            return result;
        }
        return declared;
    }

    private static processForEach(arg: Value, baseType: ArrayType, scene: Scene): void {
        const argType = arg.getType();
        if (argType instanceof FunctionType) {
            const argMethodSignature = argType.getMethodSignature();
            const argMethod = scene.getMethod(argMethodSignature);
            if (argMethod !== null && argMethod.getBody()) {
                const body = argMethod.getBody() as ArkBody;
                const firstStmt = body.getCfg().getStartingStmt();
                if (firstStmt instanceof ArkAssignStmt && firstStmt.getRightOp() instanceof ArkParameterRef) {
                    const parameterRef = firstStmt.getRightOp() as ArkParameterRef;
                    parameterRef.setTypeID(baseType.getBaseTypeID());
                    const argMethodParams = argMethod.getSignature().getMethodSubSignature().getParameters();
                    const actualParam = argMethodParams[argMethodParams.length - 1];
                    actualParam.setTypeID(baseType.getBaseTypeID());
                }
                TypeInference.inferTypeInMethod(argMethod);
            }
        } else {
            logger.warn(`arg of forEach must be callable`);
        }
    }

    public static inferLocal(base: Local, arkMethod: ArkMethod): void {
        const arkClass = arkMethod.getDeclaringArkClass();
        let baseType: Type | null | undefined = base.getType();
        if (baseType instanceof UnclearReferenceType) {
            baseType = TypeInference.inferUnclearRefName(baseType.getName(), arkClass);
        }
        if (TypeInference.isUnclearType(baseType)) {
            const declaringStmt = base.getDeclaringStmt();
            if (!declaringStmt) {
                baseType = ModelUtils.findDeclaredLocal(base, arkMethod)?.getType() ?? TypeInference.inferBaseType(base.getName(), arkClass);
            }
        }
        if (baseType && !TypeInference.isUnclearType(baseType)) {
            base.setType(baseType);
        }
        // If the type of value is functionType and the current file is a CXX file,
        // it should be represented as a CXX function pointer type ==> PointerType(FunctionType, 1).
        if (baseType instanceof FunctionType) {
            base.setType(new PointerType(baseType, 1));
        }
    }

    /**
     * 判别联合——定义点 canonical（formal 分支，终点确定）与新构造值（params 分支，终点不确定）分流；null = 未解析。
     * 泛型守卫（泛型字段不走定义点）为 cpp 侧遗留语义，照搬不改。
     */
    public static generateNewFieldSignature(ref: AbstractFieldRef, arkClass: ArkClass, baseType: Type): FieldSigResolution {
        if (baseType instanceof AliasType) {
            return this.generateNewFieldSignature(ref, arkClass, baseType.getOriginalType());
        }
        const fieldName = ref.getFieldName().replace(/[\"|\']/g, '');
        const propertyAndType = TypeInference.inferFieldType(baseType, fieldName, arkClass);
        let propertyType = IRInference.repairType(propertyAndType?.[1], fieldName, arkClass);
        let staticFlag: boolean;
        let signature: ClassSignature | NamespaceSignature;
        let typeWithoutPtrOrRef = baseType;
        // If it is a Cxx pointer or reference type, it is necessary to obtain its baseType and determine whether type inference is required.
        if (baseType instanceof PointerType || baseType instanceof ReferenceType) {
            typeWithoutPtrOrRef = baseType.getBaseType();
        }
        if (typeWithoutPtrOrRef instanceof ClassType) {
            const property = propertyAndType?.[0];
            if (property instanceof ArkField && property.getCategory() !== FieldCategory.ENUM_MEMBER && !(property.getType() instanceof GenericType)) {
                // 定义点 canonical（formalId 直读）。
                return { kind: 'formal', formalId: property.getFieldSigID(), staticFlag: property.isStatic(), type: property.getType() };
            }
            staticFlag =
                typeWithoutPtrOrRef.getClassSignature().getClassName() === DEFAULT_ARK_CLASS_NAME ||
                ((property instanceof ArkField || property instanceof ArkMethod) && property.isStatic());
            // Note: getClassSignature() (not getClassSigID()) — the class may still be unclear
            // and live in the temp canonicalizer; the object overload interns it properly.
            signature = property instanceof ArkMethod ? property.getSignature().getDeclaringClassSignature() : typeWithoutPtrOrRef.getClassSignature();
        } else if (typeWithoutPtrOrRef instanceof ArrayType) {
            const property = propertyAndType?.[0];
            if (property instanceof ArkField) {
                // 定义点 canonical（Array 字段）。
                return { kind: 'formal', formalId: property.getFieldSigID(), staticFlag: property.isStatic(), type: property.getType() };
            }
            return null;
        } else if (typeWithoutPtrOrRef instanceof AnnotationNamespaceType) {
            staticFlag = true;
            signature = typeWithoutPtrOrRef.getNamespaceSignature();
        } else {
            return null;
        }
        // 新构造值（终点不确定）——参数元组。
        return signature instanceof NamespaceSignature
            ? { kind: 'params', fieldName, declaringOrID: signature.getNamespaceSigID(), type: propertyType ?? ref.getType(), staticFlag, namespaceDeclared: true }
            : { kind: 'params', fieldName, declaringOrID: signature, type: propertyType ?? ref.getType(), staticFlag, namespaceDeclared: false };
    }

    private static repairType(propertyType: Type | undefined, fieldName: string, arkClass: ArkClass): Type | undefined {
        if (!propertyType || propertyType instanceof UnknownType) {
            const newType = TypeInference.inferBaseType(fieldName, arkClass);
            if (newType) {
                propertyType = newType;
            }
        } else if (TypeInference.isUnclearType(propertyType)) {
            const newType = TypeInference.inferUnclearedType(propertyType, arkClass);
            if (newType) {
                propertyType = newType;
            }
        }
        return propertyType;
    }

    public static inferAnonymousClass(anon: ArkClass | null, declaredSignature: ClassSignature, set: Set<string> = new Set()): void {
        if (!anon) {
            return;
        }
        const key = anon.getSignature().toString();
        if (set.has(key)) {
            return;
        } else {
            set.add(key);
        }
        const scene = anon.getDeclaringArkFile().getScene();
        const declaredClass = scene.getClass(declaredSignature);
        if (!declaredClass) {
            return;
        }
        for (const anonField of anon.getFields()) {
            const property = ModelUtils.findPropertyInClass(anonField.getName(), declaredClass);
            if (property instanceof ArkField) {
                this.assignAnonField(property, anonField, scene, set);
            } else if (property instanceof ArkMethod) {
                const type = anonField.getType();
                if (type instanceof FunctionType) {
                    this.assignAnonMethod(scene.getMethod(type.getMethodSignature()), property);
                }
                if (type instanceof UnknownType) {
                    // 类型对齐而非签名过户：同 assignAnonField——只补类型，不把匿名字段
                    // intern 到声明类名下（防 model 顶替写穿）。
                    anonField.getSignature().setTypeID(property.getSignature().getFunctionTypeID());
                }
            }
        }
        for (const anonMethod of anon.getMethods()) {
            this.assignAnonMethod(anonMethod, declaredClass.getMethodWithName(anonMethod.getName()));
        }
    }

    private static assignAnonMethod(anonMethod: ArkMethod | null, declaredMethod: ArkMethod | null): void {
        if (declaredMethod && anonMethod) {
            anonMethod.setDeclareSignatures(declaredMethod.matchMethodSignature(anonMethod.getSubSignature().getParameters()));
        }
    }

    private static assignAnonField(property: ArkField, anonField: ArkField, scene: Scene, set: Set<string>): void {
        function deepInfer(anonType: Type, declaredSignature: ClassSignature): void {
            if (anonType instanceof ClassType && anonType.getClassSignature().getClassName().startsWith(ANONYMOUS_CLASS_PREFIX)) {
                IRInference.inferAnonymousClass(scene.getClass(anonType.getClassSignature()), declaredSignature, set);
            }
        }

        const type = property.getSignature().getType();
        const fieldInitializer = anonField.getInitializer();
        const lastStmt = fieldInitializer[fieldInitializer.length - 1];
        if (lastStmt instanceof ArkAssignStmt) {
            const rightType = lastStmt.getRightOp().getType();
            if (type instanceof ClassType) {
                deepInfer(rightType, type.getClassSignature());
            } else if (type instanceof ArrayType && type.getBaseType() instanceof ClassType && rightType instanceof ArrayType) {
                const baseType = rightType.getBaseType();
                const classSignature = (type.getBaseType() as ClassType).getClassSignature();
                if (baseType instanceof UnionType) {
                    baseType.getTypes().forEach(t => deepInfer(t, classSignature));
                } else {
                    deepInfer(rightType.getBaseType(), classSignature);
                }
            } else if (type instanceof FunctionType && rightType instanceof FunctionType) {
                TypeInference.inferFunctionType(rightType, type.getMethodSignature().getMethodSubSignature(), type.getRealGenericTypes());
            }
            const leftOp = lastStmt.getLeftOp();
            if (leftOp instanceof AbstractFieldRef) {
                // A2 快路径：定义点 canonical 回写（property 为 ArkField，ID 直读）。
                leftOp.graduateToFormal(property.getFieldSigID());
            }
        }
        // 类型对齐而非签名过户（同 core 侧 assignAnonField，防 model 顶替写穿）。
        anonField.getSignature().setTypeID(property.getSignature().getTypeID());
    }

    public static inferAliasTypeExpr(expr: AliasTypeExpr, arkMethod: ArkMethod): AbstractExpr {
        const originalObject = expr.getOriginalObject();
        let model;
        if (originalObject instanceof Local) {
            model = ModelUtils.findArkModelByRefName(originalObject.getName(), arkMethod.getDeclaringArkClass());
        } else if (originalObject instanceof AbstractTypeExpr) {
            originalObject.inferType(arkMethod);
            model = originalObject;
        } else if (originalObject instanceof Type) {
            const type = TypeInference.inferUnclearedType(originalObject, arkMethod.getDeclaringArkClass());

            // If original Object is ClassType, AliasType or UnclearReferenceType with real generic types,
            // the type after infer should be revert back to the object itself.
            if (type instanceof ClassType) {
                const scene = arkMethod.getDeclaringArkFile().getScene();
                model = ModelUtils.findArkModelBySignature(type.getClassSignature(), scene);
            } else if (type instanceof AliasType) {
                const scene = arkMethod.getDeclaringArkFile().getScene();
                model = ModelUtils.findArkModelBySignature(type.getSignature(), scene);
            } else if (type) {
                model = type;
            }
            if (expr.getRealGenericTypes() !== undefined && originalObject instanceof UnclearReferenceType) {
                const realTypes = originalObject.getRealGenericTypes();
                if (realTypes !== undefined) {
                    expr.setRealGenericTypes(realTypes);
                }
            }
        }

        if (AliasTypeExpr.isAliasTypeOriginalModel(model)) {
            expr.setOriginalObject(model);
        }
        return expr;
    }

    /**
     * 演进 TypeQueryExpr（泛型实参演进 / opValue 解析替换）。非变异：演进经工厂构造新值返回新实例；
     * 无演进（无实参演进 / opValueType 已 clear 且无替换 / Local 就地推导不换引用）返回原实例。
     * 持有点由调用方接返回值写回（AbstractTypeExpr.inferType 返回链）。
     */
    public static inferTypeQueryExpr(expr: TypeQueryExpr, arkMethod: ArkMethod): Type {
        const declaringKey = expr.getDeclaringKey();
        let opValue: Value | ArkBaseModel = expr.getOpValue();
        let genericTypeIDs = expr.getGenericTypeIDs();
        let evolved = false;

        const gTypes = expr.getGenerateTypes();
        if (gTypes) {
            genericTypeIDs = genericTypeIDs ?? [];
            for (let i = 0; i < gTypes.length; i++) {
                const newType = TypeInference.inferUnclearedType(gTypes[i], arkMethod.getDeclaringArkClass());
                if (newType && newType !== gTypes[i]) {
                    genericTypeIDs[i] = internChild(newType);
                    evolved = true;
                }
            }
        }

        const opValueTypeID: number =
            opValue instanceof ArkBaseModel ? ModelUtils.parseArkBaseModel2TypeID(opValue) ?? UnknownType.getInstanceID() : opValue.getTypeID();

        if (TypeUtils.isUnclear(opValueTypeID)) {
            if (opValue instanceof Local) {
                const newOpValueType = TypeInference.inferBaseType(opValue.getName(), arkMethod.getDeclaringArkClass());
                const scene = arkMethod.getDeclaringArkFile().getScene();
                if (newOpValueType instanceof ClassType || newOpValueType instanceof FunctionType) {
                    const signature = newOpValueType instanceof ClassType ? newOpValueType.getClassSignature() : newOpValueType.getMethodSignature();
                    const resolved = ModelUtils.findArkModelBySignature(signature, scene);
                    const replaced = resolved instanceof ArkBaseModel;
                    opValue = replaced ? resolved : opValue;
                    evolved = evolved || replaced;
                } else {
                    this.inferLocal(opValue, arkMethod);
                }
            } else if (opValue instanceof AbstractRef || opValue instanceof AbstractExpr) {
                const newOpValue = opValue.inferType(arkMethod);
                if (newOpValue !== opValue) {
                    opValue = newOpValue;
                    evolved = true;
                }
            }
        }

        return evolved ? resolveChild(TypeQueryExpr.getOrCreate(opValue, declaringKey, genericTypeIDs)) : expr;
    }

    /**
     * 演进 KeyofTypeExpr 的 opType（unclear → clear）。非变异：演进经工厂构造新值返回新实例；
     * 无演进（opType 已 clear / TypeQuery 嵌套推导 / 推导失败）返回原实例。
     * 持有点由调用方接返回值写回（身份字段不可后置变异）。
     */
    public static inferKeyofTypeExpr(expr: KeyofTypeExpr, arkMethod: ArkMethod): Type {
        const opType = expr.getOpType();
        if (!TypeInference.isUnclearType(opType)) {
            return expr;
        }
        if (opType instanceof TypeQueryExpr) {
            const evolvedQuery = this.inferTypeQueryExpr(opType, arkMethod);
            if (evolvedQuery !== opType) {
                return resolveChild(KeyofTypeExpr.getOrCreate(internChild(evolvedQuery)));
            }
            return expr;
        }
        const type = TypeInference.inferUnclearedType(opType, arkMethod.getDeclaringArkClass());
        if (type) {
            return resolveChild(KeyofTypeExpr.getOrCreate(internChild(type)));
        }
        return expr;
    }

    public static inferParameterRef(ref: ArkParameterRef, arkMethod: ArkMethod): AbstractRef {
        const paramType = ref.getType();
        let baseType: Type | null | undefined;
        // If it is a Cxx pointer or reference type, it is necessary to obtain its baseType and determine whether type inference is required.
        if (paramType instanceof PointerType || paramType instanceof ReferenceType) {
            baseType = paramType.getBaseType();
            if (TypeInference.isUnclearType(baseType)) {
                baseType = TypeInference.inferUnclearedType(baseType, arkMethod.getDeclaringArkClass());
                if (baseType) {
                    paramType.setBaseType(baseType);
                    return ref;
                }
            }
        }
        if (paramType instanceof UnknownType || paramType instanceof UnclearReferenceType) {
            const signature = arkMethod.getDeclareSignatures()?.[0] ?? arkMethod.getSignature();
            const paramTypeID = signature.getMethodSubSignature().getParameters()[ref.getIndex()]?.getTypeID();
            if (paramTypeID !== undefined && !TypeUtils.isUnclear(paramTypeID)) {
                ref.setTypeID(paramTypeID);
                return ref;
            }
        } else if (paramType instanceof LexicalEnvType) {
            paramType
                .getClosures()
                .filter(c => TypeInference.isUnclearType(c.getType()))
                .forEach(e => this.inferLocal(e, arkMethod));
            return ref;
        }
        let type = TypeInference.inferUnclearedType(paramType, arkMethod.getDeclaringArkClass());
        if (type) {
            ref.setType(type);
        }
        return ref;
    }

    /**
     * map c++ function declaration to Implementation.
     *
     *This function traverses all C++header files to find the corresponding implementation file for each class and method,
     *And establish the mapping relationship between methods and implementation files
     */
    public static mapCxxDeclAndImpl(scene: Scene): void {
        const headerFileRefMap = this.getCxxHeaderFileRefMap(scene.getFiles(), scene.getIncludeDirs());
        for (const [headerPath, refFiles] of headerFileRefMap) {
            const headerArkFile = scene.getFile(new FileSignature(scene.getProjectName(), path.relative(scene.getRealProjectDir(), headerPath)));
            if (!headerArkFile) {
                continue;
            }
            const sortedRefFiles = this.sortRefFiles(headerPath, refFiles);
            for (const cls of ModelUtils.getAllClassesInFile(headerArkFile)) {
                const implClasses = this.mapClassDeclAndImpl(sortedRefFiles, cls);
                for (const mtd of cls.getMethods(true)) {
                    this.findMtdImpl(mtd, implClasses);
                }
            }
        }
    }

    private static mapClassDeclAndImpl(cppFiles: ArkFile[], clsInHeader: ArkClass): ArkClass[] {
        const implClasses: ArkClass[] = [];
        const tgtClsName = clsInHeader.getName();
        const tgtNamespaceName = clsInHeader.getDeclaringArkNamespace()?.getName();
        for (const cppFile of cppFiles) {
            const refArkClasses = this.getClassWithNameAndNamespace(tgtClsName, cppFile, tgtNamespaceName);
            if (refArkClasses.length !== 1) {
                continue;
            }
            implClasses.push(refArkClasses[0]);
            if (tgtClsName === DEFAULT_ARK_CLASS_NAME) {
                continue;
            }
            refArkClasses[0].setDeclareSignature(clsInHeader.getSignature());
        }
        return implClasses;
    }

    /**
     *Implementation method of search method
     *@ param mtd - Ark method object
     *@ param headerPath - Header file path
     *@ param sortedRefFiles - sorted reference file array
     */
    private static findMtdImpl(mtd: ArkMethod, implClasses: ArkClass[]): void {
        if (
            mtd.getImplementationSignature() ||
            mtd.isDefaultArkMethod() ||
            mtd.getName() === INSTANCE_INIT_METHOD_NAME ||
            mtd.getName() === STATIC_INIT_METHOD_NAME
        ) {
            return;
        }
        this.mapHeaderToSource(mtd, implClasses);
    }

    /**
     *Get the C++header file reference mapping table
     *
     *This function traverses all files and filters out C++source files (.cpp ,.c,.cxx),
     *Then analyze the import information in these source files, and establish the reference relationship mapping from the header file to the source file.
     *
     *@ returns Map<string, string []>The mapping from the header file path to the source file path array that references the header file
     */
    private static getCxxHeaderFileRefMap(files: ArkFile[], includeDirs: string[]): Map<string, ArkFile[]> {
        const headerFileRefMap = new Map<string, ArkFile[]>();
        const cxxSuffixes = getCxxImplementationFileExtensions();
        files.forEach(file => {
            const filePath = normalize(file.getFilePath());
            const extension = path.extname(filePath).toLowerCase();
            if (!cxxSuffixes.some(suffix => extension === suffix)) {
                return;
            }
            const importInfos = file.getImportInfos();
            importInfos.forEach(im => {
                this.processImportInfo(im, filePath, headerFileRefMap, includeDirs);
            });
        });

        return headerFileRefMap;
    }

    /**
     *Process import information and establish header file reference relationship mapping
     *@ param im Import information object, including imported module information
     *@ param filePath Path of the current file
     *@ param headerFileRefMap header file reference relationship mapping table, used to record which files are referenced by each header file
     */
    private static processImportInfo(im: ImportInfo, filePath: string, headerFileRefMap: Map<string, ArkFile[]>, includeDirs: string[]): void {
        let imFrom = im.getFrom();
        if (!imFrom) {
            return;
        }
        if (!fs.existsSync(imFrom)) {
            // If the path does not exist, try to use includeDirs to find the relative path
            imFrom = getFileAbsPath(includeDirs, imFrom);
            if (!imFrom) {
                return;
            }
        }
        if (!headerFileRefMap.has(imFrom)) {
            headerFileRefMap.set(imFrom, []);
        }
        headerFileRefMap.get(imFrom)!.push(im.getDeclaringArkFile());
    }

    /**
     *Sort the reference file array, and prioritize the reference files with the same name as the target file
     *@ param headerFilePath Destination header file path
     *@ param refFiles Array of reference file paths to be sorted
     *@ returns The array of reference file paths sorted, with files with the same name first and other files second
     */
    private static sortRefFiles(headerFilePath: string, refFiles: ArkFile[]): ArkFile[] {
        const targetFileName = path.parse(headerFilePath).name;
        const prioritized: ArkFile[] = [];
        const others: ArkFile[] = [];
        for (const refFile of refFiles) {
            if (path.parse(refFile.getFilePath()).name === targetFileName) {
                prioritized.push(refFile);
            } else {
                others.push(refFile);
            }
        }
        return [...prioritized, ...others];
    }

    private static mapHeaderToSource(mtdDecl: ArkMethod, implClasses: ArkClass[]): void {
        const tgtMtdSubSig = mtdDecl.getSubSignature();
        const matchKey = tgtMtdSubSig.toString().replace('[static]', '');
        const matchedMtdImpl = this.getMatchedMtdImpl(mtdDecl, implClasses, matchKey);
        if (matchedMtdImpl) {
            this.processMethodDeclAndImpl(mtdDecl, matchedMtdImpl);
            return;
        }
    }

    private static getClassWithNameAndNamespace(clsName: string, file: ArkFile, namespaceName?: string): ArkClass[] {
        let tgtNamespacesInFile: ArkNamespace[] = [];
        if (namespaceName) {
            tgtNamespacesInFile = file.getAllNamespacesUnderThisFile().filter(ns => ns.getName() === namespaceName);
        }
        const searchedClasses: ArkClass[] = [];
        if (tgtNamespacesInFile.length !== 0) {
            for (const ns of tgtNamespacesInFile) {
                const classInNamespaceWithName = ns.getClassWithName(clsName);
                if (classInNamespaceWithName) {
                    searchedClasses.push(classInNamespaceWithName);
                }
            }
        } else {
            const classInFileWithName = file.getClassWithName(clsName);
            if (classInFileWithName) {
                searchedClasses.push(classInFileWithName);
            }
        }
        return searchedClasses;
    }

    private static getMatchedMtdImpl(mtdDecl: ArkMethod, refArkClasses: ArkClass[], matchKey: string): ArkMethod | null {
        for (const refArkClass of refArkClasses) {
            const nameMatchingMtds = refArkClass.getAllMethodsWithName(mtdDecl.getName());
            if (nameMatchingMtds.length === 0) {
                continue;
            }
            if (nameMatchingMtds.length === 1) {
                return nameMatchingMtds[0];
            }
            for (const mtdImpl of nameMatchingMtds) {
                const matchingMtdSubSig = mtdImpl.getSubSignature().toString().replace('[static]', '');
                if (mtdImpl.getBody() && matchingMtdSubSig === matchKey) {
                    return mtdImpl;
                }
            }
        }
        return null;
    }

    private static processMethodDeclAndImpl(mtdDecl: ArkMethod, mtdImpl: ArkMethod): void {
        // 1. Set the signature of the function implementation corresponding to the current function declaration
        const mtdImplSignature = mtdImpl.getImplementationSignature();
        if (mtdImplSignature) {
            mtdDecl.setImplementationSignature(mtdImplSignature);
        }
        // 2. Set the signature of the function Declaration corresponding to the current function Implementation
        const declSignature = mtdDecl.getDeclareSignatures();
        const declSignatureInMtdImpl = mtdImpl.getDeclareSignatures();
        if (declSignature) {
            // getDeclareSignatures() returns a rebuilt copy — write the merged list back explicitly.
            const merged = declSignatureInMtdImpl ? [...declSignatureInMtdImpl, ...declSignature] : [...declSignature];
            mtdImpl.setDeclareSignatures(merged);
        }
        // 3.The function implementation may be missing the existing modifiers (such as static) in the function declaration. Here we add
        mtdImpl.setModifiers(mtdDecl.getModifiers() | mtdImpl.getModifiers());
    }
}
