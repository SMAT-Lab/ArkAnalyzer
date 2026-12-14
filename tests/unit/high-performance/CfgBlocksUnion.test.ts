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
import { BasicBlock, Cfg } from '../../../src';
import { EMPTY_STMTS } from '../../../src/core/base/Value';
import { CompactSet } from '../../../src/utils/HighPerfUtils/CompactSet';

function rawBlocks(cfg: Cfg): unknown {
    return (cfg as unknown as Record<string, unknown>).blocks;
}

describe('Cfg blocks single-entry union storage', () => {
    it('exposes an empty view before any block is added', () => {
        const cfg = new Cfg();
        expect(rawBlocks(cfg)).toBeUndefined();
        expect(cfg.getBlockSize()).toBe(0);
        expect(Array.from(cfg.getBlocks())).toEqual([]);
        expect(cfg.getBlocks().size).toBe(0);
        expect(cfg.hasBlock(new BasicBlock(0))).toBe(false);
    });

    it('returns the shared frozen stmts array for an empty cfg', () => {
        const cfg = new Cfg();
        expect(cfg.getStmts()).toBe(EMPTY_STMTS);
        expect(Object.isFrozen(cfg.getStmts())).toBe(true);
    });

    it('stores a single block directly', () => {
        const cfg = new Cfg();
        const block = new BasicBlock(0);
        cfg.addBlock(block);
        expect(rawBlocks(cfg)).toBe(block);
        expect(cfg.getBlockSize()).toBe(1);
        expect(cfg.hasBlock(block)).toBe(true);
        expect(Array.from(cfg.getBlocks())).toEqual([block]);
        expect(cfg.getBlocks()).toEqual(new Set([block]));
    });

    it('upgrades to a CompactSet for the second block', () => {
        const cfg = new Cfg();
        const first = new BasicBlock(0);
        const second = new BasicBlock(1);
        cfg.addBlock(first);
        cfg.addBlock(second);
        expect(rawBlocks(cfg) instanceof CompactSet).toBe(true);
        expect(cfg.getBlockSize()).toBe(2);
        expect(Array.from(cfg.getBlocks())).toEqual([first, second]);
        expect(cfg.getBlocks() instanceof Set).toBe(true);
    });

    it('setBlocks normalizes empty/single/multiple forms', () => {
        const cfg = new Cfg();
        const first = new BasicBlock(0);
        const second = new BasicBlock(1);

        cfg.setBlocks(new Set([first]));
        expect(rawBlocks(cfg)).toBe(first);

        cfg.setBlocks(new Set([first, second]));
        expect(rawBlocks(cfg) instanceof CompactSet).toBe(true);

        cfg.setBlocks(new Set());
        expect(rawBlocks(cfg)).toBeUndefined();
    });

    it('forEachBlock supports early stop', () => {
        const cfg = new Cfg();
        const first = new BasicBlock(0);
        const second = new BasicBlock(1);
        cfg.addBlock(first);
        cfg.addBlock(second);

        const visited: BasicBlock[] = [];
        cfg.forEachBlock(block => {
            visited.push(block);
            return false;
        });
        expect(visited).toEqual([first]);
    });
});
