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

import { ArkFile } from '../model/ArkFile';
import { ArkExport, ExportInfo } from '../model/ArkExport';
import {
    addSystemComponent, BUILDIN_SYSTEM_COMPONENT,
    COMMON_METHOD,
    COMPONENT_ATTRIBUTE,
    COMPONENT_POP_FUNCTION, DEFAULT_COMPONENTS,
    SCOPE_PREFIX,
} from './EtsConst';
import { GLOBAL_THIS_NAME, THIS_NAME } from './TSConst';
import { DEFAULT_ARK_METHOD_NAME, TEMP_LOCAL_PREFIX } from './Const';
import { ArkClass, ClassCategory } from '../model/ArkClass';
import { LocalSignature, MethodSignature, MethodSubSignature } from '../model/ArkSignature';
import { Local } from '../base/Local';
import { ArkMethod } from '../model/ArkMethod';
import path from 'path';
import { ClassType, VoidType } from '../base/Type';
import { AbstractFieldRef } from '../base/Ref';
import { ArkNamespace } from '../model/ArkNamespace';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';
import { Sdk } from '../../Config';
import ts from 'ohos-typescript';
import fs from 'fs';
import { Scene } from '../../Scene';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'SdkUtils');

const DEFAULT_ES_VERSION = 'ES2021';

export class SdkUtils {
    private static esVersion: string = DEFAULT_ES_VERSION;
    private static esVersionMap: Map<string, string> = new Map<string, string>([
        ['ES2017', 'lib.es2020.d.ts'],
        ['ES2021', 'lib.es2021.d.ts'],
    ]);

    private static sdkImportMap: Map<string, ArkFile> = new Map<string, ArkFile>();
    public static BUILT_IN_NAME = 'built-in';
    private static BUILT_IN_PATHS = [
        'lib/node_modules/ohos-typescript/lib',
        'node_modules/ohos-typescript/lib',
    ];

    public static setEsVersion(buildProfile: any): void {
        const products = buildProfile?.app?.products;
        let version;
        if (Array.isArray(products)) {
            const defaultProduct = products.find(p => p?.name === 'default');
            const accessChain = 'buildOption.arkOptions.tscConfig.targetESVersion';
            if (defaultProduct) {
                version = accessChain.split('.').reduce((acc, key) => acc?.[key], defaultProduct);
            }
            // Fall back to the first product with a targetESVersion
            if (!version) {
                version = products.find(product => accessChain.split('.').reduce((acc, key) => acc?.[key], product));
            }
        }
        if (!version) {
            version = DEFAULT_ES_VERSION;
        }
        if (this.esVersionMap.has(version)) {
            this.esVersion = version;
        }
    }

    public static getBuiltInSdk(): Sdk {
        let builtInPath;
        try {
            // If arkanalyzer is used as dependency by other project, the base directory should be the module path.
            const moduleRoot = path.dirname(path.dirname(require.resolve('arkanalyzer')));
            const candidatePaths = this.BUILT_IN_PATHS.map(item => path.join(moduleRoot, item));
            builtInPath = candidatePaths.find(item => fs.existsSync(item)) ?? candidatePaths[0];
            logger.debug(`arkanalyzer is used as dependency, so using builtin sdk file in ${builtInPath}.`);
        } catch {
            const candidatePaths = this.BUILT_IN_PATHS.map(item => path.resolve(item));
            builtInPath = candidatePaths.find(item => fs.existsSync(item)) ?? candidatePaths[0];
            logger.debug(`use builtin sdk file in ${builtInPath}.`);
        }
        return {
            moduleName: '',
            name: this.BUILT_IN_NAME,
            path: builtInPath,
        };
    }

    public static fetchBuiltInFiles(builtInPath: string): string[] {
        const filePath = path.resolve(builtInPath, this.esVersionMap.get(this.esVersion) ?? '');
        if (!fs.existsSync(filePath)) {
            logger.error(`built in directory ${filePath} is not exist, please check!`);
            return [];
        }
        const result = new Set<string>();
        this.dfsFiles(filePath, result);
        return Array.from(result);
    }

    private static dfsFiles(filePath: string, files: Set<string>): void {
        const sourceFile = ts.createSourceFile(filePath, fs.readFileSync(filePath, 'utf8'), ts.ScriptTarget.Latest);
        const references = sourceFile.libReferenceDirectives;
        references.forEach(ref => {
            this.dfsFiles(path.join(path.dirname(filePath), `lib.${ref.fileName}.d.ts`), files);
        });
        files.add(filePath);
    }

    /*
     * Set static field to be null, then all related objects could be freed by GC.
     * Class SdkUtils is only internally used by ArkAnalyzer type inference, the dispose method should be called at the end of type inference.
     */
    public static dispose(): void {
        this.sdkImportMap.clear();
    }

    public static buildSdkImportMap(file: ArkFile): void {
        const fileName = path.basename(file.getName());
        if (fileName.startsWith(SCOPE_PREFIX)) {
            this.sdkImportMap.set(fileName.replace(/\.d\.e?ts$/, ''), file);
        } else if (file.getName().startsWith('api')) {
            this.sdkImportMap.set(file.getName().replace(/^api[/\\]|\.d\.e?ts$/g, ''), file);
        }
    }

    public static getImportSdkFile(from: string): ArkFile | undefined {
        return this.sdkImportMap.get(from);
    }

    private static isGlobalPath(file: ArkFile): boolean {
        return !!file.getScene().getOptions().sdkGlobalFolders?.find(x => {
            if (path.isAbsolute(x)) {
                return file.getFilePath().startsWith(x);
            } else {
                return file.getFilePath().includes(path.sep + x + path.sep);
            }
        });
    }

    public static loadGlobalAPI(file: ArkFile, globalMap: Map<string, ArkExport>): void {
        if (!this.isGlobalPath(file)) {
            return;
        }
        file.getClasses().forEach(cls => {
            if (!cls.isAnonymousClass() && !cls.isDefaultArkClass()) {
                this.loadAPI(cls, globalMap);
            }
            if (cls.isDefaultArkClass()) {
                cls.getMethods()
                    .filter(mtd => !mtd.isDefaultArkMethod() && !mtd.isAnonymousMethod())
                    .forEach(mtd => this.loadAPI(mtd, globalMap));
            }
        });
        file.getDefaultClass().getDefaultArkMethod()
            ?.getBody()
            ?.getAliasTypeMap()
            ?.forEach(a => this.loadAPI(a[0], globalMap, true));
        file.getNamespaces().forEach(ns => this.loadAPI(ns, globalMap));
    }

    public static mergeGlobalAPI(file: ArkFile, globalMap: Map<string, ArkExport>): void {
        if (!this.isGlobalPath(file)) {
            return;
        }
        file.getClasses().forEach(cls => {
            if (!cls.isAnonymousClass() && !cls.isDefaultArkClass()) {
                this.loadClass(globalMap, cls);
            }
        });
        file.getNamespaces().forEach(ns => {
            const oldNs = globalMap.get(ns.getName());
            if (oldNs instanceof ArkNamespace && oldNs !== ns) {
                SdkUtils.copyNamespace(ns, oldNs);
            }
        });
    }

    private static copyNamespace(ns: ArkNamespace, oldNs: ArkNamespace): void {
        ns.getClasses().forEach(cls => {
            const oldCls = oldNs.getClassWithName(cls.getName());
            if (oldCls) {
                this.copyMembers(cls, oldCls);
            } else {
                oldNs.addArkClass(cls);
            }
        });
    }

    public static loadAPI(api: ArkExport, globalMap: Map<string, ArkExport>, override: boolean = false): void {
        const old = globalMap.get(api.getName());
        if (!old) {
            globalMap.set(api.getName(), api);
        } else if (override) {
            logger.trace(`${old.getSignature()} is override`);
            globalMap.set(api.getName(), api);
        } else {
            logger.trace(`duplicated api: ${api.getSignature()}`);
        }
    }

    public static postInferredSdk(file: ArkFile, globalMap: Map<string, ArkExport>): void {
        if (!this.isGlobalPath(file)) {
            return;
        }
        const defaultArkMethod = file.getDefaultClass().getDefaultArkMethod();
        defaultArkMethod
            ?.getBody()
            ?.getLocals()
            .forEach(local => {
                const name = local.getName();
                if (name !== THIS_NAME && !name.startsWith(TEMP_LOCAL_PREFIX)) {
                    this.loadGlobalLocal(local, defaultArkMethod, globalMap);
                }
            });
    }

    private static loadClass(globalMap: Map<string, ArkExport>, cls: ArkClass): void {
        const old = globalMap.get(cls.getName());
        if (cls === old) {
            return;
        } else if (old instanceof ArkClass && old.getDeclaringArkFile().getProjectName() === cls.getDeclaringArkFile().getProjectName()) {
            if (old.getCategory() === ClassCategory.CLASS || old.getCategory() === ClassCategory.INTERFACE) {
                this.copyMembers(cls, old);
            } else {
                this.copyMembers(old, cls);
                globalMap.delete(cls.getName());
                this.loadAPI(cls, globalMap, true);
            }
        } else {
            this.loadAPI(cls, globalMap, true);
        }
    }

    private static loadGlobalLocal(local: Local, defaultArkMethod: ArkMethod, globalMap: Map<string, ArkExport>): void {
        const name = local.getName();
        local.setSignature(new LocalSignature(name, defaultArkMethod.getSignature()));
        const scene = defaultArkMethod.getDeclaringArkFile().getScene();
        if (scene.getOptions().isScanAbc) {
            const instance = globalMap.get(name + 'Interface');
            const attr = globalMap.get(name + COMPONENT_ATTRIBUTE);
            if (attr instanceof ArkClass && instance instanceof ArkClass) {
                this.copyMembers(instance, attr);
                globalMap.set(name, attr);
                return;
            }
        }
        const old = globalMap.get(name);
        if (old instanceof ArkClass && local.getType() instanceof ClassType) {
            const localConstructor = globalMap.get((local.getType() as ClassType).getClassSignature().getClassName());
            if (localConstructor instanceof ArkClass) {
                this.copyMembers(localConstructor, old);
            } else {
                this.loadAPI(local, globalMap, true);
            }
        } else {
            this.loadAPI(local, globalMap, true);
        }
    }

    public static copyMembers(from: ArkClass, to: ArkClass): void {
        // Merging a class into itself will make distSignatures and ths source signatures
        // the same array (see grtDeclareSignatures), and push() would then append into the
        // array being traversed, doubling it on every merge until V8 reports
        // *Invalid array length* / OOM. Duplicated namespace/class declarations in
        // generated files (e.g. *_pb.ts) hit this path repeatedly.
        if (from === to) {
            return;
        }
        from.getMethods().forEach(method => {
            const dist = method.isStatic() ? to.getStaticMethodWithName(method.getName()) : to.getMethodWithName(method.getName());
            const distSignatures = dist?.getDeclareSignatures();
            const srcSignatures = method.getDeclareSignatures();
            if (distSignatures) {
                if (srcSignatures && srcSignatures !== distSignatures) {
                    srcSignatures.forEach(x => distSignatures.push(x));
                }
            } else if (method.getName() === DEFAULT_ARK_METHOD_NAME && dist) {
                method.getBody()?.getLocals().forEach(local => dist.getBody()?.getLocals().set(local.getName(), local));
                method.getBody()?.getAliasTypeMap()?.forEach(type => dist.getBody()?.getAliasTypeMap()?.set(type[0].getName(), type));
            } else {
                to.addMethod(method);
            }
        });
        from.getFields().forEach(field => {
            const dist = field.isStatic() ? to.getStaticFieldWithName(field.getName()) : to.getFieldWithName(field.getName());
            if (!dist) {
                to.addField(field);
            }
        });
    }

    public static computeGlobalThis(leftOp: AbstractFieldRef, arkMethod: ArkMethod): void {
        const globalThis = arkMethod.getDeclaringArkFile().getScene().getSdkGlobal(GLOBAL_THIS_NAME);
        if (globalThis instanceof ArkNamespace) {
            const exportInfo = new ExportInfo.Builder()
                .exportClauseName(leftOp.getFieldName())
                .arkExport(new Local(leftOp.getFieldName(), leftOp.getType()))
                .build();
            globalThis.addExportInfo(exportInfo);
        }
    }

    public static extendArkUI(scene: Scene): void {
        const cls = scene.getSdkGlobal(COMMON_METHOD);
        if (cls instanceof ArkClass) {
            const mtd = new ArkMethod();
            mtd.setDeclaringArkClass(cls);
            const methodSubSignature = new MethodSubSignature(COMPONENT_POP_FUNCTION, [], VoidType.getInstance(), false);
            mtd.setDeclareSignatures(new MethodSignature(cls.getSignature(), methodSubSignature));
            mtd.setIsGeneratedFlag(true);
            cls.addMethod(mtd);
        }
        if (BUILDIN_SYSTEM_COMPONENT.size < DEFAULT_COMPONENTS.length) {
            addSystemComponent(DEFAULT_COMPONENTS);
            logger.error('System component not found, fall back to default component. Please check sdk setting.');
        }
    }

    public static loadSystemComponentsFromSdk(sdkPath: string): void {
        const componentsDir = path.join(sdkPath, 'build-tools', 'ets-loader', 'components');
        if (!fs.existsSync(componentsDir)) {
            return;
        }
        const componentFiles = fs.readdirSync(componentsDir)
            .filter(file => file.endsWith('.json'));
        const componentNames: string[] = [];
        componentFiles.forEach(file => {
            const filePath = path.join(componentsDir, file);
            try {
                const content = fs.readFileSync(filePath, 'utf-8');
                const componentData = JSON.parse(content);
                if (componentData && typeof componentData.name === 'string') {
                    componentNames.push(componentData.name);
                }
            } catch (error) {
                logger.error(`Failed to parse component file: ${filePath}`, error);
            }
        });
        if (componentNames.length > 0) {
            addSystemComponent(componentNames);
        }
    }
}
