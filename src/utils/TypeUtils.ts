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

import { TEMP_TYPE_MASK } from '../core/common/Const';

/**
 * Type 层的类型推导工具集。
 *
 * 职责边界：本类只承载 Type 值的直接判定/比较，推导流程留在 TypeInference 等处。
 */

export class TypeUtils {
    /** @internal ID 形态的 unclear 判定：0（DEFAULT）或 bit30 置位（temp）⟺ unclear。 */
    public static isUnclear(typeID: number): boolean {
        return typeID === 0 || (typeID & TEMP_TYPE_MASK) !== 0;
    }

    /** @internal ID 形态的更新判定。 */
    public static shouldBeReplaced(currTypeID: number, newTypeID: number): boolean {
        if (!TypeUtils.isUnclear(currTypeID)) {
            return false;
        }
        return !TypeUtils.isUnclear(newTypeID);
    }
}
