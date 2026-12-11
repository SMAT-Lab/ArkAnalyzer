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

/**
 * 保留逐个 pop 清空，而不是 `array.length = 0`：置零会丢弃 V8 数组的底层存储，复用方每次重新填充都要重新扩容分配；pop 则保留 backing store 供下一轮直接复用。
 * 数组长期存活且反复清空/填充时，这一差异会放大成明显的 GC 与分配开销（实测 length=0 的 Scavenge 次数可达逐个 pop 的 12 倍）。
 */
export function clearArray<T>(array: T[]): void {
    while (array.length > 0) {
        array.pop();
    }
}

/**
 * 高性能数组复用装饰器：在方法执行前清空共享数组。
 *
 * 适用于复用同一个 scratch 数组、又不想在上次调用的残留数据上继续追加的场景：
 * 进入方法前清空 `array`（保留底层存储复用），再以原 `this`/参数调用原方法并原样返回结果。
 *
 * 注意：单独使用时，方法返回后不会清空；若希望退出后也清空（包括异常路径），请叠加 `@ClearArrayAfter`。
 *
 * @param array 需要复用的共享数组（不要传每次新建的临时数组）
 * @example
 * - 单独使用：@ClearArrayBefore(scratch) function foo() {}
 * - 叠加使用：@ClearArrayBefore(scratch) @ClearArrayAfter(scratch) function foo() {}
 */
export function ClearArrayBefore<T>(array: T[]) {
    return function (_target: object, _propertyKey: string | symbol, descriptor: PropertyDescriptor): void {
        const originalMethod = descriptor.value as (...args: unknown[]) => unknown;
        descriptor.value = function (this: unknown, ...args: unknown[]): unknown {
            clearArray(array);
            return originalMethod.apply(this, args);
        };
    };
}

/**
 * 高性能数组复用装饰器：在方法执行后清空共享数组。
 *
 * 适用于复用同一个 scratch 数组的高频调用场景：方法结束（包括提前返回、抛异常）后清空 `array`，
 * 避免把上一次的引用/数据带到下一次调用，同时保留底层存储供后续复用，减少重新分配与 GC。
 *
 * 注意：只负责“退出后清空”，不保证进入时是空的；若调用方可能留下脏数据，
 * 请叠加 `@ClearArrayBefore`。
 *
 * @param array 需要复用的共享数组（不要传每次新建的临时数组）
 * @example
 * - 单独使用：@ClearArrayAfter(scratch) function foo() {}
 * - 与 Before 叠加：@ClearArrayBefore(scratch) @ClearArrayAfter(scratch) function foo() {}
 */
export function ClearArrayAfter<T>(array: T[]) {
    return function (_target: object, _propertyKey: string | symbol, descriptor: PropertyDescriptor): void {
        const originalMethod = descriptor.value as (...args: unknown[]) => unknown;
        descriptor.value = function (this: unknown, ...args: unknown[]): unknown {
            try {
                return originalMethod.apply(this, args);
            } finally {
                clearArray(array);
            }
        };
    };
}
