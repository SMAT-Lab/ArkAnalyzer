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

'use strict';

const path = require('path');

const platform = process.platform;
const arch = process.arch;
const binary = path.join(__dirname, 'bin', `arkanalyzer-${platform}-${arch}.node`);

let addon;
try {
    addon = require(binary);
} catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    const hint = [
        `arkanalyzer-native has no binary for ${platform}-${arch}.`,
        'Packaged builds: darwin-x64, darwin-arm64, linux-x64, linux-arm64, win32-x64.',
        `Expected file: ${binary}`,
        `Cause: ${reason}`,
    ].join('\n');
    const wrapped = new Error(hint);
    wrapped.code = 'ARK_E_IO';
    throw wrapped;
}

module.exports = addon;
