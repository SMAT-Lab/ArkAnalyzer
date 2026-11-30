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

import { describe, expect, it } from 'vitest';
import { ArkReturnVoidStmt, BasicBlock, Cfg, Stmt } from '../../../../src';

describe('Stmt.block stamping by BasicBlock mutations', () => {
    it('addStmt stamps the owning block', () => {
        const bb = new BasicBlock();
        const stmt = new ArkReturnVoidStmt();
        bb.addStmt(stmt);
        expect(stmt.block).toBe(bb);
    });

    it('addHead stamps single stmt and stmt array', () => {
        const bb = new BasicBlock();
        const a = new ArkReturnVoidStmt();
        const b = new ArkReturnVoidStmt();
        const c = new ArkReturnVoidStmt();
        bb.addHead(a);
        bb.addHead([b, c]);
        expect([a, b, c].every(stmt => stmt.block === bb)).toBe(true);
    });

    it('addTail stamps single stmt and stmt array', () => {
        const bb = new BasicBlock();
        const a = new ArkReturnVoidStmt();
        const b = new ArkReturnVoidStmt();
        bb.addTail(a);
        bb.addTail([b]);
        expect(a.block).toBe(bb);
        expect(b.block).toBe(bb);
    });

    it('insertAfter/insertBefore stamp the inserted stmts', () => {
        const bb = new BasicBlock();
        const anchor = new ArkReturnVoidStmt();
        const after = new ArkReturnVoidStmt();
        const before1 = new ArkReturnVoidStmt();
        const before2 = new ArkReturnVoidStmt();
        bb.addStmt(anchor);

        bb.insertAfter(after, anchor);
        bb.insertBefore([before1, before2], anchor);

        expect(after.block).toBe(bb);
        expect(before1.block).toBe(bb);
        expect(before2.block).toBe(bb);
    });

    it('remove/removeHead/removeTail clear the owning block', () => {
        const bb = new BasicBlock();
        const a = new ArkReturnVoidStmt();
        const b = new ArkReturnVoidStmt();
        const c = new ArkReturnVoidStmt();
        bb.addTail([a, b, c]);

        bb.remove(b);
        expect(b.block).toBeUndefined();

        bb.removeHead();
        expect(a.block).toBeUndefined();

        bb.removeTail();
        expect(c.block).toBeUndefined();
    });
});

describe('Cfg derives stmt membership from Stmt.block', () => {
    function buildCfg(): { cfg: Cfg; block: BasicBlock; startingStmt: Stmt } {
        const cfg = new Cfg();
        const block = new BasicBlock();
        const startingStmt = new ArkReturnVoidStmt();
        block.addStmt(startingStmt);
        block.addStmt(new ArkReturnVoidStmt());
        cfg.addBlock(block);
        cfg.setStartingStmt(startingStmt);
        return { cfg, block, startingStmt };
    }

    it('getStartingBlock returns the block stamped on the starting stmt', () => {
        const { cfg, block } = buildCfg();
        expect(cfg.getStartingBlock()).toBe(block);
    });

    it('insertBefore/insertAfter locate the block via Stmt.block', () => {
        const { cfg, startingStmt } = buildCfg();
        const before = new ArkReturnVoidStmt();
        const after = new ArkReturnVoidStmt();

        expect(cfg.insertBefore(before, startingStmt)).toBe(1);
        expect(cfg.insertAfter(after, startingStmt)).toBe(1);
        expect(before.block).toBe(startingStmt.block);
        expect(after.block).toBe(startingStmt.block);
    });

    it('insertAfter returns 0 for an orphan stmt', () => {
        const { cfg } = buildCfg();
        expect(cfg.insertAfter(new ArkReturnVoidStmt(), new ArkReturnVoidStmt())).toBe(0);
    });

    it('remove clears the stmt block through BasicBlock.remove', () => {
        const { cfg, block, startingStmt } = buildCfg();
        const target = block.getStmts()[1];
        cfg.remove(target);
        expect(target.block).toBeUndefined();
        expect(block.getStmts()).not.toContain(target);
        expect(cfg.getStartingBlock()).toBe(block);
        expect(startingStmt.block).toBe(block);
    });
});

describe('Cfg.getStmtToBlock lazy derived view', () => {
    function buildCfg(): { cfg: Cfg; block: BasicBlock; startingStmt: Stmt } {
        const cfg = new Cfg();
        const block = new BasicBlock();
        const startingStmt = new ArkReturnVoidStmt();
        block.addStmt(startingStmt);
        cfg.addBlock(block);
        cfg.setStartingStmt(startingStmt);
        return { cfg, block, startingStmt };
    }

    it('builds the map on first call and caches it while unchanged', () => {
        const { cfg, block, startingStmt } = buildCfg();
        const first = cfg.getStmtToBlock();
        expect(first.size).toBe(1);
        expect(first.get(startingStmt)).toBe(block);
        expect(cfg.getStmtToBlock()).toBe(first);
    });

    it('invalidates the cache after mutation and rebuilds a new map', () => {
        const { cfg, startingStmt } = buildCfg();
        const oldView = cfg.getStmtToBlock();
        const inserted = new ArkReturnVoidStmt();

        cfg.insertAfter(inserted, startingStmt);
        const newView = cfg.getStmtToBlock();

        expect(newView).not.toBe(oldView);
        expect(newView.has(inserted)).toBe(true);
        expect(oldView.has(inserted)).toBe(false);
    });

    it('reflects removal in the rebuilt map', () => {
        const { cfg, block } = buildCfg();
        const removed = new ArkReturnVoidStmt();
        block.addStmt(removed);
        cfg.getStmtToBlock();

        cfg.remove(removed);
        const rebuilt = cfg.getStmtToBlock();
        expect(rebuilt.has(removed)).toBe(false);
    });

    it('setBlocks stamps stmts even when reset flag is false', () => {
        const { cfg, block, startingStmt } = buildCfg();
        const other = new BasicBlock();
        other.addStmt(startingStmt);
        expect(startingStmt.block).toBe(other);

        cfg.setBlocks(new Set([block]), false);
        expect(startingStmt.block).toBe(block);
        expect(cfg.getStmtToBlock().get(startingStmt)).toBe(block);
    });
});
