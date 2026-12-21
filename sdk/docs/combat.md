# 公共战斗模块 · 1.4.2

继续通过 Registration 进入团队后端。下列模块编入使用方，不产生第二个全局钩子。每只怪物仍提供原始数据、条件观察和专属演出资源。

| 使用时机 | 公共入口 | 使用方职责 |
|---|---|---|
| 猎人受击、异常与挣脱 | status::current_life、reconcile、PendingAction，crystal::update | 用同一猎人、来源、序号与真实动作确认成立。按 HunterStep 推进，结晶用原生进度和终止动作回执，换区或重生清理。其他状态继续使用 hunter 服务自身协议。 |
| 投射物与持续区域 | world::Shots、Exposure | 按实例持有。发射后 tick，退场 close。相同持续伤害共用一个覆盖时钟，以最长有效重叠时间计一次。 |
| 原表选招和动作 | ai::execute、dispatch、motion_clock | 保留原权重与随机数刷新时点。导出表要验证可达性与循环退出。观察缺失返回 Wait，回调切动作后停止派发旧事件。 |
| 特效与音效 | media::Units、audio | 只追踪自己发出的单元。释放回调防止误停复用槽，单实例中断丢弃自己的句柄。音效沿用团队 MonsterAudio 和 play_monster_event。 |
| 阶段、破坏、断尾 | stage::threshold、breaks、groups、detach | 传入原阈值与部位规则。屏蔽无效破坏哨兵，控制端确认破坏与挂点后交给 GU 生成离体对象。断尾动作、掉落模型、剥取表仍由怪物提供。 |
| 近战、弩弹和箭 | origin::direct、contacts() | HCM 1.1.0 从任务名册确认归属。0 未知、1 近战、2 弩、3 弓。旧二进制只认 1 时要重编。未知不可补猜属性或蓄能，接受量与实际 HP 分开核对。 |
| 专属演出与配乐 | performance::cues、Playback、select_loop | 演出事件走左闭右开时间窗。按场景和实例选曲，演出期间让出循环，提交换区后等到达回执。 |
| 场地、单向门、猫车 | arena::Route、transition::Transfer | 门表与落点沿用地图资源。door 供任务核对，respawn 与 arrival 仅处理猫车。submit 后核对双方身份、血量、区域和阶段，再 commit。 |
| 同场多怪和联网 | network::Roster、PhaseAction、FormAction、send_snapshot、receive_snapshot | 同一任务代次按实例登记，最后一只退出才结束。动作包保留四字布局，增量快照为序号加三字数据，先校验载荷再收序号。每个出生实例单独持有 ActionSequence，换控制端时重新确认状态。 |

## 验收边界

原始动作、专属判定和场地资源不随 SDK 生成。独立快照只同步调用者明确定义的字段。涉及更多私有状态的物种须在交接时验证完整性，不得用满血初始值覆盖战斗中的状态。HQC1 同时只有一个任务主控。在线双方须核对插件版本。静态编译和封包回读不能确认引擎事件顺序。

双端分别核对两个猎人用不同武器打同一目标、同场先退一只、控制端切换、动作中断后再次选招、场地返场不重播、异常挣脱与死亡重接。

## 1.4.2 本地复审

- 极灼零只把已确认的直接接触计入双侧磨损。未知伤害参与扣血对账，异常批次丢弃，不重建力量值。换主通过原生快照和动作包交接已进入战斗的阶段、两侧等级与耐久、冷却和选招条件。冷却余帧精度为 1/128，计数保留判断所需的上限。私有动作中断回中立，不传本地句柄。第一份有效检查点到达前无法还原未收到的状态。不要把没有检查点的中立恢复记成接管成功。
- 黑雌火按实例推进特效。全体退场清理仅用于本地离开场景。阶段与护盾在变化时发送，稳定时每 120 场景帧补发，失败后 15 帧重试。护盾还要符合当前动作帧窗。
- 帝征龙按猎人、序号、来源配对。缺失来源且候选不唯一时不启动。叼取动作确认后才撤下同猎人的其他候选。
- 天翔正式甲板使用 formal-original-deck，放在 review-only。缺少登记时编译产物仅作准入诊断。native-arena-local 的结果不能交作甲板证据。
- 从一轮 Forge 日志核对 DS140 register 后是否收到同包 tick。phase_tx 与 phase_rx 分别由发送端和接收端记录。contact、takeover、no_checkpoint、carry 和 deck_arrival 分开解释，事件次数不能替代对伤害、时序或返场的验收。

## 共享战斗服务 FRT1

冻树 Frontier Runtime 1.4.2 在原共享目录提供 frontier_combat_runtime.nro。九份配套候选均声明该依赖。升级时整套替换共享目录，运行包和管理器包二选一，保留团队 SDK 与独立的技能、武器插件。不要热替换。旧插件要使用新增服务需重编。

FRT1 负责弹体推进、区域计时、特效释放、受击回执与结晶流程、演出和 BGM 选曲、联机序号与收发检查。实际猎人状态由 FHR 提供，接触和任务代次由 HCM1/HQC1 提供。怪物保留原表、行为选择、弹体和区域实例、专属资源及同步载荷。离场按实例注销回执、取消攻击、释放特效与序号，换区按原机制处理。不得缓存猎人和怪物引用。跨插件用当前回调的演员地址与命中序号，地址不能跨帧代替实例代次。静态依赖核对不证明招式、联机或换主已实测。

怪物开发保留统一注册、按实例调用和离场清理三个位置。进入团队怪物就绪回调后，先调用 `if let Some(reason) = ds_sdk::runtime::startup(bind) { forge::log::prelude::info!("FRT1 {}", reason); return; }`，其中 bind 是当前无参 extern "C" 回调。服务晚到会唤醒已排队入口。线程错误、队列不可用或版本冲突须按日志修复并重启。只有 FRT1 就绪后才注册本版怪物，技能和武器继续按需发现各自接口。

### 统一生命周期与联机状态

SDK 1.4.2 扩展 FRT1。原 152 字节的函数顺序保持不变，新表为 164 字节。升级共享目录并重启后再加载新消费者。保留团队 SDK、独立技能和武器插件。每个怪物只装一个版本，禁止同时装两套 Runtime。

- 在 `runtime::startup` 就绪后调用一次 `ds_sdk::lifecycle::subscribe(on_life)`。回调类型为 `fn(&ds_sdk::lifecycle::Event)`。同一函数去重，必要时 `unsubscribe`。回调在游戏线程同步执行，不持有注册表锁。只读取当前事件中的副本。不要在事件内递归驱动同一实例。
- 团队出生回调调用 `lifecycle::spawn(ctx)`，动作更新调用 `frame(ctx, action)`，原生换区调用 `area(ctx, from, to)`，原生销毁调用 `destroy(actor)`。明确的中断用 `interrupted(ctx, next)`，其余由前一动作未结束且切换或重入推断。不要据推断补发攻击、伪造硬直或当作伤害回执。可选 `hit` 与 `receipt` 只传猎人和序号，实际结算仍查 FHR。
- `event.has(...)` 按位检查。一次通知可同时包含 FRAME、INTERRUPT、DEATH、AREA 或 CONTROL。SPAWN 和 DESTROY 标记实例边界。INITIAL 表示从首个样本补建，不能冒充原生出生。用插件、演员、种类、set_id、revision 和 generation 隔离实例。控制者 256 表示当前没有控制者。换区按物种规则清理，死亡撤销快照，销毁释放该实例。任务代次继续由 HQC1 提供。
- 十个样本都接收控制权和生命周期变化。需要同步专属数据的物种再用 `network::Channel(epoch)`。每个实例一条检查点流，epoch 取本地任务代次，跨任务复用地址须先销毁或 reset。无额外代次时以出生与销毁严格配对。继续使用团队 Codec，不能另建传输钩子。
- 四个 u32 的第 0 字低 16 位留作序号，发送前置零。高 16 位和余下三字仍由物种定义。`publish(ctx, words, mask, dt, period, retry)` 在显著变化或间隔到期时提交，返回 None 或 (是否提交成功, 是否变化)。`receive(ctx, words, validate)` 先校验物种字段，再由团队 ActionSequence 校验出生、控制者和序号。换主时检查 `latest(ctx)` 的远端标记，验证载荷并应用成功后才调用 `consumed(ctx)`。失去授权、无合法快照或已死亡时禁止凭空补状态。
- 黑雌火保留阶段、护盾及动作校验。极灼零保留高位标志、双侧蓄能及冷却字段。黑狐原形态动作包占满四字，禁止覆盖低位序号。其余工程按实际协议接入，控制权通知不能证明已同步私有 AI 或资源。
- 构建后按完整个体配置读取 `frontier-monster-runtime/target/v/<key>` 的独立记录。普通皇冰与二区皇冰同名，禁止复用最后一份同名 .d。九个交付候选与二区内部宿主分开登记。DS140 life 只记录出生、换区、死亡、销毁和控制者变化。用同场日志分别核对 register、tick、phase_tx、phase_rx、takeover 及实际恢复结果。无日志保留 UNOBSERVED。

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
