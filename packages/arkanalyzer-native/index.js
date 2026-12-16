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
        'Supported platforms: darwin/linux/win32 on x64 and arm64.',
        `Expected file: ${binary}`,
        `Cause: ${reason}`,
    ].join('\n');
    const wrapped = new Error(hint);
    wrapped.code = 'ARK_E_IO';
    throw wrapped;
}

module.exports = addon;
