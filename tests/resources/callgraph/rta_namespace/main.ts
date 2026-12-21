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

namespace A {
    export class Base {
        greet(): void {
        }
    }

    export class Impl extends Base {
        greet(): void {
        }
    }
}

namespace B {
    export class Base {
        greet(): void {
        }
    }

    export class Impl extends Base {
        greet(): void {
        }
    }
}

function useA(base: A.Base): void {
    base.greet();
}

function useB(base: B.Base): void {
    base.greet();
}

function main(): void {
    useA(new A.Impl());
    useB(new B.Impl());
}
