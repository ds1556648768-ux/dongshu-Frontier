# GU 1.4.0 边境基础技能 V1.0 RC

作者：冻树（dongshu）。此处保存 20 项基础技能的运行时代码、构建脚本和接口 V1 调用资料。使用说明及技能配点表在本目录，C 头文件、Rust 结构和调用示例在 [接口目录](batch1-t142/interface)。

按[工作区准备](../../docs/工作区.md)还原目录至 F 盘，通过 `workspace.py` 将本目录映射到 `GU/frontier-skills`。准备锁定的 Rust 工具链、GU ARM32 工具、团队 `GU/mhgu-mods`、Forge 1.5.0、可用的 FHR1 及本地 GU 1.4.0 原版资源。桌面重编端和 Switch 都待游戏内手测。

在 `GU/frontier-skills/batch1-t142` 运行以下构建步骤。缓存使用 E 盘。

```powershell
$env:TMP = 'E:/GU-Dot-build-cache'
$env:TEMP = $env:TMP
. ../../toolchain/Use-GU.ps1
$env:CARGO_TARGET_DIR = 'E:/GU-Dot-build-cache/frontier-skills-target'
cargo -Zjson-target-spec build --release --offline --locked
python -B -X utf8 build_tables_a.py --review-fixes
```

用本地 `gu-pack` 将 `$env:CARGO_TARGET_DIR/armv7a-none-eabi/release/libfrontier_skills.so` 封装为 `dist/b-public-api-v1-review-fixes/romfs/nativeNX/plugins/frontier_skills.nro`。运行依赖已有匹配版缠雷特效 `arc/frontier/thunder.arc`。它由本地边境素材转换，资源本身和 GU 基础表由开发者另行准备。接口标识为 `dongshu::FrontierSkillsV1`。

当前制品对应 NRO SHA-256 `ba9a8d960a27a9b1777153b0a2204f786a8ef8962d342e51c3db2033e3df409c`，适用范围与已知限制见随包使用说明。游戏素材及第三方内容的许可与权利归属见[仓库声明](../../THIRD_PARTY_NOTICES.md)。

V1.0 RC.2 提供可选的 [CBE1 战斗事件联动](../combat-events/README.md)。已有原始判据的技能分流可在公共事件缺失时回退。无 FHR1 时，防御依赖可读的 CBE1 原生回执，缺少两项服务、接入前或队列覆盖的事件均不补记。旧技能插件和旧资源不要同时启用。
