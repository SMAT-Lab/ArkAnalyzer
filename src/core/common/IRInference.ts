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
import { ArkMethod } from '../model/ArkMethod';
import { ArkSignatureBuilder } from '../model/builder/ArkSignatureBuilder';
import {
    AliasType,
    AnnotationNamespaceType,
    AnyType,
    ArrayType,
    BigIntType,
    ClassType,
    EnumValueType,
    FunctionType,
    GenericType,
    IntersectionType,
    LexicalEnvType,
    LiteralType,
    NullType,
    PrimitiveType,
    TupleType,
    Type,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    internChild,
    resolveChild,
} from '../base/Type';
import { Local } from '../base/Local';
import { TypeInference } from './TypeInference';
import { AbstractExpr, AbstractInvokeExpr, AliasTypeExpr, ArkInstanceInvokeExpr, ArkPtrInvokeExpr, ArkStaticInvokeExpr } from '../base/Expr';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';
import { Scene } from '../../Scene';
import { ArkClass } from '../model/ArkClass';
import { findArkExport, ModelUtils } from './ModelUtils';
import { ArkField, FieldCategory } from '../model/ArkField';
import {
    AliasClassSignature,
    BaseSignature,
    ClassSignature,
    FieldSignature,
    FileSignature,
    MethodSignature,
    MethodSubSignature,
    NamespaceSignature,
    internAliasMethodSignature,
} from '../model/ArkSignature';
import { CALL, CONSTRUCTOR_NAME, FUNCTION, IMPORT, SUPER_NAME, THIS_NAME } from './TSConst';
import { Builtin } from './Builtin';
import { ArkBody } from '../model/ArkBody';
import { ArkAssignStmt } from '../base/Stmt';
import { AbstractFieldRef, AbstractRef, ArkArrayRef, ArkInstanceFieldRef, ArkParameterRef, ArkStaticFieldRef } from '../base/Ref';
import { Value } from '../base/Value';
import { Constant } from '../base/Constant';
import {
    ANONYMOUS_CLASS_PREFIX,
    CALL_SIGNATURE_NAME,
    CONSTRUCT_SIGNATURE_NAME,
    DEFAULT_ARK_CLASS_NAME,
    GETTER_PREFIX,
    INSTANCE_INIT_METHOD_NAME,
    LEXICAL_ENV_NAME_PREFIX,
    NAME_DELIMITER,
    NAME_PREFIX,
    UNKNOWN_CLASS_NAME,
    UNKNOWN_FILE_NAME,
} from './Const';
import { ValueUtil } from './ValueUtil';
import { ArkFile } from '../model/ArkFile';
import { AbstractTypeExpr, KeyofTypeExpr, TypeQueryExpr } from '../base/TypeExpr';
import { ArkBaseModel } from '../model/ArkBaseModel';
import { SdkUtils } from './SdkUtils';
import { SignatureCanonicalizerRegistry } from './SignatureCanonicalizerRegistry';
import { TypeUtils } from "../../utils/TypeUtils";

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'IRInference');

export interface GetterFieldResolution {
    kind: 'getter';
    value: AbstractInvokeExpr;
}

export interface FormalFieldResolution {
    kind: 'formal';
    formalId: number | null;
    staticFlag: boolean;
    type: Type;
}

export interface ParamsFieldResolution {
    kind: 'params';
    fieldName: string;
    declaringOrID: BaseSignature | number;
    type: Type;
    staticFlag: boolean;
    namespaceDeclared: boolean;
}

export type FieldSigResolution = FormalFieldResolution | ParamsFieldResolution | null;

export type FieldPropertyResolution = GetterFieldResolution | FormalFieldResolution | ParamsFieldResolution | null;

const IS_GENERIC_OR_ANY = (t: Type): boolean => t instanceof GenericType || t instanceof AnyType;
const IS_GENERIC = (t: Type): boolean => t instanceof GenericType;

export class IRInference {
    public static inferExportInfos(file: ArkFile): void {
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

    public static inferImportInfos(file: ArkFile): void {
        file.getImportInfos().forEach(importInfo => {
            importInfo.getLazyExportInfo();
        });
    }

    public static inferFile(file: ArkFile): void {
        this.inferImportInfos(file);
        const allClasses = ModelUtils.getAllClassesInFile(file);
        for(const arkClass of allClasses) {
            const genericTypeIDs = arkClass.getGenericsTypeIDs();
            if (genericTypeIDs !== undefined) {
                const evolvedGenericTypeIDs = TypeInference.inferGenericTypes(genericTypeIDs, arkClass);
                arkClass.setGenericsTypeIDs(evolvedGenericTypeIDs);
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
        }
        this.inferExportInfos(file);
    }

    public static needInfer(fileSignature: FileSignature): boolean {
        // Builtin stub signatures carry FileSignature.DEFAULT (fileName '%unk') and are
        // covered by the UNKNOWN_FILE_NAME check below.
        return fileSignature.getFileName() === UNKNOWN_FILE_NAME;
    }

    public static inferStaticInvokeExpr(expr: ArkStaticInvokeExpr, arkMethod: ArkMethod): AbstractInvokeExpr {
        const fileSigID = expr.getMethodSignature().getDeclaringClassSignature().getDeclaringFileSigID();
        if (fileSigID !== 0) {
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
            const baseTypeID = TypeInference.inferBaseType(className, arkClass);
            if (baseTypeID !== null) {
                let result = this.inferInvokeExpr(expr, resolveChild(baseTypeID), methodName, arkClass.getDeclaringArkFile().getScene());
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
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const arkClass = arkMethod.getDeclaringArkClass();
        const arkExport =
            ModelUtils.getStaticMethodWithName(methodName, arkClass) ??
            IRInference.getNestedMethodInScopeChain(methodName, arkMethod) ??
            arkMethod.getFunctionLocal(methodName) ??
            ModelUtils.findDeclaredLocal(new Local(methodName), arkMethod) ??
            ModelUtils.getArkExportInImportInfoWithName(methodName, arkClass.getDeclaringArkFile()) ??
            SdkUtils.getSdkGlobal(methodName);
        let method;
        let signature;
        if (arkExport instanceof ArkMethod) {
            method = arkExport;
        } else if (arkExport instanceof ArkClass) {
            method = arkExport.getMethodWithName(CALL_SIGNATURE_NAME);
        } else {
            const arkExportTypeID = TypeInference.parseArkExport2Type(arkExport);
            if (!arkExportTypeID) {
                return expr;
            }
            const type = TypeInference.replaceAliasType(resolveChild(arkExportTypeID));
            if (type instanceof ClassType) {
                const cls = registry.getClassBySig(type.getClassSignature());
                method = cls?.getMethodWithName(CALL_SIGNATURE_NAME);
            } else if (type instanceof FunctionType) {
                signature = type.getMethodSignature();
            }
        }
        if (method) {
            signature = method.matchMethodSignature(expr.getArgs());
            TypeInference.inferSignatureReturnType(signature, method);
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

    private static getNestedMethodInScopeChain(methodName: string, arkMethod: ArkMethod): ArkMethod | null {
        let scope: ArkMethod | null | undefined = arkMethod;
        while (scope !== undefined && scope !== null) {
            const composedName = NAME_PREFIX + methodName + NAME_DELIMITER + scope.getName();
            const nested = scope.getDeclaringArkClass().getMethodWithName(composedName);
            if (nested !== null) {
                return nested;
            }
            scope = scope.getOuterMethod();
        }
        return null;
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
        let result = this.inferInvokeExpr(expr, baseType, methodName, scene);
        if (result) {
            this.inferArgs(result, arkMethod);
            return result;
        }
        logger.warn('invoke ArkInstanceInvokeExpr MethodSignature type fail: ', expr.toString());
        return expr;
    }

    public static inferFieldRef(ref: ArkInstanceFieldRef, arkMethod: ArkMethod): AbstractRef {
        this.inferBase(ref, arkMethod);
        const baseType: Type = TypeInference.replaceAliasType(ref.getBase().getType());
        if (baseType instanceof ArrayType && ref.getFieldName() !== 'length') {
            // 本 ref 即将被 ArkArrayRef 替换。temp 行钉活（产物无字段归宿可记）。
            SignatureCanonicalizerRegistry.getInstance().pinFieldSig(ref.getTempSigID());
            return new ArkArrayRef(ref.getBase(), ValueUtil.createConst(ref.getFieldName()));
        }

        // 判别联合消费——定义点（终点确定）走 graduateToFormal 快路径，新构造值（终点不确定）走 updateFieldSignature 决策表；static 为新建持有者
        // 保留构造（formal 分支持 canonical，params 分支构造实例）。
        const res = this.generateNewFieldSignature(ref, arkMethod.getDeclaringArkClass(), baseType);
        return this.applyFieldResolution(ref, res);
    }

    /**
     * @internal 终态执行——formal 分支（graduateToFormal 快路径 / static 形态替换）与
     * params 分支（static probe 转换 / 就地演进）的统一收敛。static params 转换前
     * probe 字段空间：miss 时 params 携带值空间成员（ns 导出的 class/enum、字段式
     * static 方法引用），无 formal 归宿——直接转换会走 clear+miss error 路由并
     * 多占一个 slot；miss 落入 updateFieldSignature（就地演进，上下文保留）。
     */
    public static applyFieldResolution(ref: AbstractFieldRef, res: FieldSigResolution): AbstractFieldRef {
        if (res === null) {
            return ref;
        }
        if (res.kind === 'formal') {
            const formalId = res.formalId ?? 0;
            if (formalId <= 0) {
                return ref;
            }
            if (res.staticFlag) {
                ref.retireTempTo(formalId);
                const canonical = SignatureCanonicalizerRegistry.getInstance().fieldSigCanonicalizer.get(formalId);
                return new ArkStaticFieldRef(canonical!);
            }
            ref.graduateToFormal(formalId);
            return ref;
        }
        if (res.staticFlag) {
            return IRInference.applyStaticParamsResolution(ref, res);
        }
        ref.updateFieldSignature(res.fieldName, res.declaringOrID, res.type, res.staticFlag, res.namespaceDeclared);
        return ref;
    }

    /** params+static 分支的统一收敛（applyFieldResolution 与 updateRefSignature 共用）。 */
    private static applyStaticParamsResolution(ref: AbstractFieldRef, resolution: ParamsFieldResolution): AbstractFieldRef {
        let staticSig: FieldSignature;
        const registry = SignatureCanonicalizerRegistry.getInstance();
        if (typeof resolution.declaringOrID === 'number') {
            const typeID = registry.getOrCreateTypeId(resolution.type);
            staticSig = resolution.namespaceDeclared
                ? new FieldSignature(resolution.fieldName, resolution.declaringOrID, typeID, resolution.staticFlag, true)
                : new FieldSignature(resolution.fieldName, resolution.declaringOrID, typeID, resolution.staticFlag);
        } else {
            staticSig = new FieldSignature(resolution.fieldName, resolution.declaringOrID, resolution.type, resolution.staticFlag);
        }
        const existingId = registry.fieldSigCanonicalizer.getExistingId(staticSig);
        if (existingId !== -1) {
            // 替换埋葬：static params 形态（新 ref 自走首路径，旧 ref 埋葬带 formal 归宿。
            ref.retireTempTo(existingId);
            return new ArkStaticFieldRef(registry.fieldSigCanonicalizer.get(existingId)!);
        }
        // formal miss：进行原地修改，新 ref 直接复用旧 ref 的 temp id，旧 ref 持有者实时可见；
        // 行不可共享（formal-held / 行已 retire）时新建 stub 独立演进，命中 formal 则旧 ref 埋葬带归宿（retireTempTo）。
        const sharedTempId = ref.getFieldSigID() === -1 ? ref.getTempSigID() : undefined;
        const sharedSig = sharedTempId !== undefined ? registry.tempFieldSigCanonicalizer.get(sharedTempId) : undefined;
        const staticRef = new ArkStaticFieldRef(sharedSig ?? ArkSignatureBuilder.buildFieldSignatureFromFieldName(resolution.fieldName, true));
        staticRef.updateFieldSignature(resolution.fieldName, resolution.declaringOrID, resolution.type, resolution.staticFlag, resolution.namespaceDeclared);
        if (sharedSig === undefined) {
            const staticFormalId = staticRef.getFieldSigID();
            if (staticFormalId > 0) {
                ref.retireTempTo(staticFormalId);
            }
        }
        return staticRef;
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
            // this-semantic guard (same as ArkTSLocalInference.infer): only the AC's
            // %instInit rebinds this to the enclosing (host) this; the AC's own methods
            // (constructor, named method properties) keep the build-time this — ClassType(AC).
            if (declaringArkClass.isAnonymousClass() && arkMethod.getName() === INSTANCE_INIT_METHOD_NAME) {
                let newBase = this.inferThisLocal(arkMethod);
                if (newBase) {
                    instance.setBase(newBase);
                }
            } else if (base.getTypeID === UnknownType.getInstanceID) {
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
            const thisTypeID = TypeInference.inferBaseType(arkClass.getSignature().getDeclaringClassName(), arkClass);
            if (thisTypeID && resolveChild(thisTypeID) instanceof ClassType) {
                const newBase = new Local(THIS_NAME, thisTypeID);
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
        let realTypes: Type[] | undefined;
        const len = expr.getArgs().length;
        for (let index = 0; index < len; index++) {
            const arg = expr.getArg(index);
            if (index >= parameters.length) {
                break;
            }
            const argType = arg.getType();
            const paramType = parameters[index].getType();
            realTypes = this.inferArg(expr, argType, paramType, scene, realTypes);
        }
        if (realTypes !== undefined && realTypes.length > 0 && !expr.getRealGenericTypes()) {
            expr.setRealGenericTypes(realTypes);
        }
    }

    public static inferArg(expr: AbstractInvokeExpr, argType: Type, paramType: Type, scene: Scene, realTypes?: Type[]): Type[] | undefined {
        if (paramType instanceof UnionType) {
            const unionTypes = paramType.getTypes();
            for (let i = 0; i < unionTypes.length; i++) {
                realTypes = this.inferArg(expr, argType, unionTypes[i], scene, realTypes);
            }
        } else if (paramType instanceof AliasType) {
            realTypes = this.inferArg(expr, argType, paramType.getOriginalType(), scene, realTypes);
        } else if (paramType instanceof ArrayType && argType instanceof ArrayType) {
            realTypes = this.inferArg(expr, argType.getBaseType(), paramType.getBaseType(), scene, realTypes);
        } else if (expr instanceof ArkInstanceInvokeExpr && expr.getBase().getType() instanceof ArrayType) {
            if (paramType instanceof ArrayType && paramType.getBaseType() instanceof GenericType) {
                realTypes = this.inferArg(expr, argType, (expr.getBase().getType() as ArrayType).getBaseType(), scene, realTypes);
            }
        }

        if (paramType instanceof ClassType && scene.getProjectSdkMap().has(paramType.getClassSignature().getDeclaringFileSignature().getProjectName())) {
            this.inferArgTypeWithSdk(paramType, scene, argType);
        } else if (paramType instanceof GenericType) {
            if (realTypes === undefined) {
                realTypes = [];
            }
            if (!realTypes[paramType.getIndex()]) {
                realTypes[paramType.getIndex()] = argType;
            }
        } else if (paramType instanceof AnyType) {
            if (realTypes === undefined) {
                realTypes = [];
            }
            realTypes.push(argType);
        } else if (paramType instanceof FunctionType && argType instanceof FunctionType) {
            TypeInference.inferFunctionType(argType, paramType.getMethodSignature().getMethodSubSignature(), expr.getRealGenericTypes());
        }
        return realTypes;
    }

    public static inferRightWithSdkType(leftType: Type, rightType: Type, ackClass: ArkClass): void {
        if (leftType instanceof AliasType) {
            this.inferRightWithSdkType(TypeInference.replaceAliasType(leftType), rightType, ackClass);
        } else if (leftType instanceof UnionType) {
            const unionTypes = leftType.getTypes();
            for (let i = 0; i < unionTypes.length; i++) {
                this.inferRightWithSdkType(unionTypes[i], rightType, ackClass);
            }
        } else if (leftType instanceof ClassType) {
            IRInference.inferArgTypeWithSdk(leftType, ackClass.getDeclaringArkFile().getScene(), rightType);
        } else if (rightType instanceof ArrayType && leftType instanceof ArrayType) {
            const baseType = TypeInference.replaceAliasType(leftType.getBaseType());
            if (baseType instanceof ClassType) {
                IRInference.inferArgTypeWithSdk(baseType, ackClass.getDeclaringArkFile().getScene(), rightType.getBaseType());
            }
        } else if (rightType instanceof FunctionType && leftType instanceof FunctionType) {
            TypeInference.inferFunctionType(rightType, leftType.getMethodSignature().getMethodSubSignature(), undefined);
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
        if (baseType instanceof AliasType) {
            return this.inferInvokeExpr(expr, baseType.getOriginalType(), methodName, scene);
        } else if (baseType instanceof UnionType) {
            for (let type of baseType.flatType()) {
                if (type instanceof UndefinedType || type instanceof NullType) {
                    continue;
                }
                let result = this.inferInvokeExpr(expr, type, methodName, scene);
                if (result) {
                    return result;
                }
            }
        }
        if (baseType instanceof ClassType) {
            return this.inferInvokeExprWithDeclaredClass(expr, baseType, methodName, scene);
        } else if (baseType instanceof AnnotationNamespaceType) {
            const namespace = scene.getNamespace(baseType.getNamespaceSignature());
            if (namespace) {
                // 多实体探测：跨文件同名 ns（Intl 系）的后续文件实体持有该文件声明的成员
                const foundMethod = ModelUtils.findPropertyInNamespaces(methodName, namespace);
                if (foundMethod instanceof ArkMethod) {
                    let signature = foundMethod.matchMethodSignature(expr.getArgs());
                    TypeInference.inferSignatureReturnType(signature, foundMethod);
                    expr.setMethodSignature(signature);
                    return expr instanceof ArkInstanceInvokeExpr ? new ArkStaticInvokeExpr(signature, expr.getArgs(), expr.getRealGenericTypes()) : expr;
                }
            }
        } else if (baseType instanceof FunctionType) {
            return IRInference.inferInvokeExprWithFunction(methodName, expr, baseType, scene);
        } else if (baseType instanceof ArrayType) {
            return IRInference.inferInvokeExprWithArray(methodName, expr, baseType, scene);
        }
        return null;
    }

    public static inferInvokeExprWithArray(methodName: string, expr: AbstractInvokeExpr, baseType: ArrayType, scene: Scene): AbstractInvokeExpr | null {
        const arrayInterface = SdkUtils.getSdkGlobal(Builtin.ARRAY);
        if (arrayInterface instanceof ArkClass) {
            return this.inferInvokeExpr(
                expr,
                resolveChild(ClassType.getOrCreate(arrayInterface.getSignature(), [baseType.getBaseTypeID()])),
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

    public static inferInvokeExprWithFunction(methodName: string, expr: AbstractInvokeExpr, baseType: FunctionType, scene: Scene): AbstractInvokeExpr | null {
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

    public static inferInvokeExprWithDeclaredClass(expr: AbstractInvokeExpr, baseType: ClassType, methodName: string, scene: Scene): AbstractInvokeExpr | null {
        const result = this.inferSpecialMethod(expr, baseType, methodName);
        if (result) {
            return result;
        }
        // 候选 declaredClass 序：签名归属实体优先（scene.getClass 值直查），再补该名字的全部全局成员提供者。
        const declaredClasses: Set<ArkClass> = new Set();
        const bySig = SignatureCanonicalizerRegistry.getInstance().getClassById(baseType.getClassSigID());
        if (bySig instanceof ArkClass) {
            declaredClasses.add(bySig);
        }
        for (const c of SdkUtils.getSdkGlobalMemberClasses(baseType.getClassSignature().getClassName())) {
            declaredClasses.add(c);
        }
        // ns 兄弟类候选：跨文件同名 namespace（Intl 系）中后续文件的同名类持有该文件
        // 声明的成员（等价旧 copyNamespace 互拷可见性；登记序 = DFS 文件序）。
        if (bySig instanceof ArkClass) {
            for (const sibling of SdkUtils.getNamespacedSiblingClasses(bySig)) {
                declaredClasses.add(sibling);
            }
        }
        if (methodName === CONSTRUCTOR_NAME) {
            return this.invokeConstructorOnClasses(expr, declaredClasses, baseType, methodName);
        }
        // 成员聚合：跨实体收集同名 method/field 候选（方法重载分散在各实体的场景，
        // 如 ObjectConstructor.keys 的 es5/es2015.core 重载）。方法候选按"实参精确
        // 匹配"优先——对齐旧胖类 matchMethodSignature 的 find(isMatched) ?? [0] 语义。
        const methodCandidates: Array<{ method: ArkMethod; declaredClass: ArkClass }> = [];
        const fieldCandidates: Array<{ member: ArkField | Local; declaredClass: ArkClass }> = [];
        for (const declaredClass of declaredClasses) {
            const member = ModelUtils.findPropertyInClass(methodName, declaredClass);
            if (member instanceof ArkClass) {
                const m = member.getMethodWithName(CALL_SIGNATURE_NAME) ?? member.getMethodWithName(CONSTRUCTOR_NAME);
                if (m) {
                    methodCandidates.push({ method: m, declaredClass });
                }
            } else if (member instanceof ArkMethod) {
                methodCandidates.push({ method: member, declaredClass });
            } else if (member instanceof ArkField || member instanceof Local) {
                fieldCandidates.push({ member, declaredClass });
            }
        }
        for (const c of methodCandidates) {
            if (this.methodMatchesArgs(c.method, expr.getArgs(), scene)) {
                return this.invokeMatchedMethod(expr, c.method, c.declaredClass, baseType);
            }
        }
        if (methodCandidates.length > 0) {
            const c = methodCandidates[0];
            return this.invokeMatchedMethod(expr, c.method, c.declaredClass, baseType);
        }
        for (const f of fieldCandidates) {
            expr.setRealGenericTypeIDs(IRInference.getRealTypes(expr, f.declaredClass, baseType));
            return this.changePtrInvokeExpr(f.member, scene, expr) ?? expr;
        }
        return null;
    }

    /** Whether any declaration of the method matches the given args precisely (arg-count window + type match). */
    private static methodMatchesArgs(method: ArkMethod, args: Value[], scene: Scene): boolean {
        return (method.getDeclareSignatures() ?? []).some((f: MethodSignature) => {
            const parameters = f.getMethodSubSignature().getParameters();
            const max = parameters.length;
            let min = 0;
            while (min < max && !parameters[min].isOptional()) {
                min++;
            }
            return args.length >= min && args.length <= max && ModelUtils.isMatched(parameters, args, scene);
        });
    }

    /** Bind the matched method onto the invoke expr (signature + generics + static conversion). */
    private static invokeMatchedMethod(expr: AbstractInvokeExpr, method: ArkMethod, declaredClass: ArkClass, baseType: ClassType): AbstractInvokeExpr {
        const methodSignature = method.matchMethodSignature(expr.getArgs());
        TypeInference.inferSignatureReturnType(methodSignature, method);
        expr.setMethodSignature(this.replaceMethodSignature(expr.getMethodSignature(), methodSignature));
        expr.setRealGenericTypeIDs(IRInference.getRealTypes(expr, declaredClass, baseType, method));
        if (expr instanceof ArkInstanceInvokeExpr && (method.isStatic() || method.getDeclaringArkClass().isDefaultArkClass())) {
            return new ArkStaticInvokeExpr(methodSignature, expr.getArgs(), expr.getRealGenericTypes());
        }
        return expr;
    }

    /**
     * Constructor-call handling across candidate classes: the first candidate owning a
     * real construct-signature / call / constructor method wins; when none does, the
     * legacy stub signature (over the base type) is kept.
     */
    private static invokeConstructorOnClasses(
        expr: AbstractInvokeExpr,
        declaredClasses: Set<ArkClass>,
        baseType: ClassType,
        methodName: string
    ): AbstractInvokeExpr {
        for (const declaredClass of declaredClasses) {
            const method =
                declaredClass.getMethodWithName(CONSTRUCT_SIGNATURE_NAME) ??
                declaredClass.getMethodWithName(CALL_SIGNATURE_NAME) ??
                declaredClass.getMethodWithName(CONSTRUCTOR_NAME);
            if (method) {
                return this.invokeMatchedMethod(expr, method, declaredClass, baseType);
            }
        }
        // No-constructor fallback (built-in lib classes behind the var-side XxxConstructor
        // pattern, declare-only classes, C++ structs with an implicit default constructor, ...):
        // swap in the resolved-sh signature unconditionally — the declaring side is the
        // resolved baseType's class signature, so the MethodSignature object overload routes
        // the declaring class through the formal hit path (no clear+miss error route), and
        // no model registration happens here. Guarding this with a formal probe would strand
        // the expr on its build-time %unk stub whenever the constructor has no declaration
        // (C++ includeInScope MyStruct regression).
        const subSignature = new MethodSubSignature(methodName, [], baseType.getClassSignature().getClassTypeID());
        expr.setMethodSignature(new MethodSignature(baseType.getClassSignature(), subSignature));
        return expr;
    }

    private static inferSpecialMethod(expr: AbstractInvokeExpr, baseType: ClassType, methodName: string): AbstractInvokeExpr | null {
        // Fires only on the UNRESOLVED iterator stub (old: virtual 'ES2015' project check).
        // Resolved SDK IterableIterator types take the normal declared-class path below.
        if (methodName === Builtin.ITERATOR_NEXT && baseType.getClassSigID() === -1 && baseType.getClassSignature().getClassName() === Builtin.ITERATOR) {
            expr.getMethodSignature().getMethodSubSignature().setReturnTypeID(Builtin.ITERATOR_RESULT_CLASS_TYPE_ID);
            expr.setRealGenericTypes(baseType.getRealGenericTypes());
            return expr;
        }
        return null;
    }

    private static changePtrInvokeExpr(method: ArkField | Local, scene: Scene, expr: AbstractInvokeExpr | ArkInstanceInvokeExpr): ArkPtrInvokeExpr | null {
        let type: Type | undefined = method.getType();
        if (expr.getRealGenericTypes() && TypeInference.checkType(type, IS_GENERIC_OR_ANY)) {
            type = TypeInference.replaceTypeWithReal(type, expr.getRealGenericTypes());
        }
        if (type instanceof UnionType) {
            const funType = type.getTypes().find(t => t instanceof FunctionType);
            if (funType instanceof FunctionType) {
                type = funType;
            } else {
                type = type.getTypes().find(t => t instanceof ClassType);
            }
        }
        let methodSignature;
        if (type instanceof FunctionType) {
            methodSignature = type.getMethodSignature();
        } else if (type instanceof ClassType) {
            const methodName = type.getClassSignature().getClassName() === FUNCTION ? CALL : CALL_SIGNATURE_NAME;
            const callback = scene.getClass(type.getClassSignature())?.getMethodWithName(methodName);
            if (callback) {
                methodSignature = callback.getSignature();
            }
        }
        if (methodSignature) {
            const ptr =
                method instanceof Local
                    ? method
                    : expr instanceof ArkInstanceInvokeExpr
                      ? new ArkInstanceFieldRef(expr.getBase(), method.getSignature())
                      : new ArkStaticFieldRef(method.getSignature());
            return new ArkPtrInvokeExpr(methodSignature, ptr, expr.getArgs(), expr.getRealGenericTypes());
        }
        return null;
    }

    private static getRealTypes(expr: AbstractInvokeExpr, declaredClass: ArkClass | null, baseType: ClassType, method?: ArkMethod): number[] | undefined {
        let realTypes: number[] | undefined;
        if (method?.getGenericTypeIDs()) {
            expr.getMethodSignature()
                .getMethodSubSignature()
                .getParameters()
                .filter(p => !p.getName().startsWith(LEXICAL_ENV_NAME_PREFIX))
                .forEach((p, i) => {
                    if (TypeInference.checkType(p.getType(), IS_GENERIC)) {
                        if (realTypes === undefined) {
                            realTypes = [];
                        }
                        realTypes.push(expr.getArg(i).getTypeID());
                    }
                });
        }
        if (realTypes) {
            return realTypes;
        }
        if (declaredClass !== null && declaredClass.hasComponentDecorator()) {
            return [declaredClass.getSignature().getClassTypeID()];
        }
        realTypes = expr.getRealGenericTypeIDs() ?? baseType.getRealGenericTypeIDs() ?? declaredClass?.getRealTypeIDs();
        return realTypes;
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
            if (argMethod != null && argMethod.getBody()) {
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
        const baseTypeID: number = base.getTypeID();
        const baseType = resolveChild(baseTypeID);
        let newBaseTypeID: number | null = null;
        if (baseType instanceof UnclearReferenceType) {
            newBaseTypeID = TypeInference.inferUnclearRefName(baseType.getName(), arkClass);
        } else if (baseType instanceof AliasType) {
            const latest = baseType.getLatestFromDeclaration();
            if (latest !== baseType) {
                newBaseTypeID = internChild(latest);
                base.setTypeID(newBaseTypeID);
            }
        } else if (TypeUtils.isUnclear(baseTypeID)) {
            const declaringStmt = base.getDeclaringStmt();
            if (!declaringStmt) {
                newBaseTypeID = ModelUtils.findDeclaredLocalType(base.getName(), arkMethod) ?? TypeInference.inferBaseType(base.getName(), arkClass);
            }
        }
        if (newBaseTypeID !== null && (baseType instanceof UnionType || newBaseTypeID > 0)) {
            base.setTypeID(newBaseTypeID);
        }
    }

    public static inferInstanceMember<T extends U, U extends Value>(
        baseType: Type,
        value: T,
        arkMethod: ArkMethod,
        inferMember: (declareType: Type, value: T, arkMethod: ArkMethod) => U | null
    ): U | null {
        if (baseType instanceof PrimitiveType) {
            // Convert primitive types to their wrapper class types
            const name = baseType instanceof LiteralType ? typeof baseType.getLiteralName() : baseType.getName();
            const className = baseType instanceof BigIntType ? Builtin.BIGINT : name.charAt(0).toUpperCase() + name.slice(1);
            const arrayClass = SdkUtils.getSdkGlobal(className);
            if (arrayClass instanceof ArkClass) {
                return inferMember(
                    resolveChild(ClassType.getOrCreate(arrayClass.getSignature(), arrayClass.getRealTypeIDs())),
                    value,
                    arkMethod
                );
            }
        } else if (baseType instanceof EnumValueType) {
            const newType = baseType.getConstant()?.getType();
            return newType ? IRInference.inferInstanceMember(newType, value, arkMethod, inferMember) : null;
        } else if (baseType instanceof AliasType) {
            return IRInference.inferInstanceMember(TypeInference.replaceAliasType(baseType), value, arkMethod, inferMember);
        } else if (baseType instanceof UnionType) {
            // 成员试探序无关的两轮优先：结果（含原地改进，物化后的 getType()）clear 非 any 优先于 clear any
            // （与 generateNewFieldSignature 同语义，对冲 sorted 存储下成员顺序随 ID 分配序漂移——
            // Yield<number> 的 value:number 应胜过 Return<any> 的 value:any）。
            let anyFallback: U | null | undefined;
            for (let type of baseType.getTypes()) {
                if (type instanceof UndefinedType || type instanceof NullType) {
                    continue;
                }
                let result = IRInference.inferInstanceMember(type, value, arkMethod, inferMember);
                if (!result) {
                    continue;
                }
                if (result.getTypeID() === AnyType.getInstanceID()) {
                    anyFallback = anyFallback ?? result;
                    continue;
                }
                return result;
            }
            return anyFallback ?? null;
        } else if (baseType instanceof IntersectionType) {
            for (let type of baseType.getTypes()) {
                if (type instanceof UndefinedType || type instanceof NullType) {
                    continue;
                }
                let result = IRInference.inferInstanceMember(type, value, arkMethod, inferMember);
                if (result) {
                    return result;
                }
            }
        } else if (baseType instanceof GenericType) {
            const newType = baseType.getDefaultType() ?? baseType.getConstraint();
            return newType ? IRInference.inferInstanceMember(newType, value, arkMethod, inferMember) : null;
        }
        return inferMember(baseType, value, arkMethod);
    }

    public static generateNewFieldSignature(ref: AbstractFieldRef, arkClass: ArkClass, baseType: Type): FieldSigResolution {
        if (baseType instanceof UnionType) {
            // Union 试探按 resolution.type 判 unclear（formal 分支带定义点 type，params 分支即构造 type——零实例读取）。
            // 两轮优先级：clear 非 any 优先于 clear any（any 信息量最低——Yield<number>.value:number 优先于 Return<any>.value:any，
            // 与成员试探序无关，对冲 sorted 存储下成员顺序随 ID 分配序漂移）。
            let anyFallback: FieldSigResolution | null = null;
            for (let type of baseType.flatType()) {
                if (type instanceof UndefinedType || type instanceof NullType) {
                    continue;
                }
                let resolution = this.generateNewFieldSignature(ref, arkClass, type);
                if (resolution === null || TypeInference.isUnclearType(resolution.type)) {
                    continue;
                }
                if (resolution.type instanceof AnyType) {
                    anyFallback = anyFallback ?? resolution;
                    continue;
                }
                return resolution;
            }
            return anyFallback;
        } else if (baseType instanceof AliasType) {
            return this.generateNewFieldSignature(ref, arkClass, baseType.getOriginalType());
        } else if (baseType instanceof ArrayType) {
            const arrayClass = SdkUtils.getSdkGlobal(Builtin.ARRAY);
            if (arrayClass instanceof ArkClass) {
                baseType = resolveChild(ClassType.getOrCreate(arrayClass.getSignature(), [baseType.getBaseTypeID()]));
            }
        }
        return IRInference.getFieldSignature(ref, baseType, arkClass);
    }

    public static updateRefSignature(baseType: Type, ref: AbstractFieldRef, arkMethod: ArkMethod): AbstractRef | null {
        const fieldName = ref.getFieldName().replace(/[\"|\']/g, '');
        if (baseType instanceof TupleType) {
            return this.updateTupleElementType(ref, fieldName, baseType);
        }
        if (baseType instanceof ArrayType) {
            if (ref instanceof ArkInstanceFieldRef && ref.isDynamic()) {
                // dynamic ref 被 ArkArrayRef 替换。temp 行钉活（产物 ArkArrayRef 无字段归宿可记，埋葬会使仍持有旧 ref 的一方的三级查找全落空）。
                SignatureCanonicalizerRegistry.getInstance().pinFieldSig(ref.getTempSigID());
                return new ArkArrayRef(ref.getBase(), TypeInference.getLocalFromMethodBody(fieldName, arkMethod) ?? ValueUtil.createConst(fieldName));
            }
            const arrayClass = SdkUtils.getSdkGlobal(Builtin.ARRAY);
            if (arrayClass instanceof ArkClass) {
                baseType = resolveChild(ClassType.getOrCreate(arrayClass.getSignature(), [baseType.getBaseTypeID()]));
            }
        } else if (baseType instanceof FunctionType) {
            const arrayClass = SdkUtils.getSdkGlobal(Builtin.FUNCTION);
            if (arrayClass instanceof ArkClass) {
                baseType = resolveChild(arrayClass.getSignature().getClassTypeID());
            }
        }
        const resolution = IRInference.genFieldSignature(fieldName, baseType, ref, arkMethod);
        if (resolution === null || (resolution.kind === 'formal' && (resolution.formalId ?? 0) <= 0)) {
            return null;
        }
        if (resolution.kind === 'getter') {
            // getter 裸引用被 invokeExpr 替换。temp 行钉活（产物无字段归宿可记，埋葬会使仍持有旧 ref 的一方的三级查找全落空）。
            SignatureCanonicalizerRegistry.getInstance().pinFieldSig(ref.getTempSigID());
            return resolution.value;
        }
        if (resolution.kind === 'params') {
            if (resolution.staticFlag) {
                return IRInference.applyStaticParamsResolution(ref, resolution);
            }
            ref.updateFieldSignature(resolution.fieldName, resolution.declaringOrID, resolution.type, resolution.staticFlag, resolution.namespaceDeclared);
            return ref;
        }
        const formalId = resolution.formalId ?? 0;
        if (resolution.staticFlag) {
            ref.retireTempTo(formalId);
            return new ArkStaticFieldRef(SignatureCanonicalizerRegistry.getInstance().fieldSigCanonicalizer.get(formalId)!);
        }
        ref.graduateToFormal(formalId);
        return ref;
    }

    /** TupleType 前置：元组索引字段的类型直写（'0'/'1' → 对应元素类型）。 */
    private static updateTupleElementType(ref: AbstractFieldRef, fieldName: string, baseType: TupleType): AbstractRef {
        const n = Number(fieldName);
        if (!isNaN(n) && n < baseType.getTypes().length) {
            ref.getFieldSignature().setType(baseType.getTypes()[n]);
        }
        return ref;
    }

    private static genFieldSignature(fieldName: string, baseType: Type, ref: AbstractFieldRef, arkMethod: ArkMethod): FieldPropertyResolution {
        const arkClass = arkMethod.getDeclaringArkClass();
        const propertyAndType = TypeInference.inferFieldType(baseType, fieldName, arkClass);
        let propertyType = IRInference.repairType(propertyAndType ? resolveChild(propertyAndType[1]) : undefined, fieldName, arkClass);
        if (baseType instanceof ClassType) {
            const property = propertyAndType?.[0] ?? IRInference.findPropertyFormChildrenClass(fieldName, arkClass, baseType);
            if (property instanceof ArkMethod && property.getName().startsWith(GETTER_PREFIX) && ref instanceof ArkInstanceFieldRef) {
                const expr = property.isStatic()
                    ? new ArkStaticInvokeExpr(property.getSignature(), [])
                    : new ArkInstanceInvokeExpr(ref.getBase(), property.getSignature(), []);
                return { kind: 'getter', value: expr };
            }
            const staticFlag =
                baseType.getClassSignature().getClassName() === DEFAULT_ARK_CLASS_NAME ||
                ((property instanceof ArkField || property instanceof ArkMethod) && property.isStatic());
            if (property instanceof ArkField && property.getCategory() !== FieldCategory.ENUM_MEMBER) {
                // 非泛型与泛型字段统一用定义点签名（formal 身份）。泛型字段（定义点 type 为 GenericType）的使用点实例化由 ref.realFieldTypes 承载
                // （Expr.realGenericTypes 同构，getType() 动态组合）。实参表从 baseType 提取（与 inferFieldType 的 replaceTypeWithReal 同源）。
                // 实参表残留无害：getType 的 Generic/Any 守卫使非泛型 type 不受影响。
                let fieldType = property.getType();
                if (fieldType instanceof GenericType) {
                    ref.setRealGenericTypeIDs(baseType.getRealGenericTypeIDs());
                }

                if (TypeInference.isUnclearType(fieldType)) {
                    fieldType = this.refineFieldTypeFromBaseInitializer(ref, property, fieldName, fieldType, arkMethod);
                }
                return { kind: 'formal', formalId: property.getFieldSigID(), staticFlag, type: fieldType };
            }
            // getClassSignature() (not getClassSigID()): the class may still be unclear and
            // live in the temp canonicalizer; the object overload interns it properly.
            const baseSignature = property instanceof ArkMethod ? property.getSignature().getDeclaringClassSignature() : baseType.getClassSignature();
            return { kind: 'params', fieldName, declaringOrID: baseSignature, type: propertyType ?? ref.getType(), staticFlag, namespaceDeclared: false };
        } else if (baseType instanceof AnnotationNamespaceType) {
            return {
                kind: 'params',
                fieldName,
                declaringOrID: baseType.getNamespaceSignature().getNamespaceSigID(),
                type: propertyType ?? ref.getType(),
                staticFlag: true,
                namespaceDeclared: true,
            };
        }
        return null;
    }

    private static getFieldSignature(ref: AbstractFieldRef, baseType: Type, arkClass: ArkClass): FieldSigResolution {
        const fieldName = ref.getFieldName().replace(/[\"|\']/g, '');
        const propertyAndType = TypeInference.inferFieldType(baseType, fieldName, arkClass);
        let propertyType = IRInference.repairType(propertyAndType ? resolveChild(propertyAndType[1]) : undefined, fieldName, arkClass);
        let staticFlag: boolean;
        let signature: ClassSignature | NamespaceSignature;
        if (baseType instanceof ClassType) {
            let property = propertyAndType?.[0];
            if (!property) {
                const subField = this.findPropertyFormChildrenClass(fieldName, arkClass, baseType);
                if (subField) {
                    property = subField;
                }
            } else if (property instanceof ArkField && property.getCategory() !== FieldCategory.ENUM_MEMBER) {
                // 非泛型与泛型字段统一返回定义点签名；泛型字段的使用点实例化由 ref.realFieldTypes 承载（与 genFieldSignature 分支同构）。
                let fieldType = property.getType();
                if (fieldType instanceof GenericType) {
                    ref.setRealGenericTypeIDs(baseType.getRealGenericTypeIDs());
                }

                if (TypeInference.isUnclearType(fieldType)) {
                    fieldType = this.refineFieldTypeFromBaseInitializer(ref, property, fieldName, fieldType);
                }
                // 定义点 canonical——formalId 直读（终点确定）。
                return { kind: 'formal', formalId: property.getFieldSigID(), staticFlag: property.isStatic(), type: fieldType };
            }
            staticFlag =
                baseType.getClassSignature().getClassName() === DEFAULT_ARK_CLASS_NAME ||
                ((property instanceof ArkField || property instanceof ArkMethod) && property.isStatic());
            // Note: baseType.getClassSignature() (not getClassSigID()) — the class may still be
            // unclear and live in the temp canonicalizer (classSigID === -1); the object overload
            // interns it properly.
            signature = property instanceof ArkMethod ? property.getSignature().getDeclaringClassSignature() : baseType.getClassSignature();
        } else if (baseType instanceof ArrayType) {
            const property = propertyAndType?.[0];
            if (property instanceof ArkField) {
                // 定义点 canonical（Array 字段）。
                return { kind: 'formal', formalId: property.getFieldSigID(), staticFlag: property.isStatic(), type: property.getType() };
            }
            return null;
        } else if (baseType instanceof AnnotationNamespaceType) {
            staticFlag = true;
            signature = baseType.getNamespaceSignature();
        } else {
            return null;
        }
        // 新构造值（终点不确定）——参数元组。
        return signature instanceof NamespaceSignature
            ? {
                  kind: 'params',
                  fieldName,
                  declaringOrID: signature.getNamespaceSigID(),
                  type: propertyType ?? ref.getType(),
                  staticFlag,
                  namespaceDeclared: true,
              }
            : { kind: 'params', fieldName, declaringOrID: signature, type: propertyType ?? ref.getType(), staticFlag, namespaceDeclared: false };
    }

    /**
     * 声明类型路径的字段类型 unclear（如 interface 无标注字段的声明类型路径）时的值类型精化：
     * base local 的初始化 stmt（declaringStmt）右值类型是 clear ClassType（对象字面量匿名类等）
     * 时，取值类型上同名字段的定义点类型回填。fieldSig 保持声明锚定不变，仅经精度栅栏单向
     * 精化 formal canonical 的类型（unclear → clear，与 AbstractFieldRef.route 的栅栏同语义）。
     * base 是全局变量的使用点 local（无方法内定义 stmt）时，经 findDeclaredLocal 桥接文件级
     * def local（顶层 const 的初始化在 default 方法中）。
     */
    private static refineFieldTypeFromBaseInitializer(
        ref: AbstractFieldRef,
        property: ArkField,
        fieldName: string,
        unclearType: Type,
        arkMethod?: ArkMethod
    ): Type {
        if (!(ref instanceof ArkInstanceFieldRef)) {
            return unclearType;
        }
        const base = ref.getBase();
        if (!(base instanceof Local)) {
            return unclearType;
        }
        let declaringStmt = base.getDeclaringStmt();
        if (!(declaringStmt instanceof ArkAssignStmt) && arkMethod !== undefined) {
            const declaredLocal = ModelUtils.findDeclaredLocal(base, arkMethod, 1);
            const declaredStmt = declaredLocal?.getDeclaringStmt();
            if (declaredStmt instanceof ArkAssignStmt) {
                declaringStmt = declaredStmt;
            }
        }
        if (!(declaringStmt instanceof ArkAssignStmt)) {
            return unclearType;
        }
        const valueType = declaringStmt.getRightOp().getType();
        if (!(valueType instanceof ClassType) || TypeInference.isUnclearType(valueType)) {
            return unclearType;
        }
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const valueClass = registry.getClassById(valueType.getClassSigID());
        const valueField = valueClass?.getFieldWithName(fieldName);
        if (!valueField) {
            return unclearType;
        }
        const refinedTypeID = valueField.getTypeID();
        if (TypeUtils.isUnclear(refinedTypeID)) {
            return unclearType;
        }
        const canonical = registry.fieldSigCanonicalizer.get(property.getFieldSigID());
        if (canonical !== undefined && TypeUtils.isUnclear(canonical.getTypeID())) {
            canonical.setTypeID(refinedTypeID);
        }
        return resolveChild(refinedTypeID);
    }

    private static findPropertyFormChildrenClass(fieldName: string, arkClass: ArkClass, baseType: ClassType): ArkField | ArkMethod | null {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        if (baseType.getClassSignature().getClassName() !== DEFAULT_ARK_CLASS_NAME) {
            // Unclear stubs have no formal model, so getClassBySig returns undefined for
            // them — the extended-class lookup below is naturally skipped (read-only lookup).
            const extendedClasses = registry.getClassBySig(baseType.getClassSignature())?.getExtendedClassList();
            if (!extendedClasses) {
                return null;
            }
            for (const subClass of extendedClasses) {
                const property = TypeInference.inferFieldType(
                    resolveChild(ClassType.getOrCreate(subClass.getSignature(), subClass.getRealTypeIDs())),
                    fieldName,
                    subClass
                );
                if (property && property[0]) {
                    return property[0];
                }
            }
        }
        return null;
    }

    private static repairType(propertyType: Type | undefined, fieldName: string, arkClass: ArkClass): Type | undefined {
        if (!propertyType || propertyType instanceof UnknownType) {
            const newTypeID = TypeInference.inferBaseType(fieldName, arkClass);
            if (newTypeID !== null) {
                propertyType = resolveChild(newTypeID);
            }
        } else if (TypeInference.isUnclearType(propertyType)) {
            const newTypeID = TypeInference.inferUnclearedType(propertyType, arkClass);
            if (newTypeID !== null) {
                propertyType = resolveChild(newTypeID);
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
        if (TypeUtils.isUnclear(anonField.getSignature().getTypeID())) {
            anonField.getSignature().setTypeID(property.getSignature().getTypeID());
        }
    }

    public static inferAliasTypeExpr(expr: AliasTypeExpr, arkMethod: ArkMethod): AbstractExpr {
        const originalObject = expr.getOriginalObject();
        let model;
        if (originalObject instanceof Local) {
            model = ModelUtils.findArkModelByRefName(originalObject.getName(), arkMethod.getDeclaringArkClass());
        } else if (originalObject instanceof AbstractTypeExpr) {
            const typeID = originalObject.inferType(arkMethod);
            model = resolveChild(typeID);
        } else if (originalObject instanceof Type) {
            const typeID = TypeInference.inferUnclearedType(originalObject, arkMethod.getDeclaringArkClass());
            const type = typeID !== null ? resolveChild(typeID) : undefined;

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
                    expr.setRealGenericTypes(TypeInference.inferRealGenericTypes(realTypes, arkMethod.getDeclaringArkClass()) ?? realTypes);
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
    public static inferTypeQueryExpr(expr: TypeQueryExpr, arkMethod: ArkMethod): number {
        const declaringKey = expr.getDeclaringKey();
        let opValue: Value | ArkBaseModel = expr.getOpValue();
        let genericTypeIDs = expr.getGenericTypeIDs();
        let evolved = false;

        if (genericTypeIDs) {
            for (let i = 0; i < genericTypeIDs.length; i++) {
                const newTypeID = TypeInference.inferUnclearedType(resolveChild(genericTypeIDs[i]), arkMethod.getDeclaringArkClass());
                if (newTypeID !== null && newTypeID !== genericTypeIDs[i]) {
                    genericTypeIDs[i] = newTypeID;
                    evolved = true;
                }
            }
        }

        let opValueTypeID: number;
        if (opValue instanceof ArkBaseModel) {
            opValueTypeID = ModelUtils.parseArkBaseModel2Type(opValue) ?? UnknownType.getInstanceID();
        } else {
            opValueTypeID = opValue.getTypeID();
        }

        if (TypeUtils.isUnclear(opValueTypeID)) {
            if (opValue instanceof Local) {
                const newOpValueTypeID = TypeInference.inferBaseType(opValue.getName(), arkMethod.getDeclaringArkClass());
                const newOpValueType = newOpValueTypeID ? resolveChild(newOpValueTypeID) : undefined;
                const scene = arkMethod.getDeclaringArkFile().getScene();
                if (newOpValueType instanceof ClassType) {
                    const resolved = ModelUtils.findArkModelBySignature(newOpValueType.getClassSignature(), scene);
                    if (resolved instanceof ArkBaseModel) {
                        opValue = resolved;
                        evolved = true;
                    }
                } else if (newOpValueType instanceof FunctionType) {
                    const resolved = ModelUtils.findArkModelBySignature(newOpValueType.getMethodSignature(), scene);
                    if (resolved instanceof ArkBaseModel) {
                        opValue = resolved;
                        evolved = true;
                    }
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

        if (!evolved) {
            return internChild(expr);
        }
        return TypeQueryExpr.getOrCreate(opValue, declaringKey, genericTypeIDs);
    }

    /**
     * 演进 KeyofTypeExpr 的 opType（unclear → clear）。非变异：演进经工厂构造新值返回新实例；
     * 无演进（opType 已 clear / TypeQuery 嵌套推导 / 推导失败）返回原实例。
     * 持有点由调用方接返回值写回（身份字段不可后置变异）。
     */
    public static inferKeyofTypeExpr(expr: KeyofTypeExpr, arkMethod: ArkMethod): number | null {
        const opTypeID = expr.getOpTypeID();

        if (!TypeUtils.isUnclear(opTypeID)) {
            return null;
        }
        const opType = resolveChild(opTypeID);
        if (opType instanceof TypeQueryExpr) {
            const evolvedQueryID = this.inferTypeQueryExpr(opType, arkMethod);
            if (evolvedQueryID !== opTypeID) {
                return KeyofTypeExpr.getOrCreate(evolvedQueryID);
            }
            return null;
        }
        const typeID = TypeInference.inferUnclearedType(opType, arkMethod.getDeclaringArkClass());
        if (typeID) {
            return KeyofTypeExpr.getOrCreate(typeID);
        }
        return null;
    }

    public static inferParameterRef(ref: ArkParameterRef, arkMethod: ArkMethod): AbstractRef {
        const paramType = ref.getType();
        if (paramType instanceof LexicalEnvType) {
            paramType
                .getClosures()
                .filter(c => TypeUtils.isUnclear(c.getTypeID()))
                .forEach(e => this.inferLocal(e, arkMethod));
            return ref;
        }
        const currParamTypeID = ref.getTypeID();
        if (TypeUtils.isUnclear(currParamTypeID)) {
            // TODO: 对于有impl sig的方法这里取其对应类型是正确的，但是对于SDK中只有声明接口时这里没有充分考虑所有重载形态后选出正确的类型。
            const signature = arkMethod.getSignature();
            const paramTypeID = signature.getMethodSubSignature().getParameters()[ref.getIndex()]?.getTypeID();
            if (TypeUtils.shouldBeReplaced(currParamTypeID, paramTypeID)) {
                ref.setTypeID(paramTypeID);
                return ref;
            }
        }
        let typeID = TypeInference.inferUnclearedType(paramType, arkMethod.getDeclaringArkClass());
        if (typeID !== null) {
            ref.setTypeID(typeID);
        }
        return ref;
    }
}
