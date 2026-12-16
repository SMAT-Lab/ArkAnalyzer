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

export interface TopSource {
    foo(): void;
}

export interface TopTarget {
    bar(): void;
}

export interface TopSameA {
    same(): void;
}

export interface TopSameB {
    same(): void;
}

export interface RebuildSame {
    rebuild(): void;
}

export interface OverSource {
    over(value: number): void;
}

export interface OverTarget {
    over(value: string): void;
}

export namespace MergeNs {
    export interface Inner {
        innerFoo(): void;
    }

    export namespace NestedNs {
        export interface Deep {
            deepFoo(): void;
        }
    }
}
