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

import { FullPosition, getColNo, getLineNo, LineCol, LineColPosition, setLineCol } from '../base/Position';
import type { Stmt } from '../base/Stmt';
import { EMPTY_STMTS } from '../base/Value';
import { ArkClass, ClassCategory } from './ArkClass';
import { FieldSignature } from './ArkSignature';
import { resolveChild, Type } from '../base/Type';
import { ArkBaseModel, BaseModelTag, CLASS_SPECIFIC_TAG_SHIFT, ModifierType } from './ArkBaseModel';
import { ArkError } from '../common/ArkError';
import { Language } from './ArkFile';
import { SignatureCanonicalizerRegistry } from '../common/SignatureCanonicalizerRegistry';
import Logger, { LOG_MODULE_TYPE } from '../../utils/logger';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ArkField');

export enum FieldCategory {
    PROPERTY_DECLARATION = 0,
    PROPERTY_ASSIGNMENT = 1,
    SHORT_HAND_PROPERTY_ASSIGNMENT = 2,
    SPREAD_ASSIGNMENT = 3,
    PROPERTY_SIGNATURE = 4,
    ENUM_MEMBER = 5,
    INDEX_SIGNATURE = 6,
    GET_ACCESSOR = 7,
    PARAMETER_PROPERTY = 8,
}

/**
 * Shift amount for field category encoding in ArkField tags field.
 * Uses CLASS_SPECIFIC_TAG_SHIFT as the base offset for class-specific properties.
 */
export const FIELD_CATEGORY_SHIFT = CLASS_SPECIFIC_TAG_SHIFT;

/**
 * Mask for extracting field category from ArkField tags field.
 * Covers 4 bits for up to 16 field category values.
 */
export const FIELD_CATEGORY_MASK = 0xf << FIELD_CATEGORY_SHIFT;

/**
 * @category core/model
 */
export class ArkField extends ArkBaseModel {
    /** @internal Formal ClassSigID for the declaring class. -1 = not yet interned. */
    private declaringClassID: number = -1;

    /** @internal Formal FieldSigID of this field. -1 = not yet set. */
    private fieldSigID: number = -1;

    /** Packed line/col word of the field start. */
    private originFirstPacked?: LineCol;
    /** Packed line/col word of the field end. */
    private originLastPacked?: LineCol;
    private sourceCode?: string;

    private initializer?: Stmt[] | Stmt;

    /**
     * @deprecated Construct with the declaring class ID and (optionally) the signature
     * object instead.
     */
    constructor();
    /**
     * Build directly from the declaring class ID and (optionally) the field signature.
     * `setSignature` is the registration point: it interns the signature, assigns the
     * FieldSigID, and registers this field as the model.
     * @param declaringClassID - Formal ClassSigID of the declaring class.
     * @param fieldSig - The signature object; not yet registered — registration happens
     *        inside via setSignature.
     */
    constructor(declaringClassID: number, fieldSig?: FieldSignature);
    constructor(declaringClassID?: number, fieldSig?: FieldSignature) {
        super();
        this.originFirstPacked = undefined;
        this.originLastPacked = undefined;
        this.initializer = undefined;
        if (declaringClassID !== undefined) {
            this.declaringClassID = declaringClassID;
        }
        if (fieldSig) {
            this.setSignature(fieldSig);
        }
    }

    /**
     * Returns the program language of the file where this field's class defined.
     */
    public getLanguage(): Language {
        return this.getDeclaringArkClass().getLanguage();
    }

    public getDeclaringArkClass(): ArkClass {
        if (this.declaringClassID !== -1) {
            return SignatureCanonicalizerRegistry.getInstance().classSigCanonicalizer.getModel(this.declaringClassID)!;
        }
        return undefined as unknown as ArkClass;
    }

    /** @deprecated Use the ID-injecting constructor {@link constructor(declaringClassID, fieldSig)}. */
    public setDeclaringArkClass(declaringClass: ArkClass): void {
        this.declaringClassID = declaringClass.getClassSigID();
    }

    /** @internal Get the formal ClassSigID of the declaring class. Returns -1 if not interned. */
    public getDeclaringClassID(): number {
        return this.declaringClassID;
    }

    /**
     * Returns the source text of the field extracted from the declaring ArkFile
     * using the field's origin position. Implements lazy loading with caching.
     * @returns The source text of the field, or empty string if unavailable.
     */
    public getCode(): string {
        if (this.sourceCode !== undefined) {
            return this.sourceCode;
        }
        const code = this.getDeclaringArkClass().getDeclaringArkFile().getSourceTextByFullPosition(this.getOriginFullPosition());
        if (code !== undefined) {
            this.sourceCode = code;
            return code;
        }
        return '';
    }

    /**
     * @deprecated Source text is now stored on ArkFile only. This method has no effect.
     * @param _code - The source code (ignored).
     */
    public setCode(_code: string): void {}

    /**
     * Clears the cached source text, forcing re-extraction on next getCode call.
     */
    public clearSourceCode(): void {
        this.sourceCode = undefined;
    }

    public getCategory(): FieldCategory {
        return this.getTagValue(FIELD_CATEGORY_MASK, FIELD_CATEGORY_SHIFT) as FieldCategory;
    }

    public setCategory(category: FieldCategory): void {
        this.setTagValue(FIELD_CATEGORY_MASK, FIELD_CATEGORY_SHIFT, category);
    }

    public getName(): string {
        return this.getSignature().getFieldName();
    }

    public getType(): Type {
        return resolveChild(this.getTypeID());
    }

    public getTypeID(): number {
        return this.getSignature().getTypeID();
    }

    public getSignature(): FieldSignature {
        if (this.fieldSigID !== -1) {
            const sig = SignatureCanonicalizerRegistry.getInstance().fieldSigCanonicalizer.get(this.fieldSigID);
            if (sig !== undefined) {
                return sig;
            }
        }
        logger.error(`Field has no interned signature (fieldSigID=${this.fieldSigID}); returning DEFAULT.`);
        return FieldSignature.DEFAULT;
    }

    /**
     * Set the field signature.
     * Internally only the formal FieldSigID is stored; the signature itself is
     * resolved back via the field signature canonicalizer (canonical instance).
     * @param fieldSig - the field signature.
     */
    public setSignature(fieldSig: FieldSignature): void {
        const reg = SignatureCanonicalizerRegistry.getInstance();
        const existing = reg.fieldSigCanonicalizer.getExistingId(fieldSig);
        this.fieldSigID = existing >= 0 ? existing : reg.fieldSigCanonicalizer.getOrCreateId(fieldSig);
        // 三态处理（与 ArkClass.setSignature 对齐）：
        // 新值首建 → 注册；驱逐态恢复 → 补注册；已有别的 model → 不覆盖。
        if (existing < 0 || reg.fieldSigCanonicalizer.getModel(existing) === undefined) {
            reg.registerField(this);
        }
    }

    /** @internal Get the formal FieldSigID of this field. */
    public getFieldSigID(): number {
        return this.fieldSigID;
    }

    /**
     * Returns the unique ID of this model — the FieldSigID in the canonicalizer.
     * The signature table and the model table share one dense ID space, so this ID
     * resolves both the signature and the model.
     */
    public getId(): number {
        return this.fieldSigID;
    }

    /**
     * Returns an array of statements used for initialization.
     * @returns An array of statements used for initialization.
     */
    public getInitializer(): Stmt[] {
        const current = this.initializer;
        if (current === undefined) {
            return EMPTY_STMTS;
        }
        return Array.isArray(current) ? current : [current];
    }

    /** @internal Appends statements to the initializer, promoting the inline single entry on demand. */
    public addInitializerStmts(stmts: Stmt[]): void {
        if (stmts.length === 0) {
            return;
        }
        const current = this.initializer;
        if (current === undefined) {
            this.initializer = stmts.length === 1 ? stmts[0] : stmts.slice();
        } else if (Array.isArray(current)) {
            current.push(...stmts);
        } else {
            this.initializer = [current, ...stmts];
        }
    }

    public setInitializer(initializer: Stmt | Stmt[]): void {
        if (!Array.isArray(initializer)) {
            this.initializer = initializer;
            return;
        }
        if (initializer.length === 0) {
            this.initializer = undefined;
        } else if (initializer.length === 1) {
            this.initializer = initializer[0];
        } else {
            this.initializer = initializer;
        }
    }

    /** @internal Reclaims redundant memory occupied by this field once it is fully built. */
    public compactOccupiedMemory(): void {
        const current = this.initializer;
        if (current !== undefined && Array.isArray(current) && current.length > 0) {
            this.initializer = current.slice();
        }
    }

    public setQuestionToken(questionToken: boolean): void {
        if (questionToken) {
            this.addTag(BaseModelTag.QUESTION_TOKEN);
        } else {
            this.removeTag(BaseModelTag.QUESTION_TOKEN);
        }
    }

    public setExclamationToken(exclamationToken: boolean): void {
        if (exclamationToken) {
            this.addTag(BaseModelTag.EXCLAMATION_TOKEN);
        } else {
            this.removeTag(BaseModelTag.EXCLAMATION_TOKEN);
        }
    }

    public getQuestionToken(): boolean {
        return this.containsTag(BaseModelTag.QUESTION_TOKEN);
    }

    public getExclamationToken(): boolean {
        return this.containsTag(BaseModelTag.EXCLAMATION_TOKEN);
    }

    /**
     * @deprecated Since version 1.0.91. Use setOriginFullPosition() instead.
     * @param position - The LineColPosition to set.
     */
    public setOriginPosition(position: LineColPosition): void {
        const packed = setLineCol(position.getLineNo(), position.getColNo());
        this.originFirstPacked = packed;
        this.originLastPacked = packed;
    }

    /**
     * @deprecated Since version 1.0.91. Use getOriginFullPosition() instead.
     * @returns The original position of the field at source code.
     */
    public getOriginPosition(): LineColPosition {
        if (this.originFirstPacked === undefined) {
            return LineColPosition.DEFAULT;
        }
        return new LineColPosition(getLineNo(this.originFirstPacked), getColNo(this.originFirstPacked));
    }

    /**
     * Sets the full position of this field in the source file.
     * @param position - The full position in the source code to set.
     */
    public setOriginFullPosition(position: FullPosition): void {
        this.originFirstPacked = position.getFirstPacked();
        this.originLastPacked = position.getLastPacked();
    }

    /**
     * Returns the full position (start/end line/col) of this field in the source file.
     * @returns The full position of this field in the source code.
     */
    public getOriginFullPosition(): FullPosition {
        const first = this.originFirstPacked;
        const last = this.originLastPacked;
        if (first === undefined || last === undefined) {
            return FullPosition.DEFAULT;
        }
        return FullPosition.fromPacked(first, last);
    }

    /** @internal Raw packed line/col word of the field start. */
    public getOriginFirstPacked(): LineCol | undefined {
        return this.originFirstPacked;
    }

    /** @internal Raw packed line/col word of the field end. */
    public getOriginLastPacked(): LineCol | undefined {
        return this.originLastPacked;
    }

    /** @internal Sets the origin span from raw packed line/col words. */
    public setOriginPositionPacked(first: LineCol, last: LineCol): void {
        this.originFirstPacked = first;
        this.originLastPacked = last;
    }

    public validate(): ArkError {
        return this.validateFields(['declaringClassID', 'fieldSigID']);
    }

    // For class field, it is default public if there is not any access modify
    public isPublic(): boolean {
        if (
            !this.containsModifier(ModifierType.PUBLIC) &&
            !this.containsModifier(ModifierType.PRIVATE) &&
            !this.containsModifier(ModifierType.PROTECTED) &&
            (this.getDeclaringArkClass().getCategory() === ClassCategory.CLASS ||
                this.getDeclaringArkClass().getCategory() === ClassCategory.INTERFACE ||
                this.getDeclaringArkClass().getCategory() === ClassCategory.OBJECT)
        ) {
            return true;
        }
        return this.containsModifier(ModifierType.PUBLIC);
    }

    public clearAllReferences(): void {
        this.initializer = undefined;
        this.declaringClassID = -1;
        this.clearSourceCode();
    }
}
