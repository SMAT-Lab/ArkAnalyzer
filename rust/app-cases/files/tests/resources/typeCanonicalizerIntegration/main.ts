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

class Container<T> {
    value: T;

    constructor(v: T) {
        this.value = v;
    }
}

function useArrayA(): void {
    let a: number[] = [1, 2, 3];
    console.log(a.length);
}

function useArrayB(): void {
    let b: number[] = [4, 5, 6];
    console.log(b.length);
}

function useGenericA(): Container<number> {
    let ca: Container<number> = new Container<number>(1);
    return ca;
}

function useGenericB(): Container<number> {
    let cb: Container<number> = new Container<number>(2);
    return cb;
}

function useGenericC(): Container<string> {
    let cc: Container<string> = new Container<string>('x');
    return cc;
}
