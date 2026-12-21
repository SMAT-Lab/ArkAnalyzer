/*
 * Copyright (c) 2024 Huawei Device Co., Ltd.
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

export function sumTo(limit: number): number {
    let total = 0;
    let i = 0;
    while (i < limit) {
        total = total + i;
        i = i + 1;
    }
    return total;
}

export function countEven(limit: number): number {
    let count = 0;
    for (let i = 0; i < limit; i = i + 1) {
        if (i % 2 === 0) {
            count = count + 1;
        }
    }
    return count;
}
