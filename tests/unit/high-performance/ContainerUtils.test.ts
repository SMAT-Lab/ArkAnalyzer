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
import { ClearArrayAfter, ClearArrayBefore, clearArray } from '../../../src/utils/HighPerfUtils/ContainerUtils';

class PopCountingArray<T> extends Array<T> {
    public popCount = 0;

    public override pop(): T | undefined {
        this.popCount++;
        return super.pop();
    }
}

describe('ContainerUtils', () => {
    it('clears arrays with pop', () => {
        const array = new PopCountingArray<number>();
        array.push(1, 2, 3);

        clearArray(array);

        expect(array).toHaveLength(0);
        expect(array.popCount).toBe(3);
    });

    it('ClearArrayBefore empties the array before the method runs', () => {
        const scratch: number[] = [];
        let observed = -1;

        class Probe {
            @ClearArrayBefore(scratch)
            public run(): void {
                observed = scratch.length;
            }
        }

        scratch.push(1, 2, 3);
        new Probe().run();

        expect(observed).toBe(0);
    });

    it('ClearArrayAfter empties the array after the method returns', () => {
        const scratch: number[] = [];

        class Probe {
            @ClearArrayAfter(scratch)
            public run(): number {
                scratch.push(1, 2);
                return scratch.length;
            }
        }

        expect(new Probe().run()).toBe(2);
        expect(scratch).toHaveLength(0);
    });

    it('ClearArrayAfter empties the array when the method throws', () => {
        const scratch: number[] = [];

        class Probe {
            @ClearArrayAfter(scratch)
            public run(): void {
                scratch.push(1);
                throw new Error('boom');
            }
        }

        expect(() => new Probe().run()).toThrow('boom');
        expect(scratch).toHaveLength(0);
    });

    it('forwards this, arguments and the return value', () => {
        const scratch: number[] = [];

        class Probe {
            private readonly base = 10;

            @ClearArrayAfter(scratch)
            public run(a: number, b: number): number {
                scratch.push(a, b);
                return this.base + a + b;
            }
        }

        expect(new Probe().run(1, 2)).toBe(13);
        expect(scratch).toHaveLength(0);
    });

    it('supports stacking before and after', () => {
        const scratch: number[] = [];
        const observed: number[] = [];

        class Probe {
            @ClearArrayBefore(scratch)
            @ClearArrayAfter(scratch)
            public run(): void {
                observed.push(scratch.length);
                scratch.push(1);
            }
        }

        scratch.push(1, 2, 3);
        new Probe().run();

        expect(observed).toEqual([0]);
        expect(scratch).toHaveLength(0);
    });
});
