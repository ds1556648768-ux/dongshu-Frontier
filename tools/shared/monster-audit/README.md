# GU 通用怪物移植静态审计

统一登记用 `DS_PORT.register(&DEFINITION, 原注册函数)`，每份定义独立持有 Registration。按需选 HUNTER、CONTACT、SKILLS，保留原注册后端和销毁回调。已有专属回执不得被统计回调取代。同步维护 dongshu-Frontier-SDK/monsters.json，交付前运行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk`。未启用宿主单列。

公共接口统一由 [dongshu-Frontier SDK](../../../sdk/README.md) 管理。沿用团队 mhgu-sdk 和原服务标识，按需查询 FHR、HCM1/HQC1、FSK1、翔虫与疾替。缺失时仅暂停相关功能，禁止重复发布、私挂同一钩子或覆盖团队 SDK。交付运行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk`，附加 `--mods-root` 比对现装。静态匹配后仍须分别手测双端。

优先复用 [SDK 1.4.2 九类公共能力](../../../sdk/docs/combat.md)。按需接入异常与挣脱、弹体与区域、原表 AI、特效音效、阶段与断尾、直接命中归属、演出与 BGM、地图返场、多实例与联机。按物种分开记录源表、实际调用、包内回读和双端手测。换主须单列私有状态，禁止宣称全物种已联网。

本工具只对照本地 GU 文件与既有报告。

## 从 GU 根目录调用

使用 Python 3.11 以上和团队 mhgu-mods/tools/frontier_quest.py。项目同盘有工坊时使用 tool_activity.job，异地可用 GU_WORKSHOP 指向 equipment_workshop，WORKSHOP_CALLER 填实际调用者。程序只向标准输出写结果，工坊另记活动。

```powershell
$dir = '.\GU共享开发包\monster-audit'
python -B -X utf8 "$dir\audit.py" "$dir\profiles\miru.toml"
$profiles = (Get-ChildItem "$dir\profiles" -Filter '*.toml' -File).FullName
python -B -X utf8 "$dir\audit.py" @profiles --json
```

单个配置可加 `--installed-arc 完整路径` 只读比较实际 ARC 的配置表，列出变动表和 HDE 差异行。不推断装机位置，不检查 NRO 是否已加载。默认从工具所在 GU 根解析项目，支持 --root、--tools、--layouts。退出码 0 只表示已检查字段一致，1 有差异，2 文件、配置或结构异常，3 特效或交付核对未齐。批量汇总优先级为 2、1、3、0。摘要最多列前八项差异，--json 含全部。pending 是人工记录的未决问题，任何退出码都不会自动关闭。空白覆盖不算通过。

## 接入新物种或变体

1. 复制最接近的 profiles 配置，填 name、scope、project、arc、tag、layout。项目路径相对 GU 根，资源、绑定和报告相对 project。一个变体一份配置，勿将独立战斗件当正式任务包。
2. layouts.toml 定义表路径，{tag} 由配置替换。可用 [members] 直接覆盖具体成员完整路径。新命名新增布局，同一格式不必改程序。只支持当前 GU HDE、HTS、BDD 二进制结构，DTT 选填。格式改变需另加读取器并先验证。不能套用另一物种的命中或位标志含义。
3. counts 为可选已知快照。HDE 每行 32 字节，引用 HTS 组。BDD 每体 44 字节，HTS 每体 48 字节。核头、长度、索引、有限坐标和半径。essence 按 offset + 部位序号 × stride + field 读取 DTT 字节，须先确认该物种布局及精华依据。
4. 可选 bindings 读团队 Rust ATTACK_ 常量及 source row 注释，windows 核 ATTACK_WINDOW_FRAMES 等于预延迟加有效期。collision 使用既有黑雌格式 CSV，仅对照 selected 中有 GU joint 的实体，按原导出顺序复核关节、门、标志及 BDD 肉质和硬直部位。保留 unused、源独有和控制记录在旧报告中的分类。CSV 不含完整端点，不能据此证明原版几何等价。
5. [[reports]] 指明 JSON 行数组、索引字段和 GU 字段到报告键的映射。complete=true 才要求全行覆盖。[[samples]] 固定独立样本，index 是 GU 零基索引。可用 delay、active、window、power、reaction、group、flags（字节 8、9、11）、status_amount。源编号写入 label，区分原作目标和旧包实值。没有独立依据就放进 pending。报告或版本变了先核来源，禁止用待查文件自身数值覆盖基准来消除差异。

## 样本对照依据

| 配置 | 既有记录，非本工具运行结果 | 首先检查 |
|---|---|---|
| [黑雌火](profiles/unknown.toml) | 历史说明（工作区 `../../unknown-23605/碰撞审计工具.md`） | 107 攻击、30 受击体，核既有反应与碰撞报告，DTT 精华 |
| [妖化黑狐龙](profiles/miru.toml) | 进度（工作区 `../../mi-ru/当前进度.md`） | 98 攻击、52 受击体，源 38 行预延迟 12 加有效 8 应为 20 |
| [霸种弩岩](profiles/odiba-overlord.toml) | 进度（工作区 `../../odibatorasu/当前进度.md`） | 核对私有攻击与形状成员、共用体碰撞、地面 68 和空亡 77/78，97 独立记录 |
| [普通灼零](profiles/elzelion-normal.toml) | 进度（工作区 `../../elzelion/当前进度.md`） | 27 行，若 GU 11 仍为 2 应报告与原反应 3 的差异。GU 24 即使为 2 也不能证明冻结已接 |
| [极型灼零](profiles/elzelion-extreme.toml) | 独立件报告（工作区 `../../elzelion/extreme-R32/evidence/source-ai-r33/r36_route_readback.json`） | v1.0.5 的 16 HDE 和 13 HTS，历史 native_rows 只覆盖部分攻击 |

优先本地处理路径错误、失效报告、生成表与资源不同步及已有映射的差异。同一原因只抽一条代表路径核实，再批量修复。本工具无法证明实际 AI 起播、运行时伤害、受击表现、联机或 Switch，仍按各项目进度单列。

## 招式特效核对

按团队[怪物移植第 5、6 节](https://github.com/super-wzk/mhgu-mods/blob/HEAD/docs/porting/monsters.md)、[粒子与原生回调](https://github.com/super-wzk/mhgu-mods/blob/HEAD/tools/mhfz-monster-port/docs/presentation.md)及 [ChildClock](https://github.com/super-wzk/mhgu-mods/blob/HEAD/crates/mhfz-sdk/README.md)区分转表、回调、生成、清理及实机观察。原版条件和反例先独立登记，禁止用 GU 的 direct 表或待验 CSV 生成预期。

在本工具目录运行。配置含 fx_profile 时普通命令自动核对对应候选。战斗表路径仍按主配置，FX 行另列成品目录。--installed-arc 只比战斗表。

~~~powershell
python -B -X utf8 audit.py profiles/unknown.toml --fx-only --json
python -B -X utf8 audit.py profiles/unknown.toml --fx-only --fx-package dist/T150-R4-Windows
~~~

- 退出 1 表示观察到差异，先修对应调用。退出 3 表示缺证据，按 pending 继续核对可查的分支，其他开发照常。手测项单列，不因待手测停止整项开发。无 FX 配置时，普通模式明确显示 NOT_CHECKED，--fx-only 返回 3。
- 新物种在主配置顶层指定相对配置文件的 fx_profile。参照[黑雌火示例](profiles/fx/unknown.toml)，文件内路径均相对物种项目。更换候选更新 package，不覆盖历史报告。需同格式 action-audit.json、成品 candidate.json、readback.json、FX-review 下 variants、children、motion-events 三份 CSV、团队绑定及 ARC。缺文件或未知布局按输入错误处理。
- event 记录原版入口、构造器、攻击行、排除的子类型、子轨顺序、重复次数、延时、间隔、寿命与偏移。conditional 指定源动作报告中的条件字段。按动作、阶段、朝向核对候选声明。calls、counts、sections 分别比对去注释后的源码片段、调用点计数、历史发射表。检查器只支持该格式，调度方式改变时应重新核对对应原版条件。
- 同名 NRO 与当前构建哈希相符才附加工作区源码及绑定比对。历史表仅能指出报告差异。历史转换绑定属于回归基准，不能证明已发现全部原版调用。retime 必须写明前后采样和理由，保留同帧顺序。新增未使用轨道不能直接归为原版不可达。
- 成品 ARC 读取 PEL、EFL 引用和 LMT。静态匹配不能证明源码与成品逐指令一致、实际触发次数、跟随轨迹、颜色、深度及回收。按团队[成品回放与实机指南](https://github.com/super-wzk/mhgu-mods/blob/HEAD/plugins/em057_11-howling-zinogre/docs/validation.md)对照起手、峰值、收招、中断与换区。

### 23605 样本

原版普通火球触地爆燃，片段 139 跳过。R4 历史报告缺 8 个片段、82 个条件组合。R5 历史清单曾显示零差异。按现有源码重算，3:54 的片段 100 仅在阶段 8 选择发射表，阶段 1～7 与历史清单及攻击报告不符。飞行和落地共用这 7 组，不重复计数。仍需确认原作实际可达性。R5 动作事件有 275 条在窗口内，51 条位于六个空动作槽。六条已调用父路线尚未独立核实原版条件，八条未见调用。

### 自动生成程序特效清单

配置 reader 为 shell_markers 时，[读取器](fx_shells.py)从源动作报告枚举身份，从 GU routes、弹体表、插件动作分派、标记和阶段分支重算。constructor、row、skip_subtype 从原版攻击报告筛选预期，另以动作条件字段补足条件发射。禁止从候选报告回填原版预期。特效编号与原版回调的对应关系仍需有来源。

使用上面的 --fx-only --json 命令。fx.program_variants 保留所有条件组合，含空集。fx.inventory 列出有程序调用的片段及采样区间。FX-review.stale_program_calls 列历史清单差异。当前运行只读，不覆盖历史报告。源码与候选 NRO 的构建文件不匹配时不生成清单，旧报告仅用于回溯。

此适配器针对当前弹体和场景代码结构。条件并集包括需要碰地、目标或状态成立才会发生的调用，不能推断逐帧触发和实际次数。未解析结构、未归属编号及缺失的独立证据须继续核查。新代码形态扩展读取器，勿补手填片段清单。

## 交付与选招交叉核对

沿用上方 $dir。指定 --mods-root 后还会按 tag 在各 Mod 的标准目录定位唯一敌人 ARC，与基准表比对。显式 --installed-arc 优先。零个或多个匹配时保留待核，不猜挂载顺序。只读比对本地文件，不调用游戏或自动安装。以下两个可选参数独立使用。--export-zip 只接收单个物种的一个 ZIP。--mods-root 指向本次测试端的 mods 目录。--installed-arc 仍仅针对单独指定的战斗表。

~~~powershell
python -B -X utf8 "$dir/audit.py" "$dir/profiles/unknown.toml" --mods-root $mods --export-zip $zip --json
~~~

- 复用 shell_markers 的动作窗口和包内 LMT。按原始权重表、分支两侧和 Tail 跳转分类特效差异，按动作、阶段、朝向合并。selector.discrepancies 中的宏是可能到达该请求的末端宏。没有宏时仍需查强制动作和缺脚本。scene_samples 是独立窗口边界，扩散事件另从源码提取对照。场景时钟不按动作帧截断。历史版本不借用当前源码证明运行。
- 已有 FX 配置时 [delivery] 继承 package、mod、plugin、built、src、arc。其他项目可单独提供这些相对工程路径和名称。适用含 candidate.json 路径哈希表的候选。requires 列必需 NRO，services 将外部提供者映射到二进制服务标记。参考 profiles/unknown.toml。缺配置显示 NOT_CHECKED，显式请求交付检查时返回未齐。注册、版本兼容与实际挂载顺序须另验。
- 采用团队 frontier_quest.members 读取成品。对照基准及交付战斗表、候选文件、插件哈希、gu-mod.json、可选装机与导出包。delivery_rows 为发生变化的 HDE 行及可解析字段。导出包按相同目录后缀比对，允许外层文件夹及说明文件。检查到旧版本差异先查变更记录，不能直接回滚。
- 可选 build_map 只解析 Python 顶层常量字典。health 用单个任务槽的 EXT 血量索引、DTT 和指定 resident 计算初始 HP。固定门槛仅支持文件中唯一的 ctx.health().0 小于或小于等于整数。动态公式、运行时改值、不同目标平台或不确定覆盖要另核。服务路径、源码标记与窗口仅属静态证据。按实际项目提供独立来源，不能从被查文件生成预期值。

## 多工程候选与装机复查

从 GU 根运行。检查器只读本地文件，单次遍历所有顶层配置。去掉 --mods-root 可单独看离线候选。更新候选时同步切换对应配置的成品、清单及来源，不自动选择日期最新的临时件。

~~~powershell
$dir = '.\GU共享开发包\monster-audit'
$profiles = (Get-ChildItem "$dir\profiles" -Filter '*.toml' -File).FullName
python -B -X utf8 "$dir\audit.py" @profiles --mods-root $mods --json
~~~

- 黑狐采用结晶 r2 配套，核全包哈希并分别检查本体与跨目录共享文件。霸种弩岩采用原生死亡收尾候选。普通灼零采用 T4 集成包，留意 replace_only。极型采用古塔 v1.0.5，单独检查两条任务和外部地图。保留历史证据，允许已解释的版本差异显示。
- delivery 的 manifest、hash_key、manifest_prefix 指向已有校验记录。native 默认 romfs/nativeNX，点号表示直接交付 nativeNX 内容。nro_key 指向既有成品哈希。quests 适用于首个大型怪为目标物种的 GU 任务，核对独立 EXT 和 ARC、物种与变体、三项等级。tune 配合 resident 估算初始 HP，不包含运行时重算。
- 通过 motions 核对声明的 LMT 槽及长度。RESOURCE_ONLY 表示自动读取候选敌人 ARC 与松散 PEL，检查 EFL 引用。未解析引用应继续查共享库。缺原始招式对照时即使引用完整也保留 FX_INCOMPLETE，不能证明演出、挂点、音效或实际判定。
- required_map_provider 按清单比对已装地图。map_reference 仅在原文件哈希匹配时按 ARC 成员归因。provider_markers 与 provider_candidate 用于查现装及离线供方线索，无法证明服务已注册。NOT_FOUND 为未找到安装，DIFFERENT 为文件有别，MATCH_LISTED 只覆盖列出文件，配套共享文件另看 companion。候选和旧装机不同不能单独判定移植错误。


## 共享服务双向检查

在 GU 根目录运行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --services --json`，默认检查[边境怪物共享依赖 1.4.2](../../../runtime/monster/README.md)。用 `--service-package frontier-monster-runtime/dist/1.0.1` 选择版本，用 `--mods-root MHGU-1.4-Test/Windows-MHGURecomp/mods` 附加现装比较。核对两种归档、散列、SDK、消费清单与 NRO 标记、挂载冲突和已知旧提供方。未安装的可选怪物不算缺件。返回 0 表示所查静态字段一致，1 为差异，2 为读取错误。未注册宿主与实际结算仍须另验。

### 本地运行路径验收

静态回读仅核对构建和文件。使用同一次启动的 Forge 日志核对真实注册和首次动作更新。把示例中的包名替换为本次实测对象，可重复指定。缺少请求的回执时检查返回非零。用 --mods-root 另核已装版本。没有运行记录时保持 UNOBSERVED，分支结果看 runtime_evidence.event_counts 和实际游戏表现。天翔原甲板单独查看 deck_review，禁止以竞技场结果替代。

```powershell
python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk --runtime-log Forge.log --require-tick 15-unknown-23605 --json
```

## 冻树 Frontier Runtime 1.4.2

怪物开发保留统一注册、按实例调用和离场清理三个位置。进入团队怪物就绪回调后，先调用 `if let Some(reason) = ds_sdk::runtime::startup(bind) { forge::log::prelude::info!("FRT1 {}", reason); return; }`，其中 bind 是当前无参 extern "C" 回调。服务晚到会唤醒已排队入口。线程错误、队列不可用或版本冲突须按日志修复并重启。只有 FRT1 就绪后才注册本版怪物，技能和武器继续按需发现各自接口。

交付执行 `python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk`，核对服务提供者、插件声明和实际构建输入。静态结果与 DS140 register、tick 日志分别记录。

[生命周期与联机接入](../../../sdk/docs/combat.md#统一生命周期与联机状态) 复用 FRT1 实例分发和团队网络序号。检查九个候选和二区皇冰内部宿主，独立核实物种载荷与换主回执。

[个体构建配置](../../../runtime/monster/variants.json) · [同物种不同个体隔离与验收](../../../runtime/monster/README.md#同一物种的不同个体)。同一宿主按个体参数分别编译，检查完整登记号、任务、插件、挂载和独立构建记录。

地图曲按任务、区域和原生请求分流。复用 [Runtime 地图选曲说明](../../../runtime/monster/map_bgm.md)，禁止覆盖共用音轨。战斗曲和地图曲分开验收。
