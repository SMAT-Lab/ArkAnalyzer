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

class Foo {
    x: number = 1;
}

class Box {
    arr: Foo[] = [];
}

function getFirst(arr: Foo[]): Foo {
    return arr[0];
}

function main(): Foo {
    let box = new Box();
    box.arr = [new Foo()];
    let a: Foo = box.arr[0];
    return a;
}

main();

function nested(): Foo {
    let nestedArr: Foo[][] = [[new Foo()]];
    let a: Foo = nestedArr[0][0];
    return a;
}

nested();
