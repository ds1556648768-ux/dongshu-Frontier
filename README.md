# 冻树 Frontier

GU 1.4 的边境扩展开发仓库。这里集中维护插件调用接口、共享运行时和离线批处理工具，配合 [团队原项目 super-wzk/mhgu-mods](https://github.com/super-wzk/mhgu-mods) 使用。

| 入口 | 适用场景 |
|---|---|
| [SDK](sdk/README.md) · [公共战斗接口](sdk/docs/combat.md) | 注册怪物，查询猎人状态、接触、技能和武器服务 |
| [共享运行时](runtime/monster/README.md) · [地图选曲](runtime/monster/map_bgm.md) | 构建共享服务，检查个体隔离和任务选曲 |
| [猎人服务](runtime/hunter/) · [状态目录](runtime/hunter/status-catalog.json) | 维护猎人受击、异常、动作时钟和解除条件 |
| [批处理工具索引](tools/README.md) | 查找任务、动作、场景、审计、平衡及打包入口 |
| [从开工到验收](docs/怪物移植完整开发指令.md) | 查看开发顺序、复用原则和交付标准 |
| [工作区准备](docs/工作区.md) | 还原原工程使用的目录名，核对外部依赖 |

## 当前基线

SDK 和共享 Runtime 为 1.4.2，怪物构建配置沿用 1.4.1。各组件使用独立版本号。共享目录包含 FRT1 战斗服务、FHR 猎人服务和 HCM1/HQC1 接触与任务服务，团队 mhgu-sdk 仍由上游提供。技能与武器使用自己的提供者。

此库保存源码、配置和说明。未收录游戏本体、原始资源、存档、安装包、第三方仓库、编译缓存和本地密钥。克隆后先看工作区准备说明。运行时需在配齐本地依赖后构建。静态检查不代表 Windows 重编端或 Switch 已通过手测。

## 维护

同一项功能的 SDK、Runtime、检查器和文档在同一提交更新。接口变动记录兼容范围，发布前分别核对实际编译输入、包内文件与运行回执。玩家不需要安装开发工具。

保留[早期独立 SDK 仓库](https://github.com/ds1556648768-ux/dongshu-Frontier-SDK)供旧版本查阅。本库为私有开发仓库，外部依赖遵循各自许可。
