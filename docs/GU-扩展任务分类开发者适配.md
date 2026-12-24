# GU 扩展任务分类 0.2.0 / Mod 管理器 2.1.1

[下载 PC / Switch 通用包](../runtime/quest-manager/download/GU-Quest-Manager-v0.2.0-Universal.zip)（推荐） · [旧版 PC 路径包](../runtime/quest-manager/download/GU-Quest-Manager-v0.2.0-PC.zip) · [旧版 Switch 路径包](../runtime/quest-manager/download/GU-Quest-Manager-v0.2.0-Switch.zip)

适用 GU 1.4、Forge 1.5 与提供 QuestManager read_romfs 的团队 SDK。游戏端首次安装
同一个 ARM32 NRO，之后分类变化只更新 JSON，**无需重新编译插件或改任务号**。

## 作者直接声明（推荐，无需玩家使用管理器）

将文件随自己的任务资源一起打包：

    romfs/nativeNX/table/quest-category/11954851.json

内容：

    {"source":"Frontier"}

一个实际任务 ID 一个 JSON。ID 用十进制实际注册号，必须 >= 10000000，
不要把怪物编号、原版任务编号或显示星级当成任务 ID。可用来源：

| source | 显示 |
|---|---|
| Frontier | 边境 |
| Explorer | 探索 |
| 4G | 怪物猎人 4G |
| Online | 怪物猎人 Online |
| Sunbreak | 曙光 |
| Original | 原创任务 |
| Other | 其他来源 |

例如自定义 ID 27012345 也可用 Frontier，无需改为 11 开头。
作者每个任务只声明本包实际持有的 ID；一份任务号不可被多个包重复登记。
Switch 的目录合并为同一 nativeNX，重复 ID 的同名声明会发生路径冲突，不应覆盖其他 MOD。
PC 同名声明也只能有一个提供者。

可选便利方式：如果作者通过 GU Mod 管理器分发，可在单个 MOD 根目录（与 romfs 同级）
提供 quest-category.json：

    {"default":"Frontier","quests":{"27012345":"Original","27012346":"Frontier"}}

default 适用于该 MOD 扫描到的任务；quests 明确 ID 优先 default。
管理器检查实际归属，只生成缺失的每任务声明，原直接声明不动。
如果不使用管理器，根目录便利声明不会被游戏读取，须直接提供每 ID JSON。

## 玩家与优先级

管理器按钮「任务分类」从当前启用目录读取任务登记 JSON 和 qID ARC 资源，
展示来源、真实 ID、所属 MOD 及 required_species。仅有资源的行标为候选，
原生游戏仍需实际注册；只有已注册且原生判定已解锁/可见的 G 级扩展任务进入分类菜单。

优先级：

1. 玩家在管理器中的明确覆盖：nativeNX/gu-quest-manager/quest-categories.json
2. 作者直接声明：nativeNX/table/quest-category/<id>.json
3. 管理器缺项生成：nativeNX/gu-quest-manager/generated/<id>.json
4. 历史号段及个别例外：11 边境、12 探索、14 4G 等；其他归 Other。

生成目录与作者路径隔离，避免作者未来补齐声明时冲突或覆盖。
玩家可多选任务修改，保存选择或写入当前端/同步 PC 与 Switch。
两端不同本地包名时，只在相同任务 ID、相同逻辑文件路径、相同内容哈希的情况下同步，
已有不同的玩家选择不被自动覆盖。管理器不改变作者原声明、任务本体、解锁、结算或存档。
冲突 ID 留在诊断列表，独立的其他任务仍可导出。
原版柜台、村、下/上位入口保持现状；扩展入口仍为集会酒场 G1–G4。

重新装上不同 MOD 或移除后，请刷新管理器并生成分类，清除已失效的管理器生成项。
完全只有 NRO 且没有静态任务登记或 qID ARC 的项目不能由离线管理器辨认归属；
游戏仍按实际注册可见 ID 直接查找作者声明并应用旧编号兼容，无需特殊适配。

## 安装和回退

- PC NRO 路径：mods/9-gu-quest-manager/romfs/nativeNX/plugins/gu_quest_manager.nro
- Switch：atmosphere/contents/0100770008DD8000/romfs/nativeNX/plugins/gu_quest_manager.nro
- 替换 NRO 前退出游戏。原 0.1.0 可保留备份，不能同时加载两份。
- 管理器生成独立资源包 zz-gu-quest-categories（Switch 扁平目录），写入前确认并备份历史。
  可用「回退上次」恢复本端分类文件。选择保存在管理器本地设置中。
- 通用 ZIP 使用其他 MOD 的 `9-gu-quest-manager/romfs/nativeNX/plugins/` 目录布局。拖入管理器选目标端即可；手动 PC 将目录放入 `mods`，Switch 把其中 `romfs` 合并入对应 Title ID。旧双端包只用于兼容以前链接，NRO 完全相同，不要叠装。管理器另有 Windows EXE。工程未启动游戏或 UI，
  原生显示、文件读取和用户交互须手测。

## 构建

游戏插件源码见 runtime/quest-manager，按 team SDK/Forge 工具链执行 cargo forge build --release。
Cargo 中 mhgu-sdk 指向相邻 checkout。必须支持 QST5 的 QuestManager::read_romfs（兼容服务回退保留）。
管理器依然使用 .NET Framework 4.8 Windows 编译器，tools/mod-manager/build.ps1。
两套源码/构建配置独立，不需要访问任何原版游戏素材。
