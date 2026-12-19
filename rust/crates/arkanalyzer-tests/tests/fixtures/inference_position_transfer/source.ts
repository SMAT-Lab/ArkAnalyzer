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

class Base {
    seed: number = 1;
    pivot: number = 2;
    static tag: number = 3;

    constructor(seed: number) {
        this.seed = seed;
    }

    static scale(x: number): number {
        return x * 2;
    }

    static get factor(): number {
        return 3;
    }

    get value(): number {
        return this.pivot;
    }

    set value(next: number) {
        this.pivot = next;
    }

    double(x: number): number {
        return x * 2;
    }
}

function double(x: number): number {
    return x + x;
}

class Holder {
    fn: (x: number) => number = double;

    call(n: number): number {
        return this.fn(n);
    }
}

function callBase(base: Base, n: number): number {
    let a = base.value;
    base.value = n;
    let b = base.scale(n);
    let c = Base.scale(n);
    let d = Base.factor;
    let e = base.double(n);
    let f = base.fn;
    return a + b + c + d + e + f;
}

class Child extends Base {
    constructor(seed: number) {
        super(seed + 1);
    }
}

function cond(flag: boolean, n: number): number {
    if (flag != 0) {
        return n;
    }
    return 0;
}
