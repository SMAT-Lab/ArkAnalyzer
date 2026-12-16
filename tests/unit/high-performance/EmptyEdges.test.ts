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

describe('shared empty edges and def-use chains', () => {
    it('blocks without edges share the same frozen empty lists', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();

        expect(a.getPredecessors()).toBe(b.getPredecessors());
        expect(a.getSuccessors()).toBe(b.getSuccessors());
        expect(Object.isFrozen(a.getPredecessors())).toBe(true);
        expect(Object.isFrozen(a.getSuccessors())).toBe(true);
        expect(() => a.getPredecessors().push(b)).toThrow(TypeError);
        expect(() => a.getSuccessors().push(b)).toThrow(TypeError);
    });

    it('adding an edge detaches from the shared empty and removal falls back', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();

        a.addPredecessorBlock(b);
        a.addSuccessorBlock(b);
        expect(a.getPredecessors()).not.toBe(b.getPredecessors());
        expect(a.getPredecessors()).toEqual([b]);
        expect(a.getSuccessors()).toEqual([b]);

        expect(a.removePredecessorBlock(b)).toBe(true);
        expect(a.removeSuccessorBlock(b)).toBe(true);
        expect(a.getPredecessors()).toBe(b.getPredecessors());
        expect(a.getSuccessors()).toBe(b.getSuccessors());
    });

    it('multiple cfgs share one frozen empty def-use list', () => {
        const c1 = new Cfg();
        const c2 = new Cfg();

        expect(c1.getDefUseChains()).toBe(c2.getDefUseChains());
        expect(Object.isFrozen(c1.getDefUseChains())).toBe(true);
        expect(() => c1.getDefUseChains().push(null as never)).toThrow(TypeError);
    });

    it('lazy edge APIs support bulk/insert/replace/clear', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();
        const d = new BasicBlock();

        a.addPredecessorBlocks([b, c]);
        expect(a.getPredecessors()).toEqual([b, c]);

        a.replacePredecessors(1, [d]);
        expect(a.getPredecessors()).toEqual([d, c]);

        expect(a.removePredecessorBlockAt(0)).toBe(true);
        expect(a.getPredecessors()).toEqual([c]);

        a.addSuccessorBlock(b);
        a.prependSuccessorBlock(c);
        expect(a.getSuccessors()).toEqual([c, b]);

        a.clearSuccessors();
        expect(a.getSuccessors().length).toBe(0);
    });
});
