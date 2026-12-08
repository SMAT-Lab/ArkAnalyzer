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

import type { Stmt } from './Stmt';
import { ClassType, forEachHeldTypeID, FunctionType, Type, internChild, resolveChild, UnknownType } from './Type';
import { EMPTY_STMTS, EMPTY_VALUES, Value } from './Value';
import { TypeInference } from '../common/TypeInference';
import { ArkExport, ExportType } from '../model/ArkExport';
import { LocalSignature, MethodSignature } from '../model/ArkSignature';
import { NAME_PREFIX } from '../common/Const';
import { ModifierType } from '../model/ArkBaseModel';
import { ArkMethod } from '../model/ArkMethod';
import { ModelUtils } from '../common/ModelUtils';
import { THIS_NAME } from '../common/TSConst';
import { TypeUtils } from '../../utils/TypeUtils';
import { SignatureCanonicalizerRegistry as Registry } from '../common/SignatureCanonicalizerRegistry';

/**
 * Shared frozen empty Local list, used by `ArkPhiExpr` when it has no arguments.
 * Frozen: any mutation attempt throws instead of leaking into every consumer.
 */
export const EMPTY_LOCALS: Local[] = Object.freeze([]) as unknown as Local[];

/**
 * @category core/base
 */
export class Local implements Value, ArkExport {
    private name: string;
    private typeID: number = UnknownType.getInstanceID();

    private originalValue: Value | null;

    private declaringStmt: Stmt | null;
    private _usedStmts?: Stmt[] | Stmt;
    private signature?: LocalSignature;
    private constFlag?: boolean;

    constructor(name: string, type?: Type);
    constructor(name: string, typeID?: number);
    constructor(name: string, typeOrID?: Type | number) {
        this.name = Registry.internString(name);
        this.originalValue = null;
        this.declaringStmt = null;
        if (typeOrID === undefined) {
            return;
        }
        if (typeof typeOrID === 'number') {
            this.typeID = typeOrID;
        } else {
            this.typeID = internChild(typeOrID);
        }
    }

    public inferType(arkMethod: ArkMethod): Local {
        if (this.name === THIS_NAME && this.typeID === UnknownType.getInstanceID()) {
            const declaringArkClass = arkMethod.getDeclaringArkClass();
            this.typeID = ClassType.getOrCreate(declaringArkClass.getSignature(), declaringArkClass.getRealTypeIDs());
        } else if (!this.name.startsWith(NAME_PREFIX) && TypeUtils.isUnclear(this.getTypeID())) {
            const typeID = TypeInference.inferBaseTypeID(this.name, arkMethod.getDeclaringArkClass()) ??
                ModelUtils.findDeclaredLocalTypeID(this.name, arkMethod);
            if (typeID != null) {
                this.typeID = typeID;
            }
        }
        const currentType = this.getType();
        if (currentType instanceof FunctionType) {
            currentType
                .getMethodSignature()
                .getMethodSubSignature()
                .getParameters()
                .forEach(p => TypeInference.inferParameterType(p, arkMethod));
            TypeInference.inferSignatureReturnType(currentType.getMethodSignature(), arkMethod);
        }
        return this;
    }

    /** Returns the name of local value. */
    public getName(): string {
        return this.name;
    }

    public setName(name: string): void {
        this.name = Registry.internString(name);
    }

    /**
     * Returns the type of this local.
     * @returns The type of this local.
     */
    public getType(): Type {
        return resolveChild(this.typeID);
    }

    public getTypeID(): number {
        return this.typeID;
    }

    public setType(newType: Type): void {
        this.typeID = internChild(newType);
    }

    public setTypeID(id: number): void {
        this.typeID = id;
    }

    /** @internal */
    public forEachHeldTypeID(fn: (id: number) => void): void {
        forEachHeldTypeID(this.typeID, fn);
    }

    public getOriginalValue(): Value | null {
        return this.originalValue;
    }

    public setOriginalValue(originalValue: Value): void {
        this.originalValue = originalValue;
    }

    /**
     * Returns the declaring statement, which may also be a **null**.
     * For example, if the code snippet in a function is `let dd = cc + 5;` where `cc` is a **number**
     * and `dd` is not defined before, then the declaring statemet of local `dd`:
     * - its **string** text is "dd = cc + 5".
     * - the **strings** of right operand and left operand are "cc + 5" and "dd", respectively.
     * - three values are used in this statement: `cc + 5` (i.e., a normal binary operation expression), `cc` (a local), and `5` (a constant), respectively.
     * @returns The declaring statement (maybe a **null**) of the local.
     * @example
     * 1. get the statement that defines the local for the first time.

     ```typescript
     let stmt = local.getDeclaringStmt();
     if (stmt !== null) {
     ...
     }
     ```
     */
    public getDeclaringStmt(): Stmt | null {
        return this.declaringStmt;
    }

    public setDeclaringStmt(declaringStmt: Stmt): void {
        this.declaringStmt = declaringStmt;
    }

    /**
     * Returns an **array** of values which are contained in this local.
     * @returns An **array** of values used by this local.
     */
    public getUses(acc?: Value[]): Value[] {
        return acc ?? EMPTY_VALUES;
    }

    public addUsedStmt(usedStmt: Stmt): void {
        const current = this._usedStmts;
        if (current === undefined) {
            this._usedStmts = usedStmt;
            return;
        }
        if (Array.isArray(current)) {
            current.push(usedStmt);
            return;
        }
        this._usedStmts = [current, usedStmt];
    }

    /**
     * The statements using this local, exposed as a property so that consumers reading the field
     * directly keep seeing an array; same value as {@link getUsedStmts}.
     * @deprecated 该属性已无调用方，请改用 {@link getUsedStmts}。
     */
    public get usedStmts(): Stmt[] {
        return this.getUsedStmts();
    }

    /**
     * Returns an array of statements used by the local, i.e., the statements in which the local participate.
     * For example, if the code snippet is `let dd = cc + 5;` where `cc` is a local and `cc` only appears once,
     * then the length of **array** returned is 1 and `Stmts[0]` will be same as the example described
     * in the `Local.getDeclaringStmt()`.
     * The first {@link addUsedStmt} stores the statement directly; the backing list is allocated when a
     * second statement is added. A local nobody uses yields the shared read-only empty array.
     * @returns An array of statements used by the local.
     */
    public getUsedStmts(): Stmt[] {
        const current = this._usedStmts;
        if (current === undefined) {
            return EMPTY_STMTS;
        }
        return Array.isArray(current) ? current : [current];
    }

    /** @internal Reclaims redundant memory occupied by this local once it is fully built. */
    public compactOccupiedMemory(): void {
        const current = this._usedStmts;
        if (current !== undefined && Array.isArray(current) && current.length > 0) {
            this._usedStmts = current.slice();
        }
    }

    /**
     * Get a string of local name in Local
     * @returns The string of local name.
     * @example
     * 1. get a name string.

     ```typescript
     for (const value of stmt.getUses()) {
     const name = value.toString();
     ...
     }
     ```
     */
    public toString(): string {
        return this.getName();
    }

    public getExportType(): ExportType {
        return ExportType.LOCAL;
    }

    public getModifiers(): number {
        return 0;
    }

    public containsModifier(modifierType: ModifierType): boolean {
        if (modifierType === ModifierType.CONST) {
            return this.getConstFlag();
        }
        return false;
    }

    public getSignature(): LocalSignature {
        return this.signature ?? new LocalSignature(this.name, MethodSignature.DEFAULT);
    }

    public setSignature(signature: LocalSignature): void {
        this.signature = signature;
    }

    public getConstFlag(): boolean {
        if (!this.constFlag) {
            return false;
        }
        return this.constFlag;
    }

    public setConstFlag(newConstFlag: boolean): void {
        this.constFlag = newConstFlag;
    }
}
