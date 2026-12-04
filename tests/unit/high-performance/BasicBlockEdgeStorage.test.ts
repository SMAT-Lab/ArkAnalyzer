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
import { BasicBlock } from '../../../src';

function rawField(target: object, key: string): unknown {
    return (target as unknown as Record<string, unknown>)[key];
}

describe('BasicBlock edge storage compaction', () => {
    it('stores a single predecessor/successor inline and promotes on the second add', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();

        a.addPredecessorBlock(b);
        expect(rawField(a, 'predecessorBlocks')).toBe(b);
        expect(a.getPredecessors()).toEqual([b]);

        a.addPredecessorBlock(c);
        expect(Array.isArray(rawField(a, 'predecessorBlocks'))).toBe(true);
        expect(a.getPredecessors()).toEqual([b, c]);

        a.addSuccessorBlock(b);
        expect(rawField(a, 'successorBlocks')).toBe(b);
        a.addSuccessorBlock(c);
        expect(Array.isArray(rawField(a, 'successorBlocks'))).toBe(true);
        expect(a.getSuccessors()).toEqual([b, c]);
    });

    it('downgrades back to single value and then to undefined on removal', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();

        a.addPredecessorBlock(b);
        a.addPredecessorBlock(c);
        expect(a.removePredecessorBlock(b)).toBe(true);
        expect(rawField(a, 'predecessorBlocks')).toBe(c);
        expect(a.removePredecessorBlock(c)).toBe(true);
        expect(rawField(a, 'predecessorBlocks')).toBeUndefined();
        expect(a.getPredecessors().length).toBe(0);

        a.addSuccessorBlock(b);
        a.addSuccessorBlock(c);
        expect(a.removeSuccessorBlock(c)).toBe(true);
        expect(rawField(a, 'successorBlocks')).toBe(b);
        expect(a.removeSuccessorBlock(b)).toBe(true);
        expect(rawField(a, 'successorBlocks')).toBeUndefined();
    });

    it('removePredecessorBlockAt supports inline and array forms', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();

        a.addPredecessorBlock(b);
        expect(a.removePredecessorBlockAt(1)).toBe(false);
        expect(a.removePredecessorBlockAt(0)).toBe(true);
        expect(rawField(a, 'predecessorBlocks')).toBeUndefined();

        a.addPredecessorBlock(b);
        a.addPredecessorBlock(c);
        expect(a.removePredecessorBlockAt(0)).toBe(true);
        expect(rawField(a, 'predecessorBlocks')).toBe(c);
    });

    it('addPredecessorBlocks stores inline for one and copies for many', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();

        a.addPredecessorBlocks([b]);
        expect(rawField(a, 'predecessorBlocks')).toBe(b);

        const inputTwo = [b, c];
        a.addPredecessorBlocks(inputTwo);
        expect(a.getPredecessors()).toEqual([b, b, c]);
        inputTwo.push(new BasicBlock());
        expect(a.getPredecessors()).toEqual([b, b, c]);
    });

    it('prependSuccessorBlock handles inline and array forms', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();
        const d = new BasicBlock();

        a.addSuccessorBlock(b);
        a.prependSuccessorBlock(c);
        expect(a.getSuccessors()).toEqual([c, b]);
        a.prependSuccessorBlock(d);
        expect(a.getSuccessors()).toEqual([d, c, b]);
    });

    it('setPredecessorBlock/setSuccessorBlock inline only allows index 0', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();

        a.addPredecessorBlock(b);
        expect(a.setPredecessorBlock(1, c)).toBe(false);
        expect(a.setPredecessorBlock(0, c)).toBe(true);
        expect(rawField(a, 'predecessorBlocks')).toBe(c);

        a.addSuccessorBlock(b);
        expect(a.setSuccessorBlock(1, c)).toBe(false);
        expect(a.setSuccessorBlock(0, c)).toBe(true);
        expect(rawField(a, 'successorBlocks')).toBe(c);
    });

    it('replacePredecessors rewrites inline and array forms', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();
        const c = new BasicBlock();
        const d = new BasicBlock();

        a.addPredecessorBlock(b);
        a.replacePredecessors(1, [c]);
        expect(rawField(a, 'predecessorBlocks')).toBe(c);

        a.addPredecessorBlock(d);
        a.replacePredecessors(2, [b, c]);
        expect(a.getPredecessors()).toEqual([b, c]);
    });

    it('clearSuccessors resets both inline and array forms', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();

        a.addSuccessorBlock(b);
        a.clearSuccessors();
        expect(rawField(a, 'successorBlocks')).toBeUndefined();
        expect(a.getSuccessors().length).toBe(0);

        a.addSuccessorBlock(b);
        a.addSuccessorBlock(new BasicBlock());
        a.clearSuccessors();
        expect(rawField(a, 'successorBlocks')).toBeUndefined();
    });

    it('compactOccupiedMemory downgrades single-element arrays', () => {
        const a = new BasicBlock();
        const b = new BasicBlock();

        a.addPredecessorBlock(b);
        a.addPredecessorBlock(new BasicBlock());
        (rawField(a, 'predecessorBlocks') as BasicBlock[]).splice(1, 1);
        expect(Array.isArray(rawField(a, 'predecessorBlocks'))).toBe(true);

        a.compactOccupiedMemory();
        expect(rawField(a, 'predecessorBlocks')).toBe(b);
    });
});
