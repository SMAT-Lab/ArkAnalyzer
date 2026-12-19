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

class Box {
    value: number = 0;

    set(v: number): void {
        this.value = v;
    }
}

class Point {
    constructor(public x: number = 0) {}
}

function helper(x: number): number {
    return x + 1;
}

function demo(flag: boolean, input: number): number {
    const box = new Box();
    let total = input;
    box.set(total);
    total = helper(total);
    if (flag) {
        total = total + 1;
    } else {
        total = total - 1;
    }
    try {
        if (total < 0) {
            throw new Error("negative");
        }
    } catch (e) {
        total = 0;
    }
    return total;
}
