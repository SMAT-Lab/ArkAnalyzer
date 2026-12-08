# Wave 6 规划 — Scene 管线 + SDK（接通 AppTest 全链路）

目标：Rust 复现 `Scene.buildSceneFromProjectDir` + `Scene.inferTypes` → IR dump，front door fallback 100%→0。
等价面（ADR-003/009）：app replay 15/15，IR dump（text/json/dot）逐字节 + stdout JSON 摘要 + 退出码。

## 首个里程碑 = scene-main-noinfer（--infer 0，纯构建+打印，无推导）

最简项目 tests/resources/scene/mainModule/main.ts（单函数 `function main(){ let i=0; }`）。

期望输出：
- stdout：`[..] [ERROR] [..] [ArkAnalyzer] - [SdkUtils] System component not found, fall back to default component. Please check sdk setting.` + `{"input":"tests/resources/scene/mainModule","format":"text","outputDir":"out/scene-main-noinfer","fileCount":47}`
- out/scene-main-noinfer/main.ts.ir：
  ```
  class %dflt {
    %dflt(): void {
      label0:
        this = this: @mainModule/main.ts: %dflt
        return
    }

    main(): void {
      label0:
        this = this: @mainModule/main.ts: %dflt
        i = 0
        return
    }
  }
  ```

关键观察：
- **fileCount=47** = 46 内置 SDK lib.es*.d.ts + 1 项目文件。即使最简 case 也需 SDK 嵌入（ADR-008）。node_modules/ohos-typescript/lib 有 63 个 lib.es*.d.ts，fetchBuiltInFiles 选 46。
- ERROR 日志来自 SDK 构建期 sdkGlobalFolders（component/@internal）查找失败 fallback。需复现消息文本（时间戳/路径 replay 归一化为 [..]）。
- IR dump 仅项目文件（main.ts.ir），SDK 文件不 dump 但计入 fileCount 且注册 builtin 类签名。
- `this: @mainModule/main.ts: %dflt` = ThisRef toString + FileSignature.to_string_repr（`@{project}/{file}: `）+ class name。Rust 签名基础设施已具。

## Rust 已就绪件
- arkts-parser：parse_with_full_options（AST，17/18）。
- Registry：5 formal + 3 temp canonicalizer + typeCanonicalizer，models 全注册（register_file/class/method/field/namespace），route_*_signature，class_type_id/function_type_id/builtin_class_type_id。
- model builders 垂直切片：ark_file_builder.build_ark_file（reg/ir_arena/cfgs/ast/root/text/ark_file/this_type_id）→ gen_default_ark_class + 顶层 class/function 分派；ark_class_builder.build_normal_ark_class；ark_method_builder.build_ark_method_from_class（签名+body 经 cfgs arena）；body_builder.build_method_body→Cfg。
- Config：SceneConfig（project_files/sdks_obj/options）+ build_from_project_dir/build_from_json/build_scene_config_from_project + collect_sdks_from_ohos_sdk_home。getAllFiles（sort_by file_name 复现 libuv 序）。
- IR arena：IrArena{values,stmts}，value_to_string/stmt_to_string，Cfg{blocks,block_order,...}。
- ValueTransformer：declaring_class context + pending_nested/pending_nested_classes（arrow/objectLiteral 暂存）。

## 缺口（Wave 6 需补）
1. **Scene struct**：持 Registry + IrArena + cfgs:Vec<Cfg> + projectName/realProjectDir/options/includeDirs/sceneConfig。TS Scene 模型全在 Registry 单例，Scene 只持项目元信息（待 explore 确认 Q5）。
2. **SDK 嵌入**（ADR-008）：include_dir!/rust-embed 嵌 lib.es*.d.ts；fetchBuiltInFiles 选 46 文件逻辑（待 explore Q3）；SDK 文件 parse+build_ark_file 注册；sdkGlobalMap 填充；ERROR fallback 日志。
3. **buildSceneFromProjectDir 编排**：buildBasicInfo（parseProjectConfigs+buildSdkStage）→ genArkFiles（buildProjectFiles+buildAllMethodBodies）。文件序 builtFileOrder（待 explore Q2）。FileSignature 设置（project name + 相对文件路径）。
4. **pending_nested 合并**：build_cfg 创建 IrTransformer（it.vt），body 构建后 it 被 drop 丢失 pending_nested。需 build_method_body/build_cfg 返回 drained pending_nested/pending_nested_classes，Scene 合并到全局 cfgs arena 重映射 cfg ID + 注册 nested method/class。且 it.vt 需 set_model_context（declaringClass）否则 arrow/objectLiteral panic。
5. **Printer**（Wave 7 提前）：ScenePrinter.dumpToIR text 格式（class/method/label/stmt 打印）。
6. **inferTypes**（Wave 5）：noinfer case infer=0 跳过；其余 case 需推导。
7. **front door wiring**：units::dispatch 处理 dump-ir 命令（--project/--config/--format/--output/--infer/--ohos-sdk-home），纯 Rust 产 IR dump + stdout JSON + 退出码；错误路径（err-bad-config/format/missing-project/no-args）。

## 增量分解（每步 tester 验证）
- **Inc 1（已实现验证，全量 185/185，scene 1；main.ts.ir 逐字节一致 ✓）**：Scene struct + build_scene_from_project_dir（项目文件，无 SDK）+ text printer。scene.rs（Scene{registry,ir_arena,cfgs,project_name,real_project_dir,options,include_dirs,built_file_order}；build_project_file：extname 过滤+path_relative 守卫+FileSignature(projectName,relative)+set_file_signature 三态+parse[.ets→8/else 3]+this_type_id=class_type_id(%dflt sig)+build_ark_file+build_default_method_body+built_file_order）；save/mod.rs dump_file_to_ir（CodeBuffer indent 2 空格；class/method/field line-sort+空行规则；cfg labelN+stmts+goto[1succ→goto/2succ If→goto A B/0→无]）。**关键发现：返回类型 build 期回写**（TS CfgBuilder.generateReturnStmt:1375-1394：implicit return 时 constructor→thisType+Return(this)/unknown+!asterisk→async?Promise<Void>:Void）——Rust 原延后致 mainModule 输出 unknown≠golden void；已补 CfgBuilder.declaring_method_sig_id 字段（默认 None→既有测试不变）+generate_return_stmt 回写+build_method_body 加参+ark_method_builder 传 mtd.get_method_sig_id()。model getters 补全（ArkFile.set_file_signature/get_classes、ArkClass.get_methods/heritage、ArkMethod.get_parameters、ArkField.get_modifiers/get_decorators、Registry.void_type_id/first_project_file_sig_id）。**验证**：scene_main_module_ir 逐字节 + debug_scene example diff TS harness ✓。fileCount Rust=2 vs TS=47（SDK 未建，Inc 2）。
- **Inc 2（已实现验证，全量 187/187，sdk 2；fileCount=47 ✓）**：SDK 嵌入。sdk_assets.rs（include_str! 45 个 lib.es*.d.ts 复制入 rust/arkts-core/sdk/，无外部 crate）；sdk.rs（extract_lib_references 扫描 `/// <reference lib="X" />`[区别 no-default-lib]+fetch_built_in_files DFS 后序[ES2021→lib.es2021.d.ts 闭包 45，与 TS libReferenceDirectives DFS 逐字节一致]）；Scene.build_sdk_stage（enable_built_in→逐文件 set_file_signature(FileSignature("built-in",filename))+set_project_file(false)，**仅注册不建模型**[SDK 模型延后：lib 含 ts_node2_type 延后分支]）；mark_project_file_boundary 移 SDK 后（boundary46/main.ts ID46）。**验证**：sdk_built_in_closure/scene_main_module_file_count；debug_scene fileCount47+main.ts.ir 仍逐字节 ✓。**ERROR+stdout JSON 归 Inc 4/5 front door**（extendArkUI:497-500 built-in 无组件必发；Logger raw `[ISO ts] [ERROR] [pid] [ArkAnalyzer] - [SdkUtils] msg`，replay normalizers logts/pid→[..]）。
- **Inc 3**：pending_nested 合并 + model context 注入（arrow/objectLiteral body）+ updateOrAddDefaultConstructors。验证：含 arrow/objectLiteral 项目 model+body diff。
- **Inc 4/5（front door 已实现，scene-main-noinfer replay PASS fallback 0；全量 15/15 fallback 100%→93.3%）**：app/Cargo.toml 加 arkts-core+serde_json；cli.rs 简化（rest 捕获全部 raw args）；units/mod.rs dispatch（parse_args[--project/--config/--format/--output/--infer/--ohos-sdk-home/--log]→**仅 text+infer0+有 project/config 应答，余 return None fallback**）+run_dump_ir（build_scene_config_from_project/build_from_json→Scene.build_scene_from_project_dir→create_dir_all(output)→逐 project 文件 dump_file_to_ir 写 output/<name>.ir→stdout ERROR 行[enable_built_in，dummy ts/pid 格式同 TS Logger raw，replay 归一化匹配]+JSON{input,format,outputDir,fileCount}[serde_json::to_string 转义+手拼保键序]→ExitCode SUCCESS）。**验证**：app_replay scene-main-noinfer PASS fallback 0；全量 15/15 fallback 93.3%（14 fallback：err-*/infer>0/json/dot/photos）。**余 fallback 下降路径**：err-* 错误路径（不需 inference）→scene-main-text/json/dot+type/save/infertype/reversetopo（需 Wave 5 inference+json/dot printer+SDK 模型）→photos（OH SDK+真实负载）。
- 后续：Wave 5 inference（inferTypes）→ 其余 replay cases → photos 真实负载 → lift。

## explore 取证关键纠正（ses_dcf69b83dffe43keVO4U2jcQ6O，已完成）
- buildProjectFiles **不经 ModuleBuilder**（走 SceneBuilder.getDependencyFilesDeeply→FrontendBuilder→ArktsFrontend→ArkFileBuilder.buildArkFileFromFile）；ModuleBuilder 仅模块化增量路径（出范围）。
- FileSignature=(projectName, path.relative(projectDir,file))；注册在 ArkFile.setFileSignature（三态）。
- SDK fetchBuiltInFiles（**src/core/common/SdkUtils.ts:103-121**）：esVersion 默认 ES2021→lib.es2021.d.ts，DFS libReferenceDirectives 后序（依赖优先）；built-in 路径 push sdkGlobalFolders；loadGlobalAPI 填 sdkGlobalMap；ERROR "System component not found" 来自 extendArkUI/loadSystemComponents。
- buildAllMethodBodies：FileBodyRemount 重 parse 重建 body + updateOrAddDefaultConstructors（buildDefaultConstructor+replaceSuper2Constructor+initInConstructorFn）。%dflt body 早构建（SceneBuilder:285-288）。
- builtFileOrder=DFS 后序；Scene.getFiles() 按 FileSigID 升序（firstProjectFileSigID 边界后）；inferTypes 用 builtFileOrder（times<1 return/>5 截断）。
- ArkBody.cfg 是 Cfg 对象（Rust cfg ID+arena 是 ADR 差异，IR dump 等价即可）。
- fileCount=fileSigCanonicalizer.size()（含 ID0 DEFAULT+SDK+项目+移除槽位）；ScenePrinter 仅输出 project 文件；text=按源码行号文件级 IR。