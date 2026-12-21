# 批处理工具索引

以下路径和命令以[还原后的 GU 工作区](../docs/工作区.md)为准。先核对参数和输入。构建、生成、写回及安装分开进行。

| 工作 | 文件或目录 | 输入和结果 |
|---|---|---|
| 任务索引 | [quest_species_index.py](shared/quest_species_index.py) | 按物种查询已有明文任务，需要外部工坊 quest_core 和任务目录 |
| 构建证据 | [gu_flow_build.py](shared/gu_flow_build.py) | 通过 gu_status.py --project 工程名 --build-chain --json 检查生成物与正式依赖 |
| 工程状态 | [gu_status.py](shared/gu_status.py) | 读取已有工程和交付记录。使用 --project 或 --deliver 指定项目，--inventory 才另查现装 |
| 开发流程 | [gu_flow.py](shared/gu_flow.py) · [流程说明](../docs/本地流程检查.md) | 配合 flow.toml 检查推进情况、入口和连续性。用作纠偏提示 |
| 常规审计 | [monster-audit](shared/monster-audit/README.md) | 按配置回读表、资源、交付依赖和服务。--frontier-sdk 需要对应发布目录 |
| 特效核对 | [fx_audit.py](shared/monster-audit/fx_audit.py) · [方法](../docs/怪物特效绑定与自动检查.md) | 对照源记录、实际调用、特效资源及生命周期 |
| 任务与平衡 | [quest_requester.py](shared/quest_requester.py) · [balance](shared/balance/) | 更新委托人文本、构建独立数值候选。写入前核对脚本指定的工程和输出路径 |
| 场景 | [stage-port](shared/stage-port/README.md) | 复用上游资源转换工具，按受支持场景和房间转换。先核对地图适配范围 |
| 迁悠 | [senyu](shared/senyu/README.md) | 按物种配置查找任务和检查绑定。配置路径见 paths.toml |
| 动作 | [定位器](shared/gu_hunter_motion_locator.py) · [片段工具](shared/gu-hunter-clips/src/main.rs) | 定位器读取候选、来源记录和可读动作库。片段工具输入 BANK.mot、新目录及 ACTION:GROUP:SLOT。定位结果不代表导出成功 |
| 怪物公共工具 | [port-kit](shared/port-kit/) | 复用动作、阶段、表格、视角和任务转换脚本。按 profiles 选择已有样本，先检查脚本的依赖和写入目标 |
| 工坊与交付 | [workshop](workshop/) | 客户端目录核对、怪物数值和骑乘字段、导出及挂载预检。交付前检查包内路径与现装重叠 |
| 个体构建 | [variants.py](../runtime/monster/variants.py) · [配置](../runtime/monster/variants.json) | 按完整配置分开编译。consumer、review、host 三种角色分别管理 |
| SDK 发布 | [manage.py](../sdk/manage.py) | 检查接口、依赖、来源和归档。--package 仅供准备好新版本的维护者使用 |

## 调用示例

在 GU 根目录的 PowerShell 会话中执行。下列示例分别需要目标工程、上游依赖或既有候选包。

```powershell
python -B -X utf8 .\GU共享开发包\gu_status.py --project elzelion-normal --json
python -B -X utf8 .\GU共享开发包\monster-audit\audit.py --help
python -B -X utf8 .\GU共享开发包\gu_hunter_motion_locator.py --help
python -B -X utf8 .\GU共享开发包\senyu\senyu.py .\GU共享开发包\senyu\howling.toml discover --quest 55919
python -B -X utf8 .\equipment_workshop\gu_mod_preflight.py --client "$client" "$package"
python -B -X utf8 .\GU共享开发包\monster-audit\audit.py --frontier-sdk --json
```

最后两项分别需要预先定义实际客户端与候选包路径、提供匹配的本地发布记录。离线工作区缺失的文件应逐项核查，不要把未安装或未装载误判为功能缺失。

[受击与碰撞专项工具约束](shared/受击与碰撞深度审计工具约束.md)仅在调用该专项工具时适用。
