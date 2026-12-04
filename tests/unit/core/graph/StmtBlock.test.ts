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
    it('constructor binds the provided cfg', () => {
        const cfg = new Cfg();
        const bb = new BasicBlock(7, cfg);
        expect(bb.getId()).toBe(7);
        expect(bb.getCfg()).toBe(cfg);
    });

    it('stmt constructor appends itself to the provided block', () => {
        const bb = new BasicBlock();
        const a = new ArkReturnVoidStmt(bb);
        const b = new ArkReturnVoidStmt(bb);
        expect(bb.getStmts()).toEqual([a, b]);
        expect(a.block).toBe(bb);
        expect(b.block).toBe(bb);
    });

    it('addStmt moves a stmt from its previous block without duplicating it', () => {
        const first = new BasicBlock();
        const second = new BasicBlock();
        const stmt = new ArkReturnVoidStmt(first);

        second.addStmt(stmt);
        expect(first.getStmts()).not.toContain(stmt);
        expect(second.getStmts()).toEqual([stmt]);
        expect(stmt.block).toBe(second);

        second.addStmt(stmt);
        expect(second.getStmts()).toEqual([stmt]);
    });

    it('addTail repositions an already-owned stmt instead of duplicating it', () => {
        const bb = new BasicBlock();
        const first = new ArkReturnVoidStmt(bb);
        const second = new ArkReturnVoidStmt(bb);

        bb.addTail(first);
        expect(bb.getStmts()).toEqual([second, first]);
    });

    it('insertBefore repositions an already-owned stmt', () => {
        const bb = new BasicBlock();
        const first = new ArkReturnVoidStmt(bb);
        const second = new ArkReturnVoidStmt(bb);
        const third = new ArkReturnVoidStmt(bb);

        bb.insertBefore(third, first);
        expect(bb.getStmts()).toEqual([third, first, second]);
    });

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

    it('remove/removeHead/removeTail keep the stale owning block', () => {
        const bb = new BasicBlock();
        const a = new ArkReturnVoidStmt();
        const b = new ArkReturnVoidStmt();
        const c = new ArkReturnVoidStmt();
        bb.addTail([a, b, c]);

        bb.remove(b);
        expect(b.block).toBe(bb);

        bb.removeHead();
        expect(a.block).toBe(bb);

        bb.removeTail();
        expect(c.block).toBe(bb);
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

    it('remove keeps the stale stmt block through BasicBlock.remove', () => {
        const { cfg, block, startingStmt } = buildCfg();
        const target = block.getStmts()[1];
        cfg.remove(target);
        expect(target.block).toBe(block);
        expect(block.getStmts()).not.toContain(target);
        expect(cfg.getStartingBlock()).toBe(block);
        expect(startingStmt.block).toBe(block);
    });
});

describe('Cfg owns BasicBlock.cfg and Stmt.getCfg is derived', () => {
    function buildCfg(): { cfg: Cfg; block: BasicBlock; startingStmt: Stmt } {
        const cfg = new Cfg();
        const block = new BasicBlock();
        const startingStmt = new ArkReturnVoidStmt();
        block.addStmt(startingStmt);
        cfg.addBlock(block);
        cfg.setStartingStmt(startingStmt);
        return { cfg, block, startingStmt };
    }

    it('addBlock binds the block to the cfg', () => {
        const { cfg, block } = buildCfg();
        expect(block.getCfg()).toBe(cfg);
    });

    it('stmt.getCfg is derived through Stmt.block and BasicBlock.cfg', () => {
        const { cfg, startingStmt } = buildCfg();
        expect(startingStmt.getCfg()).toBe(cfg);
    });

    it('a legacy stmt without block throws on getCfg until inserted', () => {
        const { cfg } = buildCfg();
        const stmt = new ArkReturnVoidStmt();
        expect(() => stmt.getCfg()).toThrow();

        cfg.insertAfter(stmt, cfg.getStartingStmt());
        expect(stmt.getCfg()).toBe(cfg);
    });

    it('removing a stmt keeps its stale block and derived cfg', () => {
        const { cfg, block } = buildCfg();
        const removed = new ArkReturnVoidStmt();
        block.addStmt(removed);
        expect(removed.getCfg()).toBe(cfg);

        cfg.remove(removed);
        expect(removed.block).toBe(block);
        expect(removed.getCfg()).toBe(cfg);
        expect(block.getStmts()).not.toContain(removed);
    });

    it('getStmtToBlock rebuilds a fresh map and reflects the current structure', () => {
        const { cfg, startingStmt } = buildCfg();
        const first = cfg.getStmtToBlock();
        const second = cfg.getStmtToBlock();
        expect(second).not.toBe(first);
        expect(second.get(startingStmt)).toBe(startingStmt.block);

        const inserted = new ArkReturnVoidStmt();
        cfg.insertAfter(inserted, startingStmt);
        const current = cfg.getStmtToBlock();
        expect(current.has(inserted)).toBe(true);
    });

    it('setBlocks binds blocks to the cfg and preserves stmt ownership', () => {
        const { cfg, startingStmt } = buildCfg();
        const replacement = new BasicBlock();
        replacement.addStmt(startingStmt);
        expect(startingStmt.block).toBe(replacement);

        cfg.setBlocks(new Set([replacement]), false);
        expect(startingStmt.block).toBe(replacement);
        expect(replacement.getCfg()).toBe(cfg);
        expect(startingStmt.getCfg()).toBe(cfg);
    });

    it('deprecated setCfg forwards to an unbound owning block', () => {
        const block = new BasicBlock();
        const stmt = new ArkReturnVoidStmt();
        block.addStmt(stmt);
        const cfg = new Cfg();

        stmt.setCfg(cfg);
        expect(block.getCfg()).toBe(cfg);
        expect(stmt.getCfg()).toBe(cfg);
    });
});
