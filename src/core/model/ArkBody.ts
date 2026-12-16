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

import { Local } from '../base/Local';
import { GlobalRef } from '../base/Ref';
import { Cfg } from '../graph/Cfg';
import { AliasType, internChild, resolveChild } from '../base/Type';
import { Trap } from '../base/Trap';
import { Value } from '../base/Value';
import { ArkAliasTypeDefineStmt } from '../base/Stmt';
import { LocalSignature } from './ArkSignature';

const OPERAND_POSITIONS_POOL_MIN_SLOTS = 16;

export class ArkBody {
    private locals: Map<string, Local>;
    private usedGlobals?: Map<string, Value>;
    private cfg: Cfg;
    private aliasTypeMap?: Map<string, [number, ArkAliasTypeDefineStmt]>;
    private traps?: Trap | Trap[];
    /** @internal Body-level arena for packed operand positions; undefined until compacted. */
    private operandPositionsPool?: Int32Array;

    constructor(locals: Set<Local>, cfg: Cfg, aliasTypeMap?: Map<string, [AliasType, ArkAliasTypeDefineStmt]>, traps?: Trap | Trap[]) {
        this.cfg = cfg;
        if (aliasTypeMap !== undefined && aliasTypeMap.size > 0) {
            this.aliasTypeMap = new Map<string, [number, ArkAliasTypeDefineStmt]>();
            aliasTypeMap.forEach((entry, name) => {
                this.aliasTypeMap!.set(name, [internChild(entry[0]), entry[1]]);
            });
        }
        this.locals = new Map<string, Local>();
        locals.forEach(local => this.locals.set(local.getName(), local));
        if (traps === undefined) {
            this.traps = undefined;
        } else if (!Array.isArray(traps)) {
            this.traps = traps;
        } else if (traps.length === 0) {
            this.traps = undefined;
        } else if (traps.length === 1) {
            this.traps = traps[0];
        } else {
            this.traps = traps;
        }
    }

    public getLocals(): Map<string, Local> {
        return this.locals;
    }

    public setLocals(locals: Set<Local>): void {
        this.locals.clear();
        locals.forEach(local => this.locals.set(local.getName(), local));
    }

    public addLocal(name: string, local: Local): void {
        this.locals.set(name, local);
    }

    public getUsedGlobals(): Map<string, Value> | undefined {
        return this.usedGlobals;
    }

    public setUsedGlobals(globals: Map<string, Value>): void {
        this.usedGlobals = globals;
    }

    public getCfg(): Cfg {
        return this.cfg;
    }

    public setCfg(cfg: Cfg): void {
        this.cfg = cfg;
    }

    /** @internal Body-level operand positions arena; undefined when not pooled. */
    public getOperandPositionsPool(): Int32Array | undefined {
        return this.operandPositionsPool;
    }

    /**
     * @internal Pools per-statement operand position arrays into one body-level Int32Array.
     * Layout per record: [wordCount, first0, last0, first1, last1, ...]; slot 0 is reserved.
     */
    public compactAllStmtsOperandPositions(): void {
        if (this.operandPositionsPool !== undefined) {
            return;
        }
        const stmts = this.cfg.getStmts();
        let totalSlots = 0;
        for (const stmt of stmts) {
            const wordCount = stmt.getOperandPositionsPackedWordCount();
            totalSlots += wordCount > 0 ? wordCount + 1 : 0;
        }
        if (totalSlots < OPERAND_POSITIONS_POOL_MIN_SLOTS) {
            return;
        }
        const pool = new Int32Array(totalSlots + 1);
        let offset = 1;
        for (const stmt of stmts) {
            offset = stmt.compactOperandPositions(pool, offset);
        }
        this.operandPositionsPool = pool;
    }

    /** @internal Reclaims redundant memory occupied by this body once it is fully built. */
    public compactOccupiedMemory(): void {
        this.compactAllStmtsOperandPositions();
        for (const local of this.locals.values()) {
            local.compactOccupiedMemory();
        }
        const traps = this.traps;
        if (traps !== undefined) {
            if (Array.isArray(traps)) {
                for (const trap of traps) {
                    trap.compactOccupiedMemory();
                }
                if (traps.length === 0) {
                    this.traps = undefined;
                } else if (traps.length === 1) {
                    this.traps = traps[0];
                } else {
                    this.traps = traps.slice();
                }
            } else {
                traps.compactOccupiedMemory();
            }
        }
        this.cfg.compactOccupiedMemory();
        this.usedGlobals?.forEach(value => {
            if (value instanceof GlobalRef) {
                value.compactOccupiedMemory();
            }
        });
    }

    /**
     * @deprecated 内部已迁移至 {@link getAliasTypeMapIDs} 与 {@link setAliasType}；本方法返回实例视图副本，
     * 对返回值的写入不会同步到 ArkBody。
     */
    public getAliasTypeMap(): Map<string, [AliasType, ArkAliasTypeDefineStmt]> | undefined {
        if (this.aliasTypeMap === undefined) {
            return undefined;
        }
        const view = new Map<string, [AliasType, ArkAliasTypeDefineStmt]>();
        this.aliasTypeMap.forEach((entry, name) => {
            view.set(name, [resolveChild(entry[0]) as AliasType, entry[1]]);
        });
        return view;
    }

    public getAliasTypeMapIDs(): Map<string, [number, ArkAliasTypeDefineStmt]> | undefined {
        return this.aliasTypeMap;
    }

    public setAliasType(name: string, aliasTypeID: number, stmt: ArkAliasTypeDefineStmt): void {
        if (this.aliasTypeMap === undefined) {
            this.aliasTypeMap = new Map<string, [number, ArkAliasTypeDefineStmt]>();
        }
        this.aliasTypeMap.set(name, [aliasTypeID, stmt]);
    }

    public getAliasTypeByName(name: string): AliasType | null {
        const aliasTypeInfo = this.aliasTypeMap?.get(name);
        if (aliasTypeInfo) {
            return resolveChild(aliasTypeInfo[0]) as AliasType;
        }
        return null;
    }

    public getTraps(): Trap[] | undefined {
        const traps = this.traps;
        if (traps === undefined) {
            return undefined;
        }
        return Array.isArray(traps) ? traps : [traps];
    }

    public getExportLocalByName(name: string): Local | null {
        const local = this.locals?.get(name);
        if (local) {
            local.setSignature(new LocalSignature(name, this.cfg.getDeclaringMethod().getSignature()));
            return local;
        }
        return null;
    }

    public clearAllReferences(): void {
        this.locals.clear();
        this.usedGlobals = undefined;
        this.cfg = undefined as unknown as Cfg;
        this.aliasTypeMap = undefined;
        this.traps = undefined;
    }
}
