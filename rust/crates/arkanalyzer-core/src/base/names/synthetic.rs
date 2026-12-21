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

pub const NAME_DELIMITER: &str = "$";
pub const NAME_PREFIX: &str = "%";
pub const UNKNOWN_NAME: &str = "unk";
pub const DEFAULT_NAME: &str = "dflt";

pub const DEFAULT_ARK_CLASS_NAME: &str = "%dflt";
pub const ANONYMOUS_CLASS_PREFIX: &str = "%AC";
pub const ANONYMOUS_NAMESPACE_PREFIX: &str = "%AN";
pub const ANONYMOUS_CLASS_DELIMITER: &str = "$";
pub const NESTED_CLASS_METHOD_DELIMITER: &str = "-";

pub const DEFAULT_ARK_METHOD_NAME: &str = "%dflt";
pub const INSTANCE_INIT_METHOD_NAME: &str = "%instInit";
pub const STATIC_INIT_METHOD_NAME: &str = "%statInit";
pub const STATIC_BLOCK_METHOD_NAME_PREFIX: &str = "%statBlock";
pub const ANONYMOUS_METHOD_PREFIX: &str = "%AM";
pub const CALL_SIGNATURE_NAME: &str = "create";
pub const GETTER_PREFIX: &str = "Get-";
pub const SETTER_PREFIX: &str = "Set-";
pub const CONSTRUCT_SIGNATURE_NAME: &str = "construct-signature";

pub const UNKNOWN_PROJECT_NAME: &str = "%unk";
pub const UNKNOWN_FILE_NAME: &str = "%unk";
pub const UNKNOWN_NAMESPACE_NAME: &str = "%unk";
pub const UNKNOWN_CLASS_NAME: &str = "%unk";
pub const UNKNOWN_FIELD_NAME: &str = "%unk";
pub const UNKNOWN_METHOD_NAME: &str = "%unk";

pub const TEMP_LOCAL_PREFIX: &str = "%";
pub const LEXICAL_ENV_NAME_PREFIX: &str = "%closures";

pub const TEMP_TYPE_BASE: u32 = 0x40000000;
pub const TEMP_TYPE_MASK: u32 = 0x40000000;

pub const ARKTS_STATIC_MARK: &str = "use static";

pub const MAKEOBSERVED: &str = "makeObserved";
pub const CONSTRUCTORFUCNNAME: &str = "constructor";
pub const POSTMESSAGEFUNCNAME: &str = "postMessage";
pub const POSTMESSAGEWITHSHAREDSENDABLEFUNCNAME: &str = "postMessageWithSharedSendable";
pub const ONMESSAGEFUNCNAME: &str = "onmessage";

pub const DUMMY_FILE: &str = "@dummyFile";
pub const DUMMY_CLASS: &str = "@dummyClass";
pub const DUMMY_METHOD: &str = "@dummyMain";
pub const ABILITY_CREATE_METHOD: &str = "onCreate";
pub const ABILITY_STAGE_CREATE_METHOD: &str = "onWindowStageCreate";
pub const ABILITY_STAGE_WILL_DESTROY_METHOD: &str = "onWindowStageWillDestroy";
pub const ABILITY_STAGE_DESTROY_METHOD: &str = "onWindowStageDestroy";
pub const ABILITY_DESTROY_METHOD: &str = "onDestroy";
pub const COMPONENT_START_METHOD: &str = "aboutToAppear";
pub const COMPONENT_DISAPPEAR_METHOD: &str = "aboutToDisappear";
pub const COMPONENT_DETACHED_METHOD: &str = "onDetached";
pub const COMPONENT_RECYCLE_METHOD: &str = "aboutToRecycle";
pub const COMPONENT_REUSE_METHOD: &str = "aboutToReuse";

pub const OH_PKG_DEPENDENCIES: &str = "dependencies";
pub const OH_PKG_DEV_DEPENDENCIES: &str = "devDependencies";
pub const OH_PKG_DYNAMIC_DEPENDENCIES: &str = "dynamicDependencies";
