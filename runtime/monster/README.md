# GU 1.4 边境怪物共享依赖 1.4.2

统一登记用 `DS_PORT.register(&DEFINITION, 原注册函数)`，每份定义独立持有 Registration。按需选 HUNTER、CONTACT、SKILLS，保留原注册后端和销毁回调。已有专属回执不得被统计回调取代。同步维护 dongshu-Frontier-SDK/monsters.json，交付前运行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk`。未启用宿主单列。

公共接口统一由 [dongshu-Frontier SDK](../../sdk/README.md) 管理。沿用团队 mhgu-sdk 和原服务标识，按需查询 FHR、HCM1/HQC1、FSK1、翔虫与疾替。缺失时仅暂停相关功能，禁止重复发布、私挂同一钩子或覆盖团队 SDK。交付运行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk`，附加 `--mods-root` 比对现装。静态匹配后仍须分别手测双端。

一个共享目录，三个 NRO。团队 SDK 单独保留。依赖声明用于管理器核对，不能保证运行顺序。沿用团队 SDK 的游戏线程服务发现与就绪回调。缺服务时关闭相关分支，记录缺项，不抢原生钩子。

| 方向 | 提供者 | 消费职责 |
|---|---|---|
| 共享战斗 | frontier_combat_runtime.nro，FRT1 | 运行本版怪物必需，启动时只发布一份 |
| 怪物攻击猎人 | frontier_hunter_runtime.nro，复用 FHR 1.15.0 与 10 份 ARC | FHR1 观察结算，专属异常按攻击行和实例登记。核对猎人、来源、接触序号、格挡及实际动作。AFTER 或未格挡本身不证明扣血或状态成立 |
| 猎人攻击怪物 | frontier_contact_runtime.nro，HCM1 与 HQC1 | HQC1 由任务主控 start 一次。出生时以任务代次、演员地址和递增实例代次 bind，按序消费原生接受的接触，与 HP 独立对账。销毁 retire，任务结束由唯一所有者 end。不能用 bind 重开任务 |

HCM 1.1.0 按任务名册识别近战、弩和弓，实际队友归属和多人同步待手测。HQC1 保留单主控，一个主控可管理多个实例。不要用接触代替最终 HP 差值。FHR 无来源的被动观察只作诊断，不能授予异常。参见 [FHR API](../hunter/api.rs)、[HCM API](../../tools/shared/port-kit/contact_api.rs)、[回执观察](../../sdk/src/receipt.rs)。

## 离线构建和交付

在 F:\GU 使用项目 PowerShell 环境。构建沿用锁定依赖，既有 FHR 输入位于 frontier-hunter-runtime/dist/world-freeze/v1.15.0。更新 FHR 时一起核对归档清单和 SDK。assemble 仅接受未占用的新版本目录，下方为本版记录，复用流程先换到新版本。

```powershell
pwsh -File .\frontier-monster-runtime\build.ps1
python -B -X utf8 frontier-monster-runtime/assemble.py 1.4.2
python -B -X utf8 GU共享开发包/monster-audit/audit.py --services --service-package frontier-monster-runtime/dist/1.4.2 --json
```

当前交付（工作区 `dist/1.4.2/`） 有两种等价的依赖包，二选一。Runtime ZIP 从 mods/ 开始，Manager ZIP 根为 gu-mod.json 与 romfs。管理器挂载名保留 00-frontier-monster-runtime。consumers 下每个目录是单独候选，按需选取。release.json 记录来源、散列和变化。新增正式候选同步维护 [消费者配置](consumers.json)，重新编译的 NRO 要进入实际插件目录并回读。保留历史构建，不将不同版本并载。

迁移前完整备份并移出旧目录。旧 16-mi-ru 携带 FHR 和共享资源，旧普通灼零持有队列桥，覆盖解压会残留旧文件。旧 00-frontier-hunter-support、隔离普通版或单独装过的 FHR 也须检查。保留团队 SDK、地图和无关内容。游戏关闭后再做经授权的迁移。切换后核对下列命令的 installed 项。此版未安装。

```powershell
python -B -X utf8 GU共享开发包/monster-audit/audit.py --services --mods-root MHGU-1.4-Test/Windows-MHGURecomp/mods --json
```

## 双向核查

从提供者核对唯一实例、SDK 版本、两种 ZIP、归档资源和同名路径。从消费者核对依赖、实际 NRO 的接口标记、注册路径与退出。静态匹配仅覆盖声明和文件。手测需覆盖自然命中、格挡、免疫、失活、同场重生、结束重接、禁用依赖及共存。Windows 与 Switch 分开记录。

- 黑雌火、黑狐、普通番人沿用现有 FHR 调用。极统仅覆盖 ambush 候选的捕获分支。霸弩岩、雷番、天翔 m16 接入被动回执，按演员回收并记录格挡与未格挡次数，不开放未验证的异常。
- 普通灼零改为独立 HCM/HQC 消费者，极灼零沿用已有消费者。无需装普通灼零才能提供服务。
- 金恐两个开发宿主、极耀未注册适配库已编译。没有正式任务包。极耀已接销毁回收，正式注册仍受原准入条件约束。这些工程不计入九个交付候选。

## 本地其他作者实现对照

群文件 Malzeno-Team-Source-20261217.zip 的双怪独立注册，debris 共用首次发布。MH4U-DE-SDK-v0.1.3-Source-Handoff.zip 在一个插件内按 stage 与 species 就绪分发。MHGU-XR-Moru-Nef-DevKit-20261215.zip 采用分插件接 SDK，mhxr-monsters-MOD.zip 的六个怪物插件可分别装配。现装团队包也分开 SDK、怪物与地图。这些布局支持按更新周期划分依赖。FHR 和 HCM/HQC 跨工程共用，物种专有动作、招式行、阶段和任务仍归各自工程。

## 共享战斗服务 FRT1

冻树 Frontier Runtime 1.4.2 在原共享目录提供 frontier_combat_runtime.nro。九份配套候选均声明该依赖。升级时整套替换共享目录，运行包和管理器包二选一，保留团队 SDK 与独立的技能、武器插件。不要热替换。旧插件要使用新增服务需重编。

FRT1 负责弹体推进、区域计时、特效释放、受击回执与结晶流程、演出和 BGM 选曲、联机序号与收发检查。实际猎人状态由 FHR 提供，接触和任务代次由 HCM1/HQC1 提供。怪物保留原表、行为选择、弹体和区域实例、专属资源及同步载荷。离场按实例注销回执、取消攻击、释放特效与序号，换区按原机制处理。不得缓存猎人和怪物引用。跨插件用当前回调的演员地址与命中序号，地址不能跨帧代替实例代次。静态依赖核对不证明招式、联机或换主已实测。

怪物开发保留统一注册、按实例调用和离场清理三个位置。进入团队怪物就绪回调后，先调用 `if let Some(reason) = ds_sdk::runtime::startup(bind) { forge::log::prelude::info!("FRT1 {}", reason); return; }`，其中 bind 是当前无参 extern "C" 回调。服务晚到会唤醒已排队入口。线程错误、队列不可用或版本冲突须按日志修复并重启。只有 FRT1 就绪后才注册本版怪物，技能和武器继续按需发现各自接口。

[生命周期与联机接入](../../sdk/docs/combat.md#统一生命周期与联机状态) 复用 FRT1 实例分发和团队网络序号。检查九个候选和二区皇冰内部宿主，独立核实物种载荷与换主回执。

### 同一物种的不同个体

先判断能否共用同一登记。只有任务数值、报酬或原表配置不同且同一宿主能正确切换时，保留一个登记，在任务入口按原表选个体。需要同时加载不同定义、资源或插件时，各自使用团队已准入的完整 GU 编号。编号按 base + 256 × sub 计算，sub 为 0～15。登记时调用 `ds_sdk::monster::accepts_variant(DEFINITION.entities)` 核对整组编号，包括随从。重复登记仍由团队后端裁决，不擅自分配新号。共享运行时继续按插件、演员、出生代次和团队分配的完整种类识别实例。

1. 在 `frontier-monster-runtime/variants.json` 登记独立 id、工程、角色、特性、影响身份的环境变量、目标、版本、插件、占用的 kinds 和 quests。id 用实际交付挂载名。consumer 进入候选，review 只进入 review-only，host 只编译。共用同一任务或资源槽的互斥方案不能同时标为 consumer。每个活跃挂载对应一份 consumers.json 和 monsters.json 记录。
2. 全部构建用 `pwsh -File .\frontier-monster-runtime\build.ps1`。按个体构建用 `pwsh -File .\frontier-monster-runtime\build-consumers.ps1 -Only odibatorasu-overlord`。按工程传入 `-Only odibatorasu\plugin` 可构建该工程登记的全部个体。使用锁定的离线工具链，参数只进入对应子进程。不要改一条记录反复覆盖两个个体。
3. 按配置摘要在 `target/v/<key>/` 分开存放中间库、依赖记录、日志、插件和 receipt.json。组包读取各自目录，校验实际 NRO 内的编译标记、包内任务 ARC、怪物 ARC、挂载文件和依赖。禁止从旧的共享 target 或根目录同名插件取最后一次构建。版本化交付先更新版本字段并构建，历史交付不覆盖。
4. 例：普通与极灼零使用 166、422。普通皇冰与二区皇冰分别为 198、199，后者属内部宿主。弩岩同工程的普通配置为 106、任务 11023402、profile 10，仅作离线对照。霸种为 362、任务 11021988、profile 9。天翔甲板版和竞技场共用登记与任务，禁止共装。
5. 执行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk`，现装检查附加 `--mods-root <实际mods目录>`。静态检查能识别已登记的编译标记、文件、槽位和路径冲突。第三方插件在运行中动态注册的行为还须核查实际启动日志。手测按 A→B→A 依次进任务，检查模型、动作、掉落、离场清理和换主后的状态归属。

## 地图宿主选曲 · Runtime 1.4.2

共享 frontier_combat_runtime.nro 在 FRT1 发布成功后安装一次 GU 1.4 地图选曲回调。保留团队战斗曲 BattleBgmV1。不要在怪物端重复挂接，不替换共享 m89a00d.opus。无需增加第四个插件或改变武器接口。

| 任务 | 白天 m89 前室 a00 | 战区 a01 |
|---|---|---|
| 普通皇冰 11900132 | 原生 0 | 原生 1 |
| 二区皇冰 11921746 | 原生 0 | 原生 1 |
| 雷皇冰 11023649 | 请求 0 改为停止请求 19 | 原生 1 |

规则限定当前任务、地图、昼夜、实际区域和原请求。GU 每次解析都先走原函数，过滤其它地图、夜间、非目标任务、非 0/1 请求以及显示区域不同步的情况。19、20 直接透传。当前地图库未就绪或没有符合条件的 19 时保持原请求。回家球、重入以实际到达区域为准。回调只返回这一次的请求号，不保存静音、切换全局银行或接管退出时的音量恢复。地图卸载和战斗淡出仍由 GU 处理。

维护时先核对当前地图 STQR。规则入口在 frontier-monster-runtime/map_bgm.rs 的 ROYAL 和 select，实际宿主在 combat/map_host.rs。GU 原生入口只能选择当前地图库中的请求。其他银行、未核实停止请求不能直接套用。通用 Host/Router 留给持有完整切换接口的宿主。M108 属于原生动作，随原声轨播放。

从 GU 根目录运行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk --runtime-log Forge.log --json`。核对 runtime_evidence.map_routes 和 map_mismatches。DS142 map resolver install requested 仅表示请求安装，实际命中看 DS142 map quest。日志对连续相同选择去重，无记录不算通过。若遇 resolver unavailable，保留原生，核对目标版本和入口冲突。检查器记录请求选择，不能证明扬声器已经播放或静音。

双端分别手测普通→雷→二区→雷。每场观察接任务入场、进入战区、开战与脱战、回家球、猫车、重入、退出后再进其他任务。雷皇冰仅 a00 停止地图曲，环境音和战斗曲不应中断。二区需独立可用的任务宿主，未随本次包开放。

本次仅更新共享运行包。SDK 配置 consumer_release 固定为 1.4.1，复用其已核对的九份候选和构建回执。下一次重编怪物时同步更新个体构建版本及 consumer_release。
