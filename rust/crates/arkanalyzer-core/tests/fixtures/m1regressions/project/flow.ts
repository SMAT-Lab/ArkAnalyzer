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

export class Box {
    value: number = 0;

    read(): number {
        return this.value;
    }
}

export function combine(box: Box): number {
    const first = box.read();
    const second = first + 1;
    box.value = second;
    return box.value;
}

export function cross(box: Box, flag: boolean): number {
    if (flag) {
        box.value = 1;
    }
    return box.read();
}
