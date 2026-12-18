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

import { VisitedSegment } from '../../utils/VisitedSegment';
import { Local } from '../base/Local';
import { ArkClass } from '../model/ArkClass';
import { ArkFile, Language } from '../model/ArkFile';
import { ArkMethod } from '../model/ArkMethod';
import { ArkNamespace } from '../model/ArkNamespace';
import {
    AliasTypeSignature,
    ClassSignature,
    FieldSignature,
    FileSignature,
    LocalSignature,
    MethodSignature,
    NamespaceSignature,
    Signature,
} from '../model/ArkSignature';
import { ArkExport, ExportInfo, ExportType, FromInfo } from '../model/ArkExport';
import { ArkField } from '../model/ArkField';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';
import path from 'path';
import { Sdk } from '../../Config';
import { ALL, DEFAULT, TEMP_EXPORT_ALL_PREFIX, TEMP_IMPORT_EMPTY_PREFIX, THIS_NAME } from './TSConst';
import { buildDefaultExportInfo } from '../model/builder/ArkExportBuilder';
import { ArkSignatureBuilder } from '../model/builder/ArkSignatureBuilder';
import {
    AliasType,
    AnnotationNamespaceType,
    ClassType,
    EnumValueType,
    FunctionType,
    LiteralType, resolveChild,
    Type,
    UnclearReferenceType,
    UnionType,
    UnknownType,
} from '../base/Type';
import { Scene } from '../../Scene';
import { ANONYMOUS_CLASS_PREFIX, DEFAULT_ARK_METHOD_NAME, GETTER_PREFIX, LEXICAL_ENV_NAME_PREFIX, TEMP_LOCAL_PREFIX } from './Const';
import { EMPTY_STRING } from './ValueUtil';
import { ArkBaseModel } from '../model/ArkBaseModel';
import { ArkAssignStmt } from '../base/Stmt';
import { ArkInstanceFieldRef, ClosureFieldRef } from '../base/Ref';
import { SdkUtils } from './SdkUtils';
import { TypeInference } from './TypeInference';
import { MethodParameter } from '../model/builder/ArkMethodBuilder';
import { Value } from '../base/Value';
import { Constant } from '../base/Constant';
import { Builtin } from './Builtin';
import { CALL_BACK, DEFAULT_SDK_NUMS, ETS_CODE_PATH, ETS_PATH, PATH_BE_OMITTED, PATH_DELIMITER, SCOPE_PREFIX } from './EtsConst';
import { ModuleUtils } from '../../utils/ModuleUtils';
import { SignatureCanonicalizerRegistry } from './SignatureCanonicalizerRegistry';
import { signatureEquals } from './SignatureCanonicalizer';

export class ModelUtils {
    public static implicitArkUIBuilderMethods: Set<ArkMethod> = new Set();
    public static popMethodSignatureCache = new Map<string, MethodSignature>();
    /** @internal */
    public static componentMethodSigCache = new Map<string, MethodSignature>();
    /** @internal Get the Registry singleton (dynamic: dispose 后重建的实例不可被静态字段缓存，否则推断期查空 registry)。 */
    private static get registry(): SignatureCanonicalizerRegistry {
        return SignatureCanonicalizerRegistry.getInstance();
    }

    /**
     * @internal 取或建组件方法 stub 签名（缓存入口；className 必须在组件白名单内——调用面 generateComponentCreationStmts / ArkIRTransformer 的
     * If/Repeat 分支，均为白名单组件名/常量）。
     */
    public static getOrCreateComponentMethodSig(className: string, methodName: string): MethodSignature {
        const key = `${className}.${methodName}`;
        let sig = this.componentMethodSigCache.get(key);
        if (sig === undefined) {
            sig = ArkSignatureBuilder.buildMethodSignatureFromClassNameAndMethodName(className, methodName);
            this.componentMethodSigCache.set(key, sig);
        }
        return sig;
    }

    /*
     * Set static field to be null, then all related objects could be freed by GC.
     * Static field implicitArkUIBuilderMethods is only used during method body building, the dispose method should be called after build all body.
     */
    public static dispose(): void {
        this.implicitArkUIBuilderMethods.clear();
        this.popMethodSignatureCache.clear();
        this.componentMethodSigCache.clear();
        Builtin.clear();
    }

    public static getMethodSignatureFromArkClass(arkClass: ArkClass, methodName: string): MethodSignature | null {
        for (const arkMethod of arkClass.getMethods()) {
            if (arkMethod.getName() === methodName) {
                return arkMethod.getSignature();
            }
        }
        return null;
    }

    /**
     *  search class within the file that contain the given method
     */
    public static getClassWithName(className: string, thisClass: ArkClass): ArkClass | null {
        if (thisClass.getName() === className) {
            return thisClass;
        }
        let classSearched = thisClass.getDeclaringArkNamespace()?.getClassWithName(className);
        if (!classSearched) {
            classSearched = thisClass.getDeclaringArkFile().getClassWithName(className);
        }
        return classSearched;
    }

    public static getClassInImportInfoWithName(className: string, arkFile: ArkFile): ArkClass | null {
        let arkExport = this.getArkExportInImportInfoWithName(className, arkFile);
        if (arkExport instanceof ArkClass) {
            return arkExport;
        }
        return null;
    }

    /** search type within the given file import infos */
    public static getArkExportInImportInfoWithName(name: string, arkFile: ArkFile): ArkExport | null {
        return arkFile.getImportInfoBy(name)?.getLazyExportInfo()?.getArkExport() ?? null;
    }

    public static getNamespaceWithName(namespaceName: string, thisClass: ArkClass): ArkNamespace | null {
        let thisNamespace: ArkNamespace | null | undefined = thisClass.getDeclaringArkNamespace();
        let namespaceSearched: ArkNamespace | null = null;
        while (!namespaceSearched && thisNamespace) {
            namespaceSearched = thisNamespace.getNamespaceWithName(namespaceName);
            thisNamespace = thisNamespace.getDeclaringArkNamespace();
        }
        if (!namespaceSearched) {
            namespaceSearched = thisClass.getDeclaringArkFile().getNamespaceWithName(namespaceName);
        }
        return namespaceSearched;
    }

    public static findSymbolInFileWithName(symbolName: string, arkClass: ArkClass, onlyType: boolean = false): ArkExport | null {
        // look up symbol from inner to outer
        let currNamespace: ArkNamespace | null | undefined = arkClass.getDeclaringArkNamespace();
        let result: ArkExport | null | undefined;
        while (currNamespace) {
            result =
                currNamespace.getClassWithName(symbolName) ??
                currNamespace.getDefaultClass()?.getDefaultArkMethod()?.getBody()?.getAliasTypeByName(symbolName) ??
                currNamespace.getDefaultClass()?.getDefaultArkMethod()?.getBody()?.getLocalsStorage()?.get(symbolName);
            if (!result && !onlyType) {
                result =
                    (currNamespace.getName() === symbolName ? currNamespace : null) ??
                    currNamespace.getNamespaceWithName(symbolName) ??
                    currNamespace.getDefaultClass().getMethodWithName(symbolName);
            }
            if (result) {
                return result;
            }
            currNamespace = currNamespace.getDeclaringArkNamespace();
        }
        const file = arkClass.getDeclaringArkFile();
        result =
            file.getClassWithName(symbolName) ??
            file.getDefaultClass().getDefaultArkMethod()?.getBody()?.getAliasTypeByName(symbolName) ??
            file.getDefaultClass()?.getDefaultArkMethod()?.getBody()?.getLocalsStorage().get(symbolName);
        if (!result && !onlyType) {
            result = file.getNamespaceWithName(symbolName) ?? file.getDefaultClass().getMethodWithName(symbolName);
        }
        return result || null;
    }

    public static getNamespaceInImportInfoWithName(namespaceName: string, arkFile: ArkFile): ArkNamespace | null {
        let arkExport = this.getArkExportInImportInfoWithName(namespaceName, arkFile);
        if (arkExport instanceof ArkNamespace) {
            return arkExport;
        }
        return null;
    }

    public static getStaticMethodWithName(methodName: string, thisClass: ArkClass): ArkMethod | null {
        const thisNamespace = thisClass.getDeclaringArkNamespace();
        if (thisNamespace) {
            const defaultClass = thisNamespace.getDefaultClass();
            if (defaultClass) {
                const method = defaultClass.getMethodWithName(methodName);
                if (method) {
                    return method;
                }
            }
        }
        return this.getStaticMethodInFileWithName(methodName, thisClass.getDeclaringArkFile());
    }

    public static isLanguageOverloadSupport(language: Language): boolean {
        if (language === Language.CXX) {
            return true;
        } else {
            return false;
        }
    }

    public static getStaticMethodInFileWithName(methodName: string, arkFile: ArkFile): ArkMethod | null {
        const method = arkFile.getDefaultClass().getMethodWithName(methodName);
        if (method) {
            return method;
        }
        return null;
    }

    public static getLocalInImportInfoWithName(localName: string, arkFile: ArkFile): Local | null {
        let arkExport = this.getArkExportInImportInfoWithName(localName, arkFile);
        if (arkExport instanceof Local) {
            return arkExport;
        }
        return null;
    }

    /**
     * @deprecated Use {@link ArkFile.getAllNamespacesUnderThisFile} instead.
     */
    public static getAllNamespacesInFile(arkFile: ArkFile): ArkNamespace[] {
        return arkFile.getAllNamespacesUnderThisFile();
    }

    /* get nested namespaces in a namespace */
    public static getAllNamespacesInNamespace(arkNamespace: ArkNamespace, allNamespaces: ArkNamespace[]): void {
        allNamespaces.push(...arkNamespace.getNamespaces());
        for (const nestedNamespace of arkNamespace.getNamespaces()) {
            this.getAllNamespacesInNamespace(nestedNamespace, allNamespaces);
        }
    }

    public static getAllClassesInFile(arkFile: ArkFile): ArkClass[] {
        const allClasses = arkFile.getClasses();
        arkFile.getAllNamespacesUnderThisFile().forEach(namespace => {
            allClasses.push(...namespace.getClasses());
        });
        return allClasses;
    }

    public static getAllMethodsInFile(arkFile: ArkFile): ArkMethod[] {
        const allMethods: ArkMethod[] = [];
        this.getAllClassesInFile(arkFile).forEach(cls => {
            cls.forEachMethod(method => {
                allMethods.push(method);
                return true;
            });
        });
        return allMethods;
    }

    public static isArkUIBuilderMethod(arkMethod: ArkMethod): boolean {
        let isArkUIBuilderMethod = arkMethod.hasBuilderDecorator() || this.implicitArkUIBuilderMethods.has(arkMethod);

        if (!isArkUIBuilderMethod && arkMethod.getName() === 'build' && arkMethod.getDeclaringArkClass().hasComponentDecorator() && !arkMethod.isStatic()) {
            const fileName = arkMethod.getDeclaringArkClass().getDeclaringArkFile().getName();
            if (fileName.endsWith('.ets')) {
                isArkUIBuilderMethod = true;
            }
        }
        return isArkUIBuilderMethod;
    }

    public static getArkClassInBuild(scene: Scene, classType: ClassType): ArkClass | null {
        const classSignature = classType.getClassSignature();
        const file = scene.getFile(classSignature.getDeclaringFileSigID());
        if (!file) {
            return null;
        }
        const namespaceSignature = classSignature.getDeclaringNamespaceSignature();
        if (namespaceSignature) {
            return file.getNamespace(namespaceSignature)?.getClass(classSignature) ?? null;
        }
        return file.getClass(classSignature);
    }

    public static getDefaultClass(arkClass: ArkClass): ArkClass | null {
        return arkClass.getDeclaringArkNamespace()?.getDefaultClass() ?? arkClass.getDeclaringArkFile().getDefaultClass();
    }

    public static getClass(method: ArkMethod, signature: ClassSignature): ArkClass | null {
        let cls: ArkClass | undefined | null = method.getDeclaringArkFile().getScene().getClass(signature);
        if (cls) {
            return cls;
        }
        let importInfo = method.getDeclaringArkFile().getImportInfoBy(signature.getClassName());
        let exportInfo = importInfo ? findExportInfo(importInfo) : null;
        let arkExport = exportInfo?.getArkExport();
        if (arkExport instanceof ArkClass) {
            return arkExport;
        }

        cls = method.getDeclaringArkClass().getDeclaringArkNamespace()?.getClassWithName(signature.getClassName());
        if (cls) {
            return cls;
        }

        for (const ns of method.getDeclaringArkFile().getAllNamespacesUnderThisFile()) {
            cls = ns.getClassWithName(signature.getClassName());
            if (cls) {
                return cls;
            }
        }

        return method.getDeclaringArkFile().getClassWithName(signature.getClassName());
    }

    public static findPropertyInNamespace(name: string, namespace: ArkNamespace): ArkExport | null | undefined {
        return (
            namespace.getDefaultClass()?.getDefaultArkMethod()?.getBody()?.getLocalsStorage()?.get(name) ??
            namespace.getDefaultClass()?.getMethodWithName(name) ??
            findArkExport(namespace.getExportInfoBy(name)) ??
            namespace.getClassWithName(name) ??
            namespace.getNamespaceWithName(name) ??
            namespace.getDefaultClass()?.getDefaultArkMethod()?.getBody()?.getAliasTypeByName(name)
        );
    }

    /**
     * Multi-entity variant of {@link findPropertyInNamespace}: after the primary
     * namespace misses, probe sibling entities of the same-name global symbol
     * (cross-file same-name namespaces, e.g. `Intl` declared across lib.es5 +
     * lib.es20XX.intl — later files' entities carry members declared there).
     * Covers each sibling's %dflt locals (declare const vars), inner classes, nested namespaces
     * and exports — members physically stay in their declaring entities. Order follows
     * registration order (= DFS file order).
     */
    public static findPropertyInNamespaces(name: string, namespace: ArkNamespace): ArkExport | null | undefined {
        const primary = this.findPropertyInNamespace(name, namespace);
        if (primary) {
            return primary;
        }
        for (const e of SdkUtils.getSdkGlobals(namespace.getName())) {
            if (e instanceof ArkNamespace && e !== namespace) {
                const property = this.findPropertyInNamespace(name, e);
                if (property) {
                    return property;
                }
            }
        }
        return null;
    }

    public static findPropertyInClass(name: string, arkClass: ArkClass): ArkExport | ArkField | null {
        let property: ArkExport | ArkField | null =
            arkClass.getMethodWithName(name) ??
            arkClass.getFieldWithName(name) ??
            arkClass.getStaticMethodWithName(name) ??
            arkClass.getStaticFieldWithName(name) ??
            arkClass.getMethodWithName(GETTER_PREFIX + name) ??
            arkClass.getStaticMethodWithName(GETTER_PREFIX + name);
        if (property) {
            return property;
        }
        if (arkClass.isDefaultArkClass()) {
            return findArkExport(arkClass.getDeclaringArkFile().getExportInfoBy(name));
        }
        for (const heritage of arkClass.getAllHeritageClasses()) {
            property = this.findPropertyInClass(name, heritage);
            if (property) {
                return property;
            }
        }
        const objectClass = SdkUtils.getSdkGlobal(Builtin.OBJECT);
        if (objectClass instanceof ArkClass && arkClass !== objectClass) {
            return this.findPropertyInClass(name, objectClass);
        }
        return null;
    }

    public static findDeclaredLocal(local: Local | string, arkMethod: ArkMethod, times: number = 0): Local | null {
        const name: string = typeof local === 'string' ? local : local.getName();
        if (name === THIS_NAME || name.startsWith(TEMP_LOCAL_PREFIX)) {
            return null;
        }
        const parameters = arkMethod.getParameters();
        for (let i = 0; i < parameters.length; i++) {
            if (parameters[i].getName() === name) {
                return new Local(parameters[i].getName(), parameters[i].getTypeID());
            }
        }
        if (times > 0) {
            const declaredLocal = arkMethod.getBody()?.getLocalsStorage().get(name);
            if (
                declaredLocal &&
                declaredLocal.getDeclaringStmt() instanceof ArkAssignStmt &&
                !((declaredLocal.getDeclaringStmt() as ArkAssignStmt).getRightOp() instanceof ClosureFieldRef)
            ) {
                return declaredLocal;
            }
        }
        let parentName = arkMethod.getName();
        if (parentName === DEFAULT_ARK_METHOD_NAME) {
            return null;
        }
        let invokeMethod: ArkMethod | null | undefined = arkMethod.getOuterMethod();
        if (!invokeMethod) {
            const symbol = this.findSymbolInFileWithName(name, arkMethod.getDeclaringArkClass(), true);
            return symbol instanceof Local ? symbol : null;
        }
        if (invokeMethod) {
            return this.findDeclaredLocal(name, invokeMethod, ++times);
        }
        return null;
    }

    /**
     * @internal Same walk as {@link findDeclaredLocal} for callers that only read the resolved
     * TypeID: matches `findDeclaredLocal(...)?.getTypeID()` exactly (undefined when not found) but
     * neither wraps the name into a throwaway Local nor allocates a parameter Local on hits.
     */
    public static findDeclaredLocalTypeID(name: string, arkMethod: ArkMethod, times: number = 0): number | undefined {
        if (name === THIS_NAME || name.startsWith(TEMP_LOCAL_PREFIX)) {
            return undefined;
        }
        const parameters = arkMethod.getParameters();
        for (let i = 0; i < parameters.length; i++) {
            if (parameters[i].getName() === name) {
                return parameters[i].getTypeID();
            }
        }
        if (times > 0) {
            const declaredLocal = arkMethod.getBody()?.getLocalsStorage().get(name);
            if (
                declaredLocal &&
                declaredLocal.getDeclaringStmt() instanceof ArkAssignStmt &&
                !((declaredLocal.getDeclaringStmt() as ArkAssignStmt).getRightOp() instanceof ClosureFieldRef)
            ) {
                return declaredLocal.getTypeID();
            }
        }
        let parentName = arkMethod.getName();
        if (parentName === DEFAULT_ARK_METHOD_NAME) {
            return undefined;
        }
        let invokeMethod: ArkMethod | null | undefined = arkMethod.getOuterMethod();
        if (!invokeMethod) {
            const symbol = this.findSymbolInFileWithName(name, arkMethod.getDeclaringArkClass(), true);
            return symbol instanceof Local ? symbol.getTypeID() : undefined;
        }
        return this.findDeclaredLocalTypeID(name, invokeMethod, times + 1);
    }

    /** @deprecated Use {@link findDeclaredLocalTypeID}; retained for downstream API compatibility. */
    public static findDeclaredLocalType(name: string, arkMethod: ArkMethod, times: number = 0): Type | undefined {
        const typeID = this.findDeclaredLocalTypeID(name, arkMethod, times);
        return typeID === undefined ? undefined : resolveChild(typeID);
    }

    /**
     * Find a class declared inside a method body by its bare source name, walking the
     * outer-method chain (so classes captured from enclosing functions resolve too).
     * The class model lives at file/namespace top level under the composed name
     * (`Local$Outer-m`); this lookup goes through the bare-name → ClassSigID bindings
     * registered at build time, giving deterministic scope-chain resolution.
     * @param className - the bare source name of the local class
     * @param arkMethod - the method where the reference occurs
     * @returns The local ArkClass, or null if not declared in any enclosing method.
     */
    public static findLocalClassInMethodChain(className: string, arkMethod: ArkMethod): ArkClass | null {
        let method: ArkMethod | null | undefined = arkMethod;
        while (method) {
            const sigID = method.getLocalClassSigID(className);
            if (sigID !== undefined) {
                const cls = SignatureCanonicalizerRegistry.getInstance().getClassById(sigID);
                if (cls) {
                    return cls;
                }
            }
            method = method.getOuterMethod();
        }
        return null;
    }

    public static findArkModel(baseName: string, arkClass: ArkClass): ArkExport | ArkField | null {
        let arkModel: ArkExport | ArkField | null =
            arkClass.getMethodWithName(baseName) ??
            arkClass.getStaticMethodWithName(baseName) ??
            arkClass.getFieldWithName(baseName) ??
            arkClass.getStaticFieldWithName(baseName);
        if (arkModel) {
            return arkModel;
        }
        arkModel =
            ModelUtils.getDefaultClass(arkClass)?.getDefaultArkMethod()?.getBody()?.getLocalsStorage()?.get(baseName) ??
            ModelUtils.getClassWithName(baseName, arkClass) ??
            ModelUtils.getNamespaceWithName(baseName, arkClass) ??
            ModelUtils.getDefaultClass(arkClass)?.getMethodWithName(baseName) ??
            ModelUtils.getDefaultClass(arkClass)?.getDefaultArkMethod()?.getBody()?.getAliasTypeByName(baseName) ??
            ModelUtils.getArkExportInImportInfoWithName(baseName, arkClass.getDeclaringArkFile());
        if (!arkModel && !arkClass.getDeclaringArkFile().getImportInfoBy(baseName)) {
            arkModel = SdkUtils.getSdkGlobal(baseName);
        }
        return arkModel;
    }

    public static findGlobalRef(refName: string, method: ArkMethod): ArkExport | null {
        return (
            this.findDeclaredLocal(refName, method, 1) ??
            this.getArkExportInImportInfoWithName(refName, method.getDeclaringArkFile()) ??
            SdkUtils.getSdkGlobal(refName)
        );
    }

    public static findArkModelByRefName(refName: string, arkClass: ArkClass): ArkExport | ArkField | null {
        const singleNames = refName.split('.');
        let model = null;
        for (let i = 0; i < singleNames.length; i++) {
            if (model instanceof Local || model instanceof ArkField) {
                const type = model.getType();
                if (type instanceof ClassType) {
                    model = this.registry.getClassBySig(type.getClassSignature());
                } else if (type instanceof AnnotationNamespaceType) {
                    model = this.registry.getNamespaceBySig(type.getNamespaceSignature());
                }
            }
            const name = singleNames[i].replace(/<(\w+)>/, EMPTY_STRING);
            if (i === 0) {
                model = this.findArkModel(name, arkClass);
            } else if (model instanceof ArkClass) {
                model = this.findPropertyInClass(name, model);
            } else if (model instanceof ArkNamespace) {
                // 多实体探测：跨文件同名 ns（Intl 系）成员可见性
                model = this.findPropertyInNamespaces(name, model);
            }
            if (!model) {
                return null;
            }
        }
        return model;
    }

    public static findArkModelBySignature(signature: Signature, scene: Scene): ArkExport | ArkField | null {
        if (signature instanceof ClassSignature) {
            return scene.getClass(signature);
        } else if (signature instanceof NamespaceSignature) {
            return scene.getNamespace(signature);
        } else if (signature instanceof MethodSignature) {
            return scene.getMethod(signature);
        } else if (signature instanceof FieldSignature) {
            const declare = this.findArkModelBySignature(signature.getDeclaringSignature(), scene);
            if (declare instanceof ArkClass) {
                return this.findPropertyInClass(signature.getFieldName(), declare);
            } else if (declare instanceof ArkNamespace) {
                return this.findPropertyInNamespaces(signature.getFieldName(), declare) || null;
            }
            return null;
        } else if (signature instanceof LocalSignature) {
            const declare = scene.getMethod(signature.getDeclaringMethodSignature());
            return declare?.getBody()?.getLocalsStorage().get(signature.getName()) ?? declare?.getBody()?.getAliasTypeByName(signature.getName()) ?? null;
        } else if (signature instanceof AliasTypeSignature) {
            const declare = scene.getMethod(signature.getDeclaringMethodSignature());
            return declare?.getBody()?.getAliasTypeByName(signature.getName()) ?? null;
        }
        return null;
    }

    /**
     * Finds the initial value that a given value was assigned from by tracing through assignments.
     * The method recursively traces the value to handle chained assignments.
     * Has a maximum recursion depth of 10 to prevent infinite loops.
     */
    public static findRefInitValue(value: Value, scene: Scene, times: number = 0): Value {
        if (times > 10) {
            return value;
        }
        let initValue;
        if (value instanceof Local) {
            // Try to trace the value assignment
            const declaringStmt = value.getDeclaringStmt();
            if (declaringStmt instanceof ArkAssignStmt) {
                initValue = this.findRefInitValue(declaringStmt.getRightOp(), scene, times + 1);
            }
        } else if (value instanceof ArkInstanceFieldRef) {
            // Try to trace the field ref
            const field = ModelUtils.findArkModelBySignature(value.getFieldSignature(), scene);
            if (field instanceof ArkField) {
                const stmts = field.getInitializer();
                const lastStmt = stmts[stmts.length - 1];
                if (lastStmt instanceof ArkAssignStmt) {
                    initValue = this.findRefInitValue(lastStmt.getRightOp(), scene, times + 1);
                }
            }
        }
        return initValue ?? value;
    }

    public static parseArkBaseModel2TypeID(arkBaseModel: ArkBaseModel): number | null {
        if (arkBaseModel instanceof ArkClass) {
            return ClassType.getOrCreate(arkBaseModel.getSignature(), arkBaseModel.getGenericsTypeIDs());
        } else if (arkBaseModel instanceof ArkNamespace) {
            return AnnotationNamespaceType.getOrCreate(arkBaseModel.getSignature());
        } else if (arkBaseModel instanceof ArkMethod) {
            return arkBaseModel.getSignature().getFunctionTypeID();
        } else if (arkBaseModel instanceof ArkField) {
            const baseModelTypeID = arkBaseModel.getTypeID();
            if (baseModelTypeID === UnknownType.getInstanceID() || resolveChild(baseModelTypeID) instanceof UnclearReferenceType) {
                return null;
            }
            return baseModelTypeID;
        }
        return null;
    }

    /** @deprecated Use {@link parseArkBaseModel2TypeID}; retained for downstream API compatibility. */
    public static parseArkBaseModel2Type(arkBaseModel: ArkBaseModel): Type | null {
        const typeID = this.parseArkBaseModel2TypeID(arkBaseModel);
        return typeID === null ? null : resolveChild(typeID);
    }

    public static isMatched(parameters: MethodParameter[], args: Value[], scene: Scene, isArrowFunc: boolean = false): boolean {
        for (let i = 0; i < parameters.length; i++) {
            if (!args[i]) {
                return isArrowFunc ? true : parameters[i].isOptional();
            }
            const paramType = parameters[i].getType();
            const isMatched = ModelUtils.matchParam(paramType, args[i], scene);
            if (!isMatched) {
                return false;
            } else if (paramType instanceof EnumValueType || paramType instanceof LiteralType) {
                return true;
            }
        }
        return true;
    }

    private static matchParam(paramType: Type, argument: Value, scene: Scene): boolean {
        const arg = ModelUtils.parseArg(argument, paramType);
        let argType = arg.getType();
        if (paramType instanceof AliasType && !(argType instanceof AliasType)) {
            paramType = TypeInference.replaceAliasType(paramType);
        } else if (!(paramType instanceof AliasType) && argType instanceof AliasType) {
            argType = TypeInference.replaceAliasType(argType);
        }

        if (paramType instanceof UnionType) {
            return !!paramType.getTypes().find(p => this.matchParam(p, arg, scene));
        } else if (argType instanceof FunctionType && paramType instanceof FunctionType) {
            if (argType.getMethodSignature().getParamLength() > paramType.getMethodSignature().getParamLength()) {
                return false;
            }
            const parameters = paramType.getMethodSignature().getMethodSubSignature().getParameters();
            const args = argType
                .getMethodSignature()
                .getMethodSubSignature()
                .getParameters()
                .filter(p => !p.getName().startsWith(LEXICAL_ENV_NAME_PREFIX));
            return ModelUtils.isMatched(parameters, args, scene, true);
        }
        return ModelUtils.matchType(paramType, argType, arg, scene);
    }

    public static matchType(paramType: Type, argType: Type, arg: Value, scene: Scene): boolean {
        if (paramType instanceof LiteralType) {
            const argStr = arg instanceof Constant ? arg.getValue() : argType.toString();
            return argStr.replace(/[\"|\']/g, '') === paramType.toString().replace(/[\"|\']/g, '');
        } else if (paramType instanceof ClassType && argType instanceof EnumValueType) {
            // Value-semantic identity comparison (hash fast reject + equals verdict).
            return signatureEquals(paramType.getClassSignature(), argType.getFieldSignature().getDeclaringSignature());
        } else if (paramType instanceof EnumValueType) {
            if (argType instanceof EnumValueType) {
                return signatureEquals(paramType.getFieldSignature(), argType.getFieldSignature());
            } else if (argType.constructor === paramType.getConstant()?.getType().constructor && arg instanceof Constant) {
                return paramType.getConstant()?.getValue() === arg.getValue();
            }
        } else if (paramType instanceof ClassType && paramType.getClassSignature().getClassName().startsWith(ANONYMOUS_CLASS_PREFIX)) {
            if (argType instanceof ClassType) {
                const className = argType.getClassSignature().getClassName();
                return className === Builtin.OBJECT || className.startsWith(ANONYMOUS_CLASS_PREFIX);
            }
            return false;
        } else if (paramType instanceof ClassType && argType instanceof ClassType) {
            return ModelUtils.classTypeMatch(paramType, argType, scene);
        } else if (paramType instanceof ClassType && paramType.getClassSignature().getClassName().includes(CALL_BACK)) {
            return argType instanceof FunctionType;
        }
        return argType.constructor === paramType.constructor;
    }

    private static classTypeMatch(paramType: ClassType, argType: ClassType, scene: Scene): boolean {
        const paramClass = scene.getClass(paramType.getClassSignature());
        const argClass = scene.getClass(argType.getClassSignature());
        if (!paramClass || !argClass) {
            return false;
        }
        if (paramClass === argClass) {
            return true;
        }
        const mustFields = paramClass.getFields().filter(f => !f.isStatic() && !f.getQuestionToken());
        const noMatchedField = mustFields.find(f => !argClass.getFieldWithName(f.getName()));
        if (noMatchedField) {
            return false;
        }
        const mustMethods: ArkMethod[] = [];
        paramClass.forEachMethod(f => {
            if (!f.isStatic() && !f.getQuestionToken()) {
                mustMethods.push(f);
            }
            return true;
        });
        const noMatchedMethod = mustMethods.find(f => !argClass.getMethodWithName(f.getName()));
        if (noMatchedMethod) {
            return false;
        }
        if (mustFields.length === 0 && mustMethods.length === 0) {
            const excessField = argClass.getFields().find(f => !paramClass.getFieldWithName(f.getName()));
            if (excessField) {
                return false;
            }
            let excessMethod: ArkMethod | undefined;
            argClass.forEachMethod(f => {
                if (!paramClass.getMethodWithName(f.getName())) {
                    excessMethod = f;
                    return false;
                }
                return true;
            });
            if (excessMethod) {
                return false;
            }
        }
        return true;
    }

    private static parseArg(arg: Value, paramType: Type): Value {
        if ((paramType instanceof EnumValueType || paramType instanceof LiteralType) && arg instanceof Local) {
            const stmt = arg.getDeclaringStmt();
            const argType = arg.getType();
            if (argType instanceof EnumValueType && argType.getConstant()) {
                arg = argType.getConstant()!;
            } else if (stmt instanceof ArkAssignStmt && stmt.getRightOp() instanceof Constant) {
                arg = stmt.getRightOp();
            }
        }
        return arg;
    }
}

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ModelUtils');

/**
 * find arkFile by from info
 * export xx from '../xx'
 * import xx from '@ohos/xx'
 * import xx from '@ohos.xx'
 * @param im importInfo or exportInfo
 */
/**
 * Resolutions of a from-info's target file, memoized by the from-info object. Hits live here, misses
 * in {@link unresolvedArkFile} - each miss carrying the table state it was decided under.
 */
const resolvedArkFile = new WeakMap<FromInfo, ArkFile>();

/**
 * Monotonic sum of the registration tables this resolution reads: registered file signatures, the SDK
 * global map, the module map and the SDK import map. A miss is stored with the sum it saw and
 * re-resolved once the sum changes, so a "no file" answer given before a later registration - the
 * window the resolution contract cares about - answers again afterwards. Every part only grows, so
 * equal sums mean equal parts and a change in one of them cannot hide behind another.
 */
function resolutionTableState(): number {
    const registry = SignatureCanonicalizerRegistry.getInstance();
    return registry.fileSigCanonicalizer.size() + registry.sdkGlobalMap.size + ModuleUtils.MODULES.size + SdkUtils.getSdkImportMapSize();
}

/** From-infos whose resolution found no file, with the {@link resolutionTableState} they saw. */
const unresolvedArkFile = new WeakMap<FromInfo, number>();

export function getArkFile(im: FromInfo): ArkFile | null {
    const memoized = resolvedArkFile.get(im);
    if (memoized !== undefined) {
        return memoized;
    }
    const missedAt = unresolvedArkFile.get(im);
    if (missedAt !== undefined && missedAt === resolutionTableState()) {
        return null;
    }
    const tableState = resolutionTableState();
    const resolved = resolveArkFile(im);
    if (resolved !== null) {
        resolvedArkFile.set(im, resolved);
    } else {
        unresolvedArkFile.set(im, tableState);
    }
    return resolved;
}

const RELATIVE_PATH_PATTERN = /^\.\.?\/|^\.$/;

function resolveArkFile(im: FromInfo): ArkFile | null {
    // TODO: 这个方法的性能很差，需要结合id化后的架构进行重构。
    const from = im.getFrom();
    if (!from) {
        return null;
    }
    if (RELATIVE_PATH_PATTERN.test(from)) {
        //relative path
        return getArkFileFromScene(im, path.resolve(path.dirname(im.getDeclaringArkFile().getFilePath()), from));
    } else if (from.startsWith(ETS_CODE_PATH)) {
        //relative path
        const curPath = im.getDeclaringArkFile().getFilePath();
        return getArkFileFromScene(im, path.resolve(curPath.substring(0, curPath.lastIndexOf(path.sep + ETS_PATH + path.sep)), from));
    } else {
        //module path or sdk path
        const arkFile = getArkFileFromOtherModule(im) ?? SdkUtils.getImportSdkFile(from);
        if (arkFile) {
            return arkFile;
        }
    }
    // ohos common module
    const scene = im.getDeclaringArkFile().getScene();
    const module = SdkUtils.getSdkGlobal(from);
    if (module instanceof ArkNamespace) {
        return module.getDeclaringArkFile();
    }
    // custom sdk
    const sdkMap = scene.getProjectSdkMap();
    const skip = sdkMap.size > DEFAULT_SDK_NUMS ? DEFAULT_SDK_NUMS : sdkMap.size - 1;
    let seen = 0;
    for (const sdk of sdkMap.values()) {
        if (seen++ < skip) {
            continue;
        }
        const arkFile = getArkFileFormSDK(sdk, from, scene);
        if (arkFile) {
            return arkFile;
        }
    }
    return null;
}

/**
 * find from info's export
 * @param fromInfo importInfo or exportInfo
 * @param visited
 */
export function findExportInfo(fromInfo: FromInfo, visited?: VisitedSegment<ArkFile>): ExportInfo | null {
    if (visited !== undefined) {
        return findExportInfoVisited(fromInfo, visited);
    }
    const prevBase = fileVisitedSeg.enter();
    fileVisitedSeg.add(fromInfo.getDeclaringArkFile() as ArkFile);
    try {
        return findExportInfoVisited(fromInfo, fileVisitedSeg);
    } finally {
        fileVisitedSeg.leave(prevBase);
    }
}

function findExportInfoVisited(fromInfo: FromInfo, visited: VisitedSegment<ArkFile>): ExportInfo | null {
    let file = getArkFile(fromInfo);
    if (!file) {
        if (Logger.isWarnEnabled(logger)) {
            logger.warn(`${fromInfo.getOriginName()} ${fromInfo.getFrom()} file not found: ${fromInfo.getDeclaringArkFile()?.getFileSignature()?.toString()}`);
        }
        return null;
    }
    if (fromInfo.getOriginName() === ALL) {
        const exportInfo = buildDefaultExportInfo(fromInfo, file);
        file.addExportInfo(exportInfo, ALL);
        return exportInfo;
    }

    let exportInfo = findExportInfoInfile(fromInfo, file, visited) || null;
    if (exportInfo === null) {
        return null;
    }
    if (!exportInfo.getArkExport()) {
        const arkExport = findArkExport(exportInfo, visited);
        if (arkExport) {
            exportInfo.setArkExport(arkExport);
            exportInfo.setExportClauseType(arkExport.getExportType());
        } else if (file.getScene().getBuildStage() > 5) {
            exportInfo.setArkExport(arkExport);
        }
    }
    return exportInfo;
}

export function findArkExport(exportInfo: ExportInfo | undefined, visited?: VisitedSegment<ArkFile>): ArkExport | null {
    if (visited !== undefined && !visited.isEmpty()) {
        return findArkExportVisited(exportInfo, visited);
    }
    if (!exportInfo) {
        return null;
    }
    const prevBase = fileVisitedSeg.enter();
    fileVisitedSeg.add(exportInfo.getDeclaringArkFile() as ArkFile);
    try {
        return findArkExportVisited(exportInfo, fileVisitedSeg);
    } finally {
        fileVisitedSeg.leave(prevBase);
    }
}

function findArkExportVisited(exportInfo: ExportInfo | undefined, visited: VisitedSegment<ArkFile>): ArkExport | null {
    if (!exportInfo) {
        return null;
    }
    let arkExport = exportInfo.getArkExport();
    if (arkExport || arkExport === null) {
        return arkExport;
    }
    const declaringFile = exportInfo.getDeclaringArkFile();
    if (!exportInfo.getFrom()) {
        const name = exportInfo.getOriginName();
        const defaultClass = exportInfo.getDeclaringArkNamespace()?.getDefaultClass() ?? declaringFile.getDefaultClass();
        if (exportInfo.getExportClauseType() === ExportType.LOCAL) {
            arkExport = defaultClass.getDefaultArkMethod()?.getBody()?.getExportLocalByName(name);
        } else if (exportInfo.getExportClauseType() === ExportType.TYPE) {
            arkExport = defaultClass.getDefaultArkMethod()?.getBody()?.getAliasTypeByName(name);
        } else {
            arkExport = findArkExportInFile(name, declaringFile, visited);
        }
    } else if (exportInfo.getExportClauseType() === ExportType.UNKNOWN) {
        const result = findExportInfo(exportInfo, visited);
        if (result) {
            arkExport = result.getArkExport() || null;
        }
    }
    if (arkExport) {
        exportInfo.setArkExport(arkExport);
    } else {
        if (Logger.isWarnEnabled(logger)) {
            const file = exportInfo.getDeclaringArkFile().getFileSignature().toString();
            logger.warn(`${exportInfo.getExportClauseName()} get arkExport fail from ${exportInfo.getFrom()} at ${file}`);
        }
    }
    return arkExport || null;
}

export function findArkExportInFile(name: string, declaringArkFile: ArkFile, visited?: VisitedSegment<ArkFile>): ArkExport | null {
    if (visited !== undefined) {
        return findArkExportInFileVisited(name, declaringArkFile, visited);
    }
    const prevBase = fileVisitedSeg.enter();
    fileVisitedSeg.add(declaringArkFile);
    try {
        return findArkExportInFileVisited(name, declaringArkFile, fileVisitedSeg);
    } finally {
        fileVisitedSeg.leave(prevBase);
    }
}

function findArkExportInFileVisited(name: string, declaringArkFile: ArkFile, visited: VisitedSegment<ArkFile>): ArkExport | null {
    let arkExport: ArkExport | undefined | null =
        declaringArkFile.getNamespaceWithName(name) ??
        declaringArkFile.getDefaultClass().getDefaultArkMethod()?.getBody()?.getAliasTypeByName(name) ??
        declaringArkFile.getClassWithName(name) ??
        declaringArkFile.getDefaultClass().getMethodWithName(name) ??
        declaringArkFile.getDefaultClass().getDefaultArkMethod()?.getBody()?.getExportLocalByName(name);

    if (!arkExport) {
        const importInfo = declaringArkFile.getImportInfoBy(name);
        if (importInfo) {
            const result = findExportInfo(importInfo, visited);
            if (result) {
                arkExport = result.getArkExport();
            }
        }
    }
    return arkExport || null;
}

/**
 * Scene-lifetime memo of resolved target files, keyed by declaring project dir + origin path.
 *
 * The resolution is a pure function of those two inputs within a scene: the file table is fixed
 * once the shells exist (project files and SDK files are registered before signature loading), so
 * the memo caches misses as well as hits - a specifier that names no file names none for the rest
 * of the build. Keyed by scene so a disposed scene's entries die with it.
 */
const resolvedSceneFiles = new WeakMap<object, Map<string, ArkFile | null>>();

const fileVisitedSeg = new VisitedSegment<ArkFile>();

function sceneFileMemo(scene: object, store: WeakMap<object, Map<string, ArkFile | null>> = resolvedSceneFiles): Map<string, ArkFile | null> {
    let memo = store.get(scene);
    if (memo === undefined) {
        memo = new Map<string, ArkFile | null>();
        store.set(scene, memo);
    }
    return memo;
}

function getArkFileFromScene(im: FromInfo, originPath: string): ArkFile | null {
    const declaringFile = im.getDeclaringArkFile();
    const scene = declaringFile.getScene();
    const memo = sceneFileMemo(scene);
    const key = declaringFile.getProjectDir() + '\u0000' + originPath;
    if (memo.has(key)) {
        return memo.get(key) ?? null;
    }
    const realPath = ModuleUtils.getFileRealPath(originPath);
    const fileName = path.relative(declaringFile.getProjectDir(), realPath);
    const fromSignature = new FileSignature(declaringFile.getProjectName(), fileName);
    const file = scene.getFile(fromSignature) ?? null;
    memo.set(key, file);
    return file;
}

/** Same scene-lifetime memo, for the custom-SDK lookup: its inputs are (sdk, from) and nothing else. */
const resolvedSdkFiles = new WeakMap<object, Map<string, ArkFile | null>>();

function getArkFileFormSDK(sdk: Sdk, from: string, scene: Scene): ArkFile | null {
    const memo = sceneFileMemo(scene, resolvedSdkFiles);
    const key = sdk.name + '\u0000' + sdk.path + '\u0000' + from;
    if (memo.has(key)) {
        return memo.get(key) ?? null;
    }
    const realPath = ModuleUtils.getFileRealPath(path.resolve(sdk.path, from));
    let file: ArkFile | null = null;
    if (realPath) {
        const fromSignature = new FileSignature(sdk.name, path.relative(sdk.path, realPath));
        file = scene.getFile(fromSignature) ?? null;
    }
    memo.set(key, file);
    return file;
}

export function findExportInfoInfile(fromInfo: FromInfo, file: ArkFile, visited?: VisitedSegment<ArkFile>): ExportInfo | undefined {
    if (visited !== undefined) {
        return findExportInfoInfileVisited(fromInfo, file, visited);
    }
    const prevBase = fileVisitedSeg.enter();
    fileVisitedSeg.add(fromInfo.getDeclaringArkFile() as ArkFile);
    try {
        return findExportInfoInfileVisited(fromInfo, file, fileVisitedSeg);
    } finally {
        fileVisitedSeg.leave(prevBase);
    }
}

function expandExportStar(file: ArkFile, visited: VisitedSegment<ArkFile>): void {
    if (visited.has(file)) {
        return;
    }
    visited.add(file);
    const allExports = file.getExportInfos();
    for (let i = 0; i < allExports.length; i++) {
        if (allExports[i].getExportClauseName().startsWith(TEMP_EXPORT_ALL_PREFIX)) {
            findExportInfo(allExports[i], visited);
            file.removeExportInfo(allExports[i]);
        }
    }
}

function expandTempExportAll(fromInfo: ExportInfo, file: ArkFile): void {
    const declaringArkFile = fromInfo.getDeclaringArkFile();
    const expandableExports = file.getExportInfos();
    for (let i = 0; i < expandableExports.length; i++) {
        const exportInfo = expandableExports[i];
        if (exportInfo.isDefault() || exportInfo.getExportClauseName().startsWith(TEMP_EXPORT_ALL_PREFIX)) {
            continue;
        }
        const existing = declaringArkFile.getExportInfoBy(exportInfo.getExportClauseName());
        if (!existing || existing.getFrom()) {
            declaringArkFile.addExportInfo(exportInfo);
        }
    }
    declaringArkFile.removeExportInfo(fromInfo);
}

function findDefaultExport(file: ArkFile): ExportInfo | undefined {
    const exportInfo = file.getExportInfos().find(candidate => candidate.isDefault());
    if (exportInfo !== undefined) {
        file.addExportInfo(exportInfo, DEFAULT);
    }
    return exportInfo;
}

function findExportInfoInfileVisited(fromInfo: FromInfo, file: ArkFile, visited: VisitedSegment<ArkFile>): ExportInfo | undefined {
    expandExportStar(file, visited);
    if (fromInfo.getOriginName().startsWith(TEMP_EXPORT_ALL_PREFIX) && fromInfo instanceof ExportInfo) {
        expandTempExportAll(fromInfo, file);
        return undefined;
    }
    const exportName = fromInfo.isDefault() ? DEFAULT : fromInfo.getOriginName();
    let exportInfo = file.getExportInfoBy(exportName);
    if (exportInfo) {
        const targetFile = exportInfo.getFrom() ? getArkFile(exportInfo) : null;
        return visited.has(targetFile) ? undefined : exportInfo;
    }
    if (exportName === DEFAULT) {
        exportInfo = findDefaultExport(file);
        if (exportInfo) {
            return exportInfo;
        }
    }
    if (fromInfo.getOriginName() === ALL || fromInfo.getOriginName().startsWith(TEMP_IMPORT_EMPTY_PREFIX)) {
        const allExportInfo = buildDefaultExportInfo(fromInfo, file);
        file.addExportInfo(allExportInfo, ALL);
        return allExportInfo;
    }
    if (/\.d\.e?ts$/.test(file.getName())) {
        return buildDefaultExportInfo(fromInfo, file, exportName === DEFAULT ? undefined : findArkExportInFile(fromInfo.getOriginName(), file, visited));
    }
    return exportInfo;
}

function getArkFileFromOtherModule(fromInfo: FromInfo): ArkFile | null {
    const from = fromInfo.getFrom();
    if (!from || ModuleUtils.MODULES.size === 0) {
        return null;
    }
    const declaringFile = fromInfo.getDeclaringArkFile();
    const memo = sceneFileMemo(declaringFile.getScene());
    const key = declaringFile.getProjectDir() + '\u0000' + from;
    if (memo.has(key)) {
        return memo.get(key) ?? null;
    }
    //find file by given from like '@ohos/module/src/xxx' 'module/src/xxx'
    const firstDelimiter = from.indexOf(PATH_DELIMITER);
    let candidate: string;
    if (from.startsWith(SCOPE_PREFIX) && firstDelimiter >= 0) {
        const secondDelimiter = from.indexOf(PATH_DELIMITER, firstDelimiter + 1);
        candidate = secondDelimiter < 0 ? from : from.substring(0, secondDelimiter);
    } else {
        candidate = firstDelimiter < 0 ? from : from.substring(0, firstDelimiter);
    }
    const modulePath = ModuleUtils.MODULES.get(candidate);
    if (!modulePath) {
        return null;
    }
    const suffix = from.substring(candidate.length + 1).trim();
    const middle = suffix.startsWith(ETS_CODE_PATH) ? PATH_BE_OMITTED : '';
    const filePath = suffix.length > 1 ? path.join(modulePath.path, middle, suffix) : modulePath.main;
    const file = getArkFileFromScene(fromInfo, filePath);
    memo.set(key, file);
    return file;
}
