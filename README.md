# MHGU Frontier Porting Kit · 边境移植工具集

GU 1.4 的边境扩展开发仓库。这里集中维护插件调用接口、共享运行时和离线批处理工具，配合 [团队原项目 super-wzk/mhgu-mods](https://github.com/super-wzk/mhgu-mods) 使用。

| 入口 | 适用场景 |
|---|---|
| [SDK](sdk/README.md) · [公共战斗接口](sdk/docs/combat.md) | 注册怪物，查询猎人状态、接触、技能和武器服务 |
| [共享运行时](runtime/monster/README.md) · [地图选曲](runtime/monster/map_bgm.md) | 构建共享服务，检查个体隔离和任务选曲 |
| [猎人服务](runtime/hunter/) · [状态目录](runtime/hunter/status-catalog.json) | 维护猎人受击、异常、动作时钟和解除条件 |
| [边境基础技能](runtime/skills/README.md) | 构建 GU 1.4.0 基础技能及调用接口 V1 |
| [战斗事件基础包](runtime/combat-events/README.md) | 提供 GU 战斗观察及 CBE1 调用接口 |
| [批处理工具索引](tools/README.md) | 查找任务、动作、场景、审计、平衡及打包入口 |
| [从开工到验收](docs/怪物移植完整开发指令.md) | 查看开发顺序、复用原则和交付标准 |
| [GU Mod 管理器](docs/GU-Mod管理器.md) | Windows EXE 和源码，管理 PC 重编端与 Switch SD 卡的 Mod |
| [扩展任务菜单 0.2](docs/GU-扩展任务分类开发者适配.md) | 原生任务分类插件，作者声明与管理器联合兼容 |
| [工作区准备](docs/工作区.md) | 还原原工程使用的目录名，核对外部依赖 |

## 当前基线

SDK 和共享 Runtime 为 1.4.2，怪物构建配置沿用 1.4.1。各组件使用独立版本号。共享目录包含 FRT1 战斗服务、FHR 猎人服务和 HCM1/HQC1 接触与任务服务，团队 mhgu-sdk 仍由上游提供。技能与武器使用自己的提供者。

此库保存源码、配置和说明。未收录游戏本体、原始资源、存档、安装包、第三方仓库、编译缓存和本地密钥。克隆后先看工作区准备说明。运行时需在配齐本地依赖后构建。静态检查不代表 Windows 重编端或 Switch 已通过手测。

## 维护

同一项功能的 SDK、Runtime、检查器和文档在同一提交更新。接口变动记录兼容范围，发布前分别核对实际编译输入、包内文件与运行回执。玩家不需要安装开发工具。

## 许可证

Copyright (c) 2026 MHGU Frontier Porting Kit contributors

本项目自 2026-12-24 起，对本项目权利人拥有授权权利的原创代码、配置与文档采用 [CC BY-NC-SA 4.0（署名-非商业性使用-相同方式共享 4.0 国际）](LICENSE)。允许非商业使用、修改和再分发；公开分发适用本协议的衍生内容时须保留适当署名、标注修改并采用相同或兼容许可。此前版本已授予的 MIT 权利不受影响，见 [历史 MIT 许可](LICENSE-MIT-PRIOR.md)。

来自团队项目 mhgu-mods 的代码和文档保留[上游版权及许可声明](THIRD_PARTY_NOTICES.md)。第三方依赖和随包工具沿用各自的许可。游戏素材（包括提取、转换或嵌入的素材）不在本许可范围内，权利归 CAPCOM 和各自权利人所有。

## 本次更新

- [按阶段开工](docs/怪物移植完整开发指令.md#12-dot-分阶段调用手册)和[流程检查](docs/本地流程检查.md)覆盖物种查询、行为生成、正式构建依赖和候选回读。
- [地图选曲](runtime/monster/map_bgm.md)、[场地边界](sdk/src/arena.rs)、[原生捕食观察](sdk/src/predation.rs)及[受击回读](sdk/src/hit_receipt.rs)复用现有注册入口。详见[回执适用范围](sdk/docs/T156-T157.md)。静态观察不能单独证明特定反应已执行。
