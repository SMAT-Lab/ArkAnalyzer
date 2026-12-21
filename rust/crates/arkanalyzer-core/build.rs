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

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tar::Archive;

const OHOS_TS_VERSION: &str = "4.9.5-r11";
const TARBALL_NAME: &str = "ohos-typescript-4.9.5-r11.tgz";
const TARBALL_SHA256: &str = "08d9c84ae197a2ace0adf3b0511c87439e7fd1d5106c8742b4a25b8de8e2d3dd";
const TARBALL_URLS: &[&str] = &[
    "https://registry.npmjs.org/ohos-typescript/-/ohos-typescript-4.9.5-r11.tgz",
    "https://repo.huaweicloud.com/repository/npm/ohos-typescript/-/ohos-typescript-4.9.5-r11.tgz",
];

const LIB_FILES: &[&str] = &[
    "lib.es2015.collection.d.ts",
    "lib.es2015.core.d.ts",
    "lib.es2015.d.ts",
    "lib.es2015.generator.d.ts",
    "lib.es2015.iterable.d.ts",
    "lib.es2015.promise.d.ts",
    "lib.es2015.proxy.d.ts",
    "lib.es2015.reflect.d.ts",
    "lib.es2015.symbol.d.ts",
    "lib.es2015.symbol.wellknown.d.ts",
    "lib.es2016.array.include.d.ts",
    "lib.es2016.d.ts",
    "lib.es2017.d.ts",
    "lib.es2017.intl.d.ts",
    "lib.es2017.object.d.ts",
    "lib.es2017.sharedmemory.d.ts",
    "lib.es2017.string.d.ts",
    "lib.es2017.typedarrays.d.ts",
    "lib.es2018.asyncgenerator.d.ts",
    "lib.es2018.asynciterable.d.ts",
    "lib.es2018.d.ts",
    "lib.es2018.intl.d.ts",
    "lib.es2018.promise.d.ts",
    "lib.es2018.regexp.d.ts",
    "lib.es2019.array.d.ts",
    "lib.es2019.d.ts",
    "lib.es2019.intl.d.ts",
    "lib.es2019.object.d.ts",
    "lib.es2019.string.d.ts",
    "lib.es2019.symbol.d.ts",
    "lib.es2020.bigint.d.ts",
    "lib.es2020.d.ts",
    "lib.es2020.date.d.ts",
    "lib.es2020.intl.d.ts",
    "lib.es2020.number.d.ts",
    "lib.es2020.promise.d.ts",
    "lib.es2020.sharedmemory.d.ts",
    "lib.es2020.string.d.ts",
    "lib.es2020.symbol.wellknown.d.ts",
    "lib.es2021.d.ts",
    "lib.es2021.intl.d.ts",
    "lib.es2021.promise.d.ts",
    "lib.es2021.string.d.ts",
    "lib.es2021.weakref.d.ts",
    "lib.es5.d.ts",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=ARKANALYZER_OHOS_TS_TGZ");
    println!("cargo:rerun-if-env-changed=ARKANALYZER_SDK_DIR");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let sdk_dir = out_dir.join("sdk");
    fs::create_dir_all(&sdk_dir).unwrap_or_else(|err| panic!("create {}: {err}", sdk_dir.display()));

    if let Ok(local_dir) = env::var("ARKANALYZER_SDK_DIR") {
        copy_from_dir(Path::new(&local_dir), &sdk_dir);
        return;
    }

    let tarball = resolve_tarball(&out_dir);
    extract_lib_files(&tarball, &sdk_dir);
}

fn copy_from_dir(src_dir: &Path, sdk_dir: &Path) {
    for name in LIB_FILES {
        let src = src_dir.join(name);
        let dest = sdk_dir.join(name);
        fs::copy(&src, &dest).unwrap_or_else(|err| panic!("copy {} -> {}: {err}", src.display(), dest.display()));
    }
}

fn resolve_tarball(out_dir: &Path) -> PathBuf {
    if let Ok(path) = env::var("ARKANALYZER_OHOS_TS_TGZ") {
        let path = PathBuf::from(path);
        verify_tarball(&path);
        return path;
    }

    let cache_path = cache_dir(out_dir).join(TARBALL_NAME);
    if cache_path.is_file() && tarball_matches(&cache_path) {
        return cache_path;
    }

    fs::create_dir_all(cache_path.parent().expect("cache parent")).unwrap_or_else(|err| panic!("create sdk cache: {err}"));
    download_tarball(&cache_path);
    cache_path
}

fn cache_dir(out_dir: &Path) -> PathBuf {
    out_dir.ancestors().nth(4).map(Path::to_path_buf).unwrap_or_else(|| out_dir.to_path_buf()).join("ohos-sdk-cache")
}

fn download_tarball(dest: &Path) {
    let mut last_error = String::new();
    for url in TARBALL_URLS {
        match ureq::get(url).call() {
            Ok(response) => {
                let mut bytes = Vec::new();
                response.into_reader().read_to_end(&mut bytes).unwrap_or_else(|err| panic!("read {url}: {err}"));
                verify_bytes(&bytes);
                let tmp = dest.with_extension("tgz.part");
                File::create(&tmp)
                    .and_then(|mut file| file.write_all(&bytes))
                    .unwrap_or_else(|err| panic!("write {}: {err}", tmp.display()));
                fs::rename(&tmp, dest).unwrap_or_else(|err| panic!("rename {}: {err}", dest.display()));
                return;
            }
            Err(err) => last_error = format!("{url}: {err}"),
        }
    }
    panic!(
        "failed to download ohos-typescript@{OHOS_TS_VERSION} for built-in SDK ({last_error}). \
         Set ARKANALYZER_OHOS_TS_TGZ to a local tarball or ARKANALYZER_SDK_DIR to a directory of lib.es*.d.ts files."
    );
}

fn verify_tarball(path: &Path) {
    let bytes = fs::read(path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    verify_bytes(&bytes);
}

fn tarball_matches(path: &Path) -> bool {
    fs::read(path).map(|bytes| sha256_hex(&bytes) == TARBALL_SHA256).unwrap_or(false)
}

fn verify_bytes(bytes: &[u8]) {
    let actual = sha256_hex(bytes);
    if actual != TARBALL_SHA256 {
        panic!("ohos-typescript@{OHOS_TS_VERSION} tarball sha256 mismatch: expected {TARBALL_SHA256}, got {actual}");
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn extract_lib_files(tarball: &Path, sdk_dir: &Path) {
    let file = File::open(tarball).unwrap_or_else(|err| panic!("open {}: {err}", tarball.display()));
    let mut archive = Archive::new(GzDecoder::new(file));
    let mut found = vec![false; LIB_FILES.len()];

    for entry in archive.entries().unwrap_or_else(|err| panic!("read {}: {err}", tarball.display())) {
        let mut entry = entry.unwrap_or_else(|err| panic!("read tar entry: {err}"));
        let path = entry.path().unwrap_or_else(|err| panic!("tar path: {err}")).into_owned();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(index) = LIB_FILES.iter().position(|candidate| *candidate == name) else {
            continue;
        };
        if path.parent().and_then(|parent| parent.file_name()).and_then(|name| name.to_str()) != Some("lib") {
            continue;
        }
        let dest = sdk_dir.join(name);
        entry.unpack(&dest).unwrap_or_else(|err| panic!("unpack {}: {err}", dest.display()));
        found[index] = true;
    }

    for (name, present) in LIB_FILES.iter().zip(found) {
        if !present {
            panic!("{name} missing from ohos-typescript@{OHOS_TS_VERSION}");
        }
    }
}
