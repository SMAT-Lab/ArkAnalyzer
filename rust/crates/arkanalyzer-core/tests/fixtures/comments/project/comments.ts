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

/** Calculator accumulates values. */
export class Calculator {
    /** The running total. */
    total: number = 0;

    /**
     * Adds a value to the total.
     * @param {number} value - the value to add
     * @returns {number} the new total
     */
    add(value: number): number {
        this.total = this.total + value;
        return this.total;
    }

    /** Resets the total. */
    reset(): void {
        this.total = 0;
    }
}
