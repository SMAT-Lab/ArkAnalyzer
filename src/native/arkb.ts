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

const MAGIC = [0x41, 0x52, 0x4b, 0x42];
const VERSION = 1;

const TAG_NULL = 0;
const TAG_FALSE = 1;
const TAG_TRUE = 2;
const TAG_INT = 3;
const TAG_FLOAT = 4;
const TAG_STRING = 5;
const TAG_ARRAY = 6;
const TAG_OBJECT = 7;

export class ArkbDecodeError extends Error {
    constructor(message: string) {
        super(message);
        this.name = 'ArkbDecodeError';
    }
}

class Reader {
    private offset: number;

    constructor(private readonly view: DataView, start: number) {
        this.offset = start;
    }

    public done(): boolean {
        return this.offset === this.view.byteLength;
    }

    public u8(): number {
        this.ensure(1);
        const value = this.view.getUint8(this.offset);
        this.offset += 1;
        return value;
    }

    public u32(): number {
        this.ensure(4);
        const value = this.view.getUint32(this.offset, true);
        this.offset += 4;
        return value;
    }

    public i64(): number {
        this.ensure(8);
        const value = this.view.getBigInt64(this.offset, true);
        this.offset += 8;
        return Number(value);
    }

    public f64(): number {
        this.ensure(8);
        const value = this.view.getFloat64(this.offset, true);
        this.offset += 8;
        return value;
    }

    public utf8(length: number): string {
        this.ensure(length);
        const bytes = new Uint8Array(this.view.buffer, this.view.byteOffset + this.offset, length);
        this.offset += length;
        return new TextDecoder().decode(bytes);
    }

    private ensure(length: number): void {
        if (this.offset + length > this.view.byteLength) {
            throw new ArkbDecodeError('truncated ARKB payload');
        }
    }
}

function decodeValue(reader: Reader): unknown {
    const tag = reader.u8();
    switch (tag) {
        case TAG_NULL:
            return null;
        case TAG_FALSE:
            return false;
        case TAG_TRUE:
            return true;
        case TAG_INT:
            return reader.i64();
        case TAG_FLOAT:
            return reader.f64();
        case TAG_STRING:
            return reader.utf8(reader.u32());
        case TAG_ARRAY: {
            const length = reader.u32();
            const items = new Array<unknown>(length);
            for (let index = 0; index < length; index++) {
                items[index] = decodeValue(reader);
            }
            return items;
        }
        case TAG_OBJECT: {
            const length = reader.u32();
            const entries: Record<string, unknown> = {};
            for (let index = 0; index < length; index++) {
                const key = reader.utf8(reader.u32());
                entries[key] = decodeValue(reader);
            }
            return entries;
        }
        default:
            throw new ArkbDecodeError(`unknown ARKB tag ${tag}`);
    }
}

export function decodeArkb<T = unknown>(bytes: Uint8Array): T {
    if (bytes.byteLength < 5) {
        throw new ArkbDecodeError('ARKB payload is too short');
    }
    for (let index = 0; index < MAGIC.length; index++) {
        if (bytes[index] !== MAGIC[index]) {
            throw new ArkbDecodeError('invalid ARKB magic');
        }
    }
    if (bytes[4] !== VERSION) {
        throw new ArkbDecodeError(`unsupported ARKB version ${bytes[4]}`);
    }
    const reader = new Reader(new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), 5);
    const value = decodeValue(reader);
    if (!reader.done()) {
        throw new ArkbDecodeError('trailing bytes after ARKB payload');
    }
    return value as T;
}
