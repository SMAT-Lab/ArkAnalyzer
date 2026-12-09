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

export function ClearArrayBefore<T>(array: T[]) {
    return function (_target: any, _propertyKey: string, descriptor: PropertyDescriptor): void {
        const originalMethod = descriptor.value;
        descriptor.value = function (this: any) {
            clearArray(array);
            return originalMethod.apply(this, arguments as any);
        };
    };
}

export function ClearArrayAfter<T>(array: T[]) {
    return function (_target: any, _propertyKey: string, descriptor: PropertyDescriptor): void {
        const originalMethod = descriptor.value;
        descriptor.value = function (this: any) {
            try {
                return originalMethod.apply(this, arguments as any);
            } finally {
                clearArray(array);
            }
        };
    };
}
