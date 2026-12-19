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

import { Helper } from './helper';

export interface Shape {
    area(): number;
}

export class Base {
    id: number = 1;
}

export class Derived extends Base implements Shape {
    name: string = 'derived';
    static count: number = 0;

    constructor(name: string) {
        super();
        this.name = name;
    }

    area(): number {
        return this.id;
    }

    greet(): string {
        return this.name;
    }
}

export namespace Ns {
    export const value: number = 2;

    export class Inner {
        flag: boolean = true;
    }
}

function compute(x: number): number {
    let y = x + 1;
    if (y > 0) {
        y = y * 2;
    }
    return y;
}

export function main(): void {
    const helper = new Helper();
    helper.run();
    compute(1);
}
