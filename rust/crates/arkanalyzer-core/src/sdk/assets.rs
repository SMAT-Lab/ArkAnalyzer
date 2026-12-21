// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

macro_rules! sdk_file {
    ($name:literal) => {
        Some(include_str!(concat!(env!("OUT_DIR"), "/sdk/", $name)))
    };
}

#[doc(alias = "getLibFile")]
pub fn get_lib_file(name: &str) -> Option<&'static str> {
    match name {
        "lib.es2015.collection.d.ts" => sdk_file!("lib.es2015.collection.d.ts"),
        "lib.es2015.core.d.ts" => sdk_file!("lib.es2015.core.d.ts"),
        "lib.es2015.d.ts" => sdk_file!("lib.es2015.d.ts"),
        "lib.es2015.generator.d.ts" => sdk_file!("lib.es2015.generator.d.ts"),
        "lib.es2015.iterable.d.ts" => sdk_file!("lib.es2015.iterable.d.ts"),
        "lib.es2015.promise.d.ts" => sdk_file!("lib.es2015.promise.d.ts"),
        "lib.es2015.proxy.d.ts" => sdk_file!("lib.es2015.proxy.d.ts"),
        "lib.es2015.reflect.d.ts" => sdk_file!("lib.es2015.reflect.d.ts"),
        "lib.es2015.symbol.d.ts" => sdk_file!("lib.es2015.symbol.d.ts"),
        "lib.es2015.symbol.wellknown.d.ts" => sdk_file!("lib.es2015.symbol.wellknown.d.ts"),
        "lib.es2016.array.include.d.ts" => sdk_file!("lib.es2016.array.include.d.ts"),
        "lib.es2016.d.ts" => sdk_file!("lib.es2016.d.ts"),
        "lib.es2017.d.ts" => sdk_file!("lib.es2017.d.ts"),
        "lib.es2017.intl.d.ts" => sdk_file!("lib.es2017.intl.d.ts"),
        "lib.es2017.object.d.ts" => sdk_file!("lib.es2017.object.d.ts"),
        "lib.es2017.sharedmemory.d.ts" => sdk_file!("lib.es2017.sharedmemory.d.ts"),
        "lib.es2017.string.d.ts" => sdk_file!("lib.es2017.string.d.ts"),
        "lib.es2017.typedarrays.d.ts" => sdk_file!("lib.es2017.typedarrays.d.ts"),
        "lib.es2018.asyncgenerator.d.ts" => sdk_file!("lib.es2018.asyncgenerator.d.ts"),
        "lib.es2018.asynciterable.d.ts" => sdk_file!("lib.es2018.asynciterable.d.ts"),
        "lib.es2018.d.ts" => sdk_file!("lib.es2018.d.ts"),
        "lib.es2018.intl.d.ts" => sdk_file!("lib.es2018.intl.d.ts"),
        "lib.es2018.promise.d.ts" => sdk_file!("lib.es2018.promise.d.ts"),
        "lib.es2018.regexp.d.ts" => sdk_file!("lib.es2018.regexp.d.ts"),
        "lib.es2019.array.d.ts" => sdk_file!("lib.es2019.array.d.ts"),
        "lib.es2019.d.ts" => sdk_file!("lib.es2019.d.ts"),
        "lib.es2019.intl.d.ts" => sdk_file!("lib.es2019.intl.d.ts"),
        "lib.es2019.object.d.ts" => sdk_file!("lib.es2019.object.d.ts"),
        "lib.es2019.string.d.ts" => sdk_file!("lib.es2019.string.d.ts"),
        "lib.es2019.symbol.d.ts" => sdk_file!("lib.es2019.symbol.d.ts"),
        "lib.es2020.bigint.d.ts" => sdk_file!("lib.es2020.bigint.d.ts"),
        "lib.es2020.date.d.ts" => sdk_file!("lib.es2020.date.d.ts"),
        "lib.es2020.d.ts" => sdk_file!("lib.es2020.d.ts"),
        "lib.es2020.intl.d.ts" => sdk_file!("lib.es2020.intl.d.ts"),
        "lib.es2020.number.d.ts" => sdk_file!("lib.es2020.number.d.ts"),
        "lib.es2020.promise.d.ts" => sdk_file!("lib.es2020.promise.d.ts"),
        "lib.es2020.sharedmemory.d.ts" => sdk_file!("lib.es2020.sharedmemory.d.ts"),
        "lib.es2020.string.d.ts" => sdk_file!("lib.es2020.string.d.ts"),
        "lib.es2020.symbol.wellknown.d.ts" => sdk_file!("lib.es2020.symbol.wellknown.d.ts"),
        "lib.es2021.d.ts" => sdk_file!("lib.es2021.d.ts"),
        "lib.es2021.intl.d.ts" => sdk_file!("lib.es2021.intl.d.ts"),
        "lib.es2021.promise.d.ts" => sdk_file!("lib.es2021.promise.d.ts"),
        "lib.es2021.string.d.ts" => sdk_file!("lib.es2021.string.d.ts"),
        "lib.es2021.weakref.d.ts" => sdk_file!("lib.es2021.weakref.d.ts"),
        "lib.es5.d.ts" => sdk_file!("lib.es5.d.ts"),
        _ => None,
    }
}
