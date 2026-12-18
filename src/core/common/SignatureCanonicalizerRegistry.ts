/*
 * Copyright (c) 2026 Huawei Device Co., Ltd.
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

import { FileSignature, ClassSignature, MethodSignature, NamespaceSignature, FieldSignature, MethodSubSignature } from '../model/ArkSignature';
import {
    AnyType,
    BigIntType,
    BooleanType,
    LiteralType,
    NeverType,
    NullType,
    NumberType,
    StringType,
    Type,
    UndefinedType,
    UnknownType,
    VoidType,
} from '../base/Type';
import { UNKNOWN_CLASS_NAME, UNKNOWN_FIELD_NAME, UNKNOWN_FILE_NAME, UNKNOWN_METHOD_NAME, UNKNOWN_NAMESPACE_NAME, UNKNOWN_PROJECT_NAME } from './Const';
import type { ArkFile } from '../model/ArkFile';
import type { ArkClass } from '../model/ArkClass';
import type { ArkMethod } from '../model/ArkMethod';
import type { ArkNamespace } from '../model/ArkNamespace';
import type { ArkField } from '../model/ArkField';
import type { ArkExport } from '../model/ArkExport';
import { Canonicalizable } from './SignatureCanonicalizer';
import { SignatureModelCanonicalizer } from './SignatureModelCanonicalizer';
import { TempSignatureCanonicalizer } from './TempSignatureCanonicalizer';
import { TypeCanonicalizer } from './TypeCanonicalizer';
import { Canonicalizer, createObjectIdentitySlot } from '../../utils/Canonicalizer';

/**
 * Global singleton registry that centralizes all signature canonicalizers and model storage.
 *
 * Any code can access canonicalizers via `SignatureCanonicalizerRegistry.getInstance()`
 * or static shortcut methods, without needing a Scene reference.
 *
 * **Design constraint**: Assumes a single Scene instance at runtime.
 * For multi-Scene support, change to per-Scene instances — a small modification.
 *
 * **Lifecycle**: `Scene.dispose()` / `Scene.clear()` should call `dispose()`.
 * After dispose, `getInstance()` auto-rebuilds and re-initializes DEFAULT signatures.
 */

/** 单个 temp 索引表空间的统计快照（字段语义见 TempSignatureCanonicalizer.getStats）。 */
export interface TempSpaceStats {
    /** 未迁移（非空 slot）的签名数——含 Builtin stub 池等常驻基线与推导中间垃圾。 */
    liveCount: number;
    /** 累计注册总量（= nextId，永不复用）。 */
    totalRegistered: number;
    /** 已迁移（retire 置空）总量。三数自洽：totalRegistered = liveCount + retiredCount。 */
    retiredCount: number;
    /** 有 formal 归宿记录的迁移数（≤ retiredCount）。 */
    replacedCount: number;
}

export class SignatureCanonicalizerRegistry {
    // --- Formal canonicalizers (value-semantic dedup + model storage) ---

    public readonly fileSigCanonicalizer: SignatureModelCanonicalizer<FileSignature, ArkFile> = new SignatureModelCanonicalizer<FileSignature, ArkFile>();
    public readonly classSigCanonicalizer: SignatureModelCanonicalizer<ClassSignature, ArkClass> = new SignatureModelCanonicalizer<ClassSignature, ArkClass>();
    public readonly namespaceSigCanonicalizer: SignatureModelCanonicalizer<NamespaceSignature, ArkNamespace> = new SignatureModelCanonicalizer<
        NamespaceSignature,
        ArkNamespace
    >();
    public readonly fieldSigCanonicalizer: SignatureModelCanonicalizer<FieldSignature, ArkField> = new SignatureModelCanonicalizer<FieldSignature, ArkField>();
    public readonly methodSigCanonicalizer: SignatureModelCanonicalizer<MethodSignature, ArkMethod> = new SignatureModelCanonicalizer<
        MethodSignature,
        ArkMethod
    >();

    // --- Temp canonicalizers (index-table semantics, see TempSignatureCanonicalizer) ---
    // Note: no tempFile/tempNamespace spaces — both were permanently empty. FileSignature
    // is the identity root (never temp-held), and no production path ever registered a
    // namespace into the temp space (namespace-declaring FieldSignatures go through the
    // SigID overloads; the unclear-ns value-constructor branch only marks SigID = -1).

    public readonly tempClassSigCanonicalizer: TempSignatureCanonicalizer<ClassSignature> = new TempSignatureCanonicalizer<ClassSignature>(
        createObjectIdentitySlot<ClassSignature>()
    );
    public readonly tempMethodSigCanonicalizer: TempSignatureCanonicalizer<MethodSignature> = new TempSignatureCanonicalizer<MethodSignature>(
        createObjectIdentitySlot<MethodSignature>()
    );
    public readonly tempFieldSigCanonicalizer: TempSignatureCanonicalizer<FieldSignature> = new TempSignatureCanonicalizer<FieldSignature>(
        createObjectIdentitySlot<FieldSignature>()
    );

    // --- Type space (single-track formal/temp canonicalizer, see TypeCanonicalizer) ---

    /** Type 规范化器：构造注入 UnknownType 作为 DEFAULT（temp 首行 ID 0，锚定不回收）。 */
    public readonly typeCanonicalizer: TypeCanonicalizer<Type & Canonicalizable> = new TypeCanonicalizer<Type & Canonicalizable>(new UnknownType());

    // --- Maps that cannot be replaced by canonicalizer ---

    /** Custom @Component name → ClassSignature (survives module unload for ViewTree stubs). */
    public customComponentMap: Map<string, ClassSignature> = new Map();

    /**
     * SDK 全局符号多值表（名字 → 实体列表，按登记序；列表 [0] 即单值视图首实体，
     * 即旧单值 Map 的 first-win 语义）。实体种类：顶层 interface/class（ArkClass，
     * 同名跨文件多实体）、全局函数（ArkMethod）、类型别名（AliasType）、namespace
     *（ArkNamespace）、declare var 的 Local（var 侧探测锚点）。存对象引用不存 ID
     *（Local 无 SigID；class/ns 双 ID 空间冲突；对象本就在各 canonicalizer models
     * 中存活，此处仅名字索引）。写入方 SdkUtils.loadAPI 族；读取方 Scene
     * getSdkGlobal 族（委托）。随 dispose() 清理；disposeModule 不清（模块卸载
     * 后全局符号仍可解析，与旧 Scene 字段语义一致）。
     */
    public sdkGlobalMap: Map<string, ArkExport[]> = new Map();

    private readonly stringCanonicalizer: Canonicalizer<string> = new Canonicalizer<string>();

    /**
     * @internal
     * 命中直接返回池中规范实例，避免每次调用 String(value)；仅 miss 时压平后入池，避免把 ConsString / SlicedString 存为规范实例。
     */
    public static internString(value: string): string {
        const registry = SignatureCanonicalizerRegistry.getInstance();
        const existingId = registry.stringCanonicalizer.getExistingId(value);
        if (existingId !== -1) {
            return registry.stringCanonicalizer.get(existingId)!;
        }
        const flat = String(value);
        const id = registry.stringCanonicalizer.getId(flat);
        return registry.stringCanonicalizer.get(id)!;
    }

    /** @internal */
    public static getStringPoolSize(): number {
        return SignatureCanonicalizerRegistry.instance?.stringCanonicalizer.size() ?? 0;
    }

    // --- Project/SDK file ID boundary ---

    /**
     * fileSigCanonicalizer 的 ID 边界：[1, firstProjectFileSigID) 为 SDK 文件，
     * [firstProjectFileSigID, size) 为 project 文件。ID 0 = DEFAULT，两侧均不属于。
     * -1 = 边界未设置（尚未完成 SDK 构建阶段）。
     *
     * 语义前提：构建时序上全部 SDK（含 oh_modules 依赖包）先于 project 文件注册
     * （见 ModuleBuilder.prepareSdks → buildBasicInfo → genArkFiles），因此边界单调。
     */
    private firstProjectFileSigID: number = -1;

    /**
     * 标记 project/SDK ID 边界。取当前 fileSigCanonicalizer.size()：dense array 语义下，
     * 下一个 intern 的 ID 恰为 size，即首个 project 文件将获得的 ID。重复调用以首次为准
     * （幂等守卫，防止误调用覆盖已成立的边界）。
     */
    public markProjectFileBoundary(): void {
        if (this.firstProjectFileSigID !== -1) {
            return;
        }
        this.firstProjectFileSigID = this.fileSigCanonicalizer.size();
    }

    /** 获取 project/SDK ID 边界。-1 = 未设置。 */
    public getFirstProjectFileSigID(): number {
        return this.firstProjectFileSigID;
    }

    /** 仅凭 FileSigID 快速判断是否为 project 文件。边界未设置时恒返回 false。 */
    public isProjectFileID(id: number): boolean {
        return this.firstProjectFileSigID !== -1 && id >= this.firstProjectFileSigID;
    }

    /**
     * 仅凭 FileSigID 快速判断是否为 SDK 文件。ID 0（DEFAULT）与边界未设置时恒返回 false。
     */
    public isSdkFileID(id: number): boolean {
        return this.firstProjectFileSigID !== -1 && id > 0 && id < this.firstProjectFileSigID;
    }

    private static instance: SignatureCanonicalizerRegistry | undefined;

    /** 空体不可删：删除后 TS 会生成默认 public 构造器，外部 `new` 会绕过 getInstance 的两阶段初始化（字段初始化 + internDefaults）直接拿到未预 intern DEFAULT 的实例。 */
    private constructor() {}

    /** Get the singleton instance. Auto-creates and initializes DEFAULT signatures and types. */
    public static getInstance(): SignatureCanonicalizerRegistry {
        if (!SignatureCanonicalizerRegistry.instance) {
            SignatureCanonicalizerRegistry.instance = new SignatureCanonicalizerRegistry();
            // 必须在赋值之后调用、不能移入 constructor，构造期调用会导致无限递归爆栈问题。
            SignatureCanonicalizerRegistry.instance.internDefaults();
        }
        return SignatureCanonicalizerRegistry.instance;
    }

    /**
     * Dispose the singleton: clear all canonicalizers, models, and maps.
     * Next `getInstance()` call will auto-rebuild.
     */
    public static dispose(): void {
        if (SignatureCanonicalizerRegistry.instance) {
            const reg = SignatureCanonicalizerRegistry.instance;
            reg.fileSigCanonicalizer.clear();
            reg.classSigCanonicalizer.clear();
            reg.namespaceSigCanonicalizer.clear();
            reg.fieldSigCanonicalizer.clear();
            reg.methodSigCanonicalizer.clear();
            reg.tempClassSigCanonicalizer.clear();
            reg.tempMethodSigCanonicalizer.clear();
            reg.tempFieldSigCanonicalizer.clear();
            reg.typeCanonicalizer.clear();
            reg.customComponentMap.clear();
            reg.sdkGlobalMap.clear();
            reg.stringCanonicalizer.clear();
            SignatureCanonicalizerRegistry.instance = undefined;
        }
    }

    /** 单个 temp 索引表空间的统计快照（字段语义见 TempSignatureCanonicalizer.getStats）。 */
    public getTempSpacesStats(): {
        class: TempSpaceStats;
        method: TempSpaceStats;
        field: TempSpaceStats;
    } {
        return {
            class: this.tempClassSigCanonicalizer.getStats(),
            method: this.tempMethodSigCanonicalizer.getStats(),
            field: this.tempFieldSigCanonicalizer.getStats(),
        };
    }

    public async settleTempSpaces(): Promise<{
        class: TempSpaceStats;
        method: TempSpaceStats;
        field: TempSpaceStats;
    }> {
        return this.getTempSpacesStats();
    }

    // --- Static shortcut methods ---

    /** @internal 钉活标记：替换产物无字段归宿（ArkArrayRef / getter invokeExpr 等）的 temp 行保持活跃（旧 ref 持有者仍可解析），行带 pinned 标记——供未来批量清理识别。 */
    public pinFieldSig(tempFieldSigID: number | undefined): void {
        if (tempFieldSigID !== undefined) {
            this.tempFieldSigCanonicalizer.pin(tempFieldSigID);
        }
    }

    /** @internal Get the formal FileSigID for a FileSignature. */
    public getFileId(sig: FileSignature): number {
        return this.fileSigCanonicalizer.getExistingId(sig);
    }

    /** @internal Get the formal ClassSigID for a ClassSignature. */
    public getClassId(sig: ClassSignature): number {
        return this.classSigCanonicalizer.getExistingId(sig);
    }

    /** @internal Get the formal MethodSigID for a MethodSignature. */
    public getMethodId(sig: MethodSignature): number {
        return this.methodSigCanonicalizer.getExistingId(sig);
    }

    /** @internal Get the formal NamespaceSigID for a NamespaceSignature. */
    public getNamespaceId(sig: NamespaceSignature): number {
        return this.namespaceSigCanonicalizer.getExistingId(sig);
    }

    /** @internal Get the formal FieldSigID for a FieldSignature. */
    public getFieldId(sig: FieldSignature): number {
        return this.fieldSigCanonicalizer.getExistingId(sig);
    }

    /** @internal Get the formal FieldSigID for a FieldSignature. */
    public getTypeId(t: Type): number | null {
        return this.typeCanonicalizer.getExistingId(t);
    }

    /** @internal Get the formal FieldSigID for a FieldSignature. */
    public getOrCreateTypeId(t: Type): number {
        return this.typeCanonicalizer.getOrCreateId(t);
    }

    /** @internal Get an ArkFile by its formal FileSigID. */
    public getFileById(id: number): ArkFile | undefined {
        return this.fileSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkFile by its formal FileSigID. Read-only: never interns the signature. */
    public getFileBySig(fileSig: FileSignature): ArkFile | undefined {
        const id = this.fileSigCanonicalizer.getExistingId(fileSig);
        return id === -1 ? undefined : this.fileSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkClass by its formal ClassSigID. */
    public getClassById(id: number): ArkClass | undefined {
        return this.classSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkClass by its formal ClassSigID. Read-only: never interns the signature. */
    public getClassBySig(classSig: ClassSignature): ArkClass | undefined {
        const id = this.classSigCanonicalizer.getExistingId(classSig);
        return id === -1 ? undefined : this.classSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkMethod by its formal MethodSigID. */
    public getMethodById(id: number): ArkMethod | undefined {
        return this.methodSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkMethod by its formal MethodSigID. Read-only: never interns the signature. */
    public getMethodBySig(methodSig: MethodSignature): ArkMethod | undefined {
        const id = this.methodSigCanonicalizer.getExistingId(methodSig);
        return id === -1 ? undefined : this.methodSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkNamespace by its formal NamespaceSigID. */
    public getNamespaceById(id: number): ArkNamespace | undefined {
        return this.namespaceSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkNamespace by its formal NamespaceSigID. Read-only: never interns the signature. */
    public getNamespaceBySig(nsSig: NamespaceSignature): ArkNamespace | undefined {
        const id = this.namespaceSigCanonicalizer.getExistingId(nsSig);
        return id === -1 ? undefined : this.namespaceSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkField by its formal FieldSigID. */
    public getFieldById(id: number): ArkField | undefined {
        return this.fieldSigCanonicalizer.getModel(id);
    }

    /** @internal Get an ArkField by its formal FieldSigID. Read-only: never interns the signature. */
    public getFieldBySig(fieldSig: FieldSignature): ArkField | undefined {
        const id = this.fieldSigCanonicalizer.getExistingId(fieldSig);
        return id === -1 ? undefined : this.fieldSigCanonicalizer.getModel(id);
    }

    /** @internal Get the type by its id. */
    public getTypeById(id: number): Type | undefined {
        return this.typeCanonicalizer.get(id);
    }

    /** @internal Register an ArkFile into the file canonicalizer. Skips if fileSigID is 0 (DEFAULT). */
    public registerFile(file: ArkFile): void {
        const id = file.getFileSigID();
        if (id > 0) {
            this.fileSigCanonicalizer.setModel(id, file);
        }
    }

    /** @internal Register an ArkClass into the class canonicalizer. Skips if classSigID is not positive (unset / DEFAULT). */
    public registerClass(cls: ArkClass): void {
        if (cls.getClassSigID() > 0) {
            this.classSigCanonicalizer.setModel(cls.getClassSigID(), cls);
        }
    }

    /** @internal Register an ArkField into the field canonicalizer. Skips if fieldSigID is 0 (DEFAULT) or -1 (not set). */
    public registerField(field: ArkField): void {
        const id = field.getFieldSigID();
        if (id > 0) {
            this.fieldSigCanonicalizer.setModel(id, field);
        }
    }

    /** @internal Register an ArkMethod into the method canonicalizer. Skips if methodSigID is undefined (declare-only) or not positive. */
    public registerMethod(method: ArkMethod): void {
        const id = method.getMethodSigID();
        if (id !== undefined && id > 0) {
            this.methodSigCanonicalizer.setModel(id, method);
        }
    }

    /** @internal Register an ArkNamespace into the namespace canonicalizer. Skips if namespaceSigID is 0 (DEFAULT). */
    public registerNamespace(ns: ArkNamespace): void {
        const id = ns.getNamespaceSigID();
        if (id > 0) {
            this.namespaceSigCanonicalizer.setModel(id, ns);
        }
    }

    /**
     * @internal Register a custom @Component into customComponentMap.
     * Entries intentionally survive module unload so ViewTree can still resolve signatures.
     */
    public registerCustomComponent(cls: ArkClass): void {
        if (!cls.hasComponentDecorator()) {
            return;
        }
        const name = cls.getName();
        if (!name || name.startsWith('%')) {
            return;
        }
        this.customComponentMap.set(name, cls.getSignature());
    }

    /**
     * @internal Remove a custom component entry from customComponentMap.
     * Not called on module unload — the map must outlive IR.
     */
    public unregisterCustomComponent(cls: ArkClass): void {
        const name = cls.getName();
        if (!name || !cls.hasComponentDecorator()) {
            return;
        }
        const existing = this.customComponentMap.get(name);
        if (existing && this.classSigCanonicalizer.getExistingId(existing) === cls.getClassSigID()) {
            this.customComponentMap.delete(name);
        }
    }

    /** @internal Remove an ArkFile from the file canonicalizer. Returns true if it existed. */
    public removeFile(file: ArkFile): boolean {
        const id = file.getFileSigID();
        const existed = this.fileSigCanonicalizer.getModel(id) !== undefined;
        this.fileSigCanonicalizer.removeModel(id);
        return existed;
    }

    /** @internal Remove an ArkClass from the class canonicalizer and customComponentMap. Returns true if it existed. */
    public removeClass(arkClass: ArkClass): boolean {
        this.unregisterCustomComponent(arkClass);
        const id = arkClass.getClassSigID();
        const existed = this.classSigCanonicalizer.getModel(id) !== undefined;
        this.classSigCanonicalizer.removeModel(id);
        return existed;
    }

    /**
     * @internal Remove an ArkClass from the class canonicalizer without touching customComponentMap.
     * Used by disposeModule where customComponentMap entries must survive module unload.
     */
    public removeClassModel(arkClass: ArkClass): boolean {
        const id = arkClass.getClassSigID();
        const existed = this.classSigCanonicalizer.getModel(id) !== undefined;
        this.classSigCanonicalizer.removeModel(id);
        return existed;
    }

    /** @internal Remove an ArkMethod from the method canonicalizer (impl + declare slots). Returns true if any existed. */
    public removeMethod(method: ArkMethod): boolean {
        let existed = false;
        const implID = method.getMethodSigID();
        if (implID !== undefined && implID > 0) {
            existed = this.methodSigCanonicalizer.getModel(implID) !== undefined;
            this.methodSigCanonicalizer.removeModel(implID);
        }
        for (const declareID of method.getDeclareSigIDs() ?? []) {
            if (declareID > 0 && this.methodSigCanonicalizer.getModel(declareID) !== undefined) {
                existed = true;
                this.methodSigCanonicalizer.removeModel(declareID);
            }
        }
        return existed;
    }

    /** @internal Remove an ArkNamespace from the namespace canonicalizer. Returns true if it existed. */
    public removeNamespace(namespace: ArkNamespace): boolean {
        const id = namespace.getNamespaceSigID();
        const existed = this.namespaceSigCanonicalizer.getModel(id) !== undefined;
        this.namespaceSigCanonicalizer.removeModel(id);
        return existed;
    }

    /** @internal Remove an ArkField from the field canonicalizer. Returns true if it existed. */
    public removeField(field: ArkField): boolean {
        const id = field.getFieldSigID();
        const existed = this.fieldSigCanonicalizer.getModel(id) !== undefined;
        this.fieldSigCanonicalizer.removeModel(id);
        return existed;
    }

    /**
     * Signature and model space: intern the 5 DEFAULT signatures to formal canonicalizers, each obtaining fixed ID 0.
     * ID 0 does not correspond to any model (models[0] remains undefined).
     *
     * Two-phase init (see getInstance): `new` runs field initializers only (zero getInstance() re-entry);
     * this method runs after the instance is assigned, so the re-entries it triggers (FieldSignature/
     * MethodSubSignature constructors interning their type) hit the assigned instance instead of recursing.
     *
     * Type space: the DEFAULT (UnknownType) is anchored as temp row 0 (ID 0) by the constructor of TypeCanonicalizer;
     * Clear singleton types are interned here into the formal table with fixed IDs 1..11.
     */
    private internDefaults(): void {
        const fileDefault = new FileSignature(UNKNOWN_PROJECT_NAME, UNKNOWN_FILE_NAME);
        this.fileSigCanonicalizer.getOrCreateId(fileDefault);
        this.classSigCanonicalizer.getOrCreateId(new ClassSignature(UNKNOWN_CLASS_NAME, 0, undefined));
        this.namespaceSigCanonicalizer.getOrCreateId(new NamespaceSignature(UNKNOWN_NAMESPACE_NAME, 0, undefined));
        this.fieldSigCanonicalizer.getOrCreateId(new FieldSignature(UNKNOWN_FIELD_NAME, 0, UnknownType.getInstanceID(), false));
        this.methodSigCanonicalizer.getOrCreateId(new MethodSignature(0, new MethodSubSignature(UNKNOWN_METHOD_NAME, [], UnknownType.getInstanceID(), false)));
        this.typeCanonicalizer.getOrCreateId(new AnyType());
        this.typeCanonicalizer.getOrCreateId(new BooleanType());
        this.typeCanonicalizer.getOrCreateId(new NumberType());
        this.typeCanonicalizer.getOrCreateId(new BigIntType());
        this.typeCanonicalizer.getOrCreateId(new StringType());
        this.typeCanonicalizer.getOrCreateId(new NullType());
        this.typeCanonicalizer.getOrCreateId(new UndefinedType());
        this.typeCanonicalizer.getOrCreateId(new VoidType());
        this.typeCanonicalizer.getOrCreateId(new NeverType());
        this.typeCanonicalizer.getOrCreateId(new LiteralType(true));
        this.typeCanonicalizer.getOrCreateId(new LiteralType(false));
    }
}
