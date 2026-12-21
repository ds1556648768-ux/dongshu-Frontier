# dongshu-Frontier SDK 1.4.2

冻树 · GU 1.4 ARM32 · Windows 重编端与 Switch 共用接口。沿用团队 mhgu-sdk。此开发包不加载另一份 SDK，只在需要时发布启动队列，不装钩子。运行时和技能可分开升级。

## 接入

现有插件用自身锁定的 mhgu-sdk。在 src 下展开开发包的 src 内容至 frontier/，保留 mod.rs 和同级文件。在 lib.rs 中写入以下代码。GU 工程内也可让 #[path] 指向 dongshu-Frontier-SDK/src/mod.rs，无需复制。开发包本身不要放入 mods。

```rust
mod frontier;
fn on_game_thread() {
    if let Some(api) = frontier::skill_api() {
        // 使用当前调用者持有的来源句柄，按技能接口说明查询或授权。
        let _ = api.version;
    }
}
```

| 模块 | 入口 | 要求 |
|---|---|---|
| 猎人受击与异常 | hunter::api()、states()、lifecycle()、hunter_clock() 及各专属接口 | frontier_hunter_runtime.nro。使用攻击源、序号和最终结果，格挡或未扣血不能代替状态确认 |
| 怪物受击 | contacts()、coordinator() | frontier_contact_runtime.nro。任务主控 start 一次，按实例 bind、retire，终止时 end。原生队列接受量与 HP 分开核对 |
| 技能 | skill_api()，FSK1 | frontier_skills.nro 导出 V1 才可用。详见 [技能说明](docs/技能接口.md) 与 [C 头文件](include/frontier_skills_v1.h)。每个调用者独立 open_source，卸装撤销，退出 close_source |
| 翔虫与武器 | weapon::gauge、spend、recipes、actions、scroll、swap、commit、caps、action_caps、horn_book、ls_air、hh_air、wire_cue、signals | 继续使用原有翔虫、太刀、笛、疾替插件。先核能力再请求。消费票据只能提交或取消一次。缺少接口不自行扣虫 |

只在游戏线程的正常回调查询。缺接口、版本或表长不匹配时跳过相应功能并在后续正常回调重新查询。无表头的 FHR1、HCM1、HQC1、WBG1 按原名和四字标识匹配，不改变布局。WBS2 首字段是大小，FSK1 首字段是版本。不要在初始化时永久缓存缺失结果。不得热换已借用的函数表。

## 统一怪物注册

每个 MonsterDefinition 配一份静态 Registration。原来的资源校验和 when_ready 顺序保持不变，在原注册点调用以下入口。以猎人受击为例，假定已将开发包的 src 作为 frontier 模块接入。

```rust
use frontier::monster::{Registration, HUNTER};
static DS_PORT: Registration = Registration::new(HUNTER);
// 在原来的游戏线程就绪回调内
fn bind() {
    if !frontier::monster::accepts_variant(DEFINITION.entities) { return; }
    if let Err(err) = DS_PORT.register(&DEFINITION, mhfz_sdk::monster::register_port) {
        forge::log::prelude::error!("registration failed {:?}", err);
        return;
    }
    // 接续原有的成功处理，在实际事件中再找服务。
}
```

原来使用 mhgu_sdk::monster::register 的保持该函数为第二参数。register_port 会额外安装特效，不能随意互换。不要在统一入口外再次注册。空能力用 0，按需以按位或组合 HUNTER、CONTACT、SKILLS。注册成功才开放对应查询，团队后端仍处理物种冲突和返回值。每个插件沿用原生出生、销毁及任务回调，注册入口不主动创建任务代次，不碰武器钩子。

- HUNTER 使用 DS_PORT.hunter()。已有异常驱动继续处理自己的回执。仅观察时在 on_hunter_hit 中调用 DS_PORT.observe(ctx,hit)，on_destroy 中调用 DS_PORT.retire_observer(actor)。禁止覆盖已有专属处理。
- CONTACT 使用 DS_PORT.contacts() 与 DS_PORT.coordinator()。普通、极型灼零保留原主控规则。任务内仅一个主控 start 和 end，多个演员按 Life 区分。单主控适配不能当作多人或多主控已验证。
- SKILLS 通过 DS_PORT.skills() 按需取得 FSK1。无需求不声明、不打开来源。未找到时保持本体运转，后续真实事件重新查询。

工作区 monsters.json 记录实际宿主、入口、服务和候选名。未登记正式任务的宿主不生成可玩包。更新时先执行 frontier-monster-runtime/build.ps1，再用 assemble.py 创建新版本，最后运行 --frontier-sdk。核对入口、实际消费者 NRO、依赖和释放回调。原有直接查询 API 保留给旧插件和武器使用。

## 分发

- 开发者使用 dongshu-Frontier-SDK-1.4.2.zip。玩家无需安装开发文件。
- GU14-Frontier-Manager-1.4.2.zip 是共享运行时，目录保持 00-frontier-monster-runtime。复用现有同版安装，只保留一份。依赖原有 mhgu-sdk.nro。
- dongshu-Frontier-Skills-FSK1-03d78957.zip 是可选完整技能候选，包含技能表、资源和插件。不要只拷 NRO。涉及相同 resident 或技能表时先合并。旧技能包可继续独立工作，未导出 FSK1 的版本无法对外授权。
- 每个 mod 的 gu-mod.json 只声明真实必需的 NRO。旧黑狐可能自带 FHR，旧普通灼零可能含队列桥。切换前备份并移出旧提供方，不能叠装。旧 ABI 和原消费路径保留。团队原 SDK 不覆盖。

## 维护与检查

GU 工作区以 sdk.json 记录版本、接口权威来源及可选武器标记。变更原接口时同步对应文件，破坏兼容的签名必须新增服务名和标识。保留旧入口。同一协议勿在新怪物工程重新定义。开发 ZIP 使用源码模块。工作区 Cargo.toml 仅用于 ARM32 离线编译检查。

在 F:\GU 运行以下命令。打包时将 sdk.json 和 Cargo.toml 同步升至未占用版本。使用团队锁定的 GU 工具环境。

```powershell
python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk
python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk --mods-root MHGU-1.4-Test/Windows-MHGURecomp/mods --json
python -B -X utf8 dongshu-Frontier-SDK/manage.py --package
```

服务检查覆盖九份怪物候选、接口来源、技能候选和相邻挂钩的源码返回地址。现装模式另核已装可选插件的标记。标记不证明函数执行。HCM 从 0x177778 返回 0x177780，技能的正常攻击回调从该处继续，须手测一次接触只结算一次。两端分别确认缺依赖降级、技能授予与撤销、格挡、异常、死亡重接、太刀及笛切书和翔虫扣还。金恐与极耀仍是开发宿主。

## 公共战斗模块

见[九类公共能力、调用顺序和验证范围](docs/combat.md)。保留 v1 注册与服务接口。新远程分类需搭配 HCM 1.1.0。

### 本地运行路径验收

静态回读仅核对构建和文件。使用同一次启动的 Forge 日志核对真实注册和首次动作更新。把示例中的包名替换为本次实测对象，可重复指定。缺少请求的回执时检查返回非零。用 --mods-root 另核已装版本。没有运行记录时保持 UNOBSERVED，分支结果看 runtime_evidence.event_counts 和实际游戏表现。天翔原甲板单独查看 deck_review，禁止以竞技场结果替代。

```powershell
python -B -X utf8 GU共享开发包/monster-audit/audit.py --frontier-sdk --runtime-log Forge.log --require-tick 15-unknown-23605 --json
```

## 共享战斗服务 FRT1

冻树 Frontier Runtime 1.4.2 在原共享目录提供 frontier_combat_runtime.nro。九份配套候选均声明该依赖。升级时整套替换共享目录，运行包和管理器包二选一，保留团队 SDK 与独立的技能、武器插件。不要热替换。旧插件要使用新增服务需重编。

FRT1 负责弹体推进、区域计时、特效释放、受击回执与结晶流程、演出和 BGM 选曲、联机序号与收发检查。实际猎人状态由 FHR 提供，接触和任务代次由 HCM1/HQC1 提供。怪物保留原表、行为选择、弹体和区域实例、专属资源及同步载荷。离场按实例注销回执、取消攻击、释放特效与序号，换区按原机制处理。不得缓存猎人和怪物引用。跨插件用当前回调的演员地址与命中序号，地址不能跨帧代替实例代次。静态依赖核对不证明招式、联机或换主已实测。

怪物开发保留统一注册、按实例调用和离场清理三个位置。进入团队怪物就绪回调后，先调用 `if let Some(reason) = ds_sdk::runtime::startup(bind) { forge::log::prelude::info!("FRT1 {}", reason); return; }`，其中 bind 是当前无参 extern "C" 回调。服务晚到会唤醒已排队入口。线程错误、队列不可用或版本冲突须按日志修复并重启。只有 FRT1 就绪后才注册本版怪物，技能和武器继续按需发现各自接口。

[生命周期分发、快照字段与换主验收](docs/combat.md#统一生命周期与联机状态)

[同一物种的不同个体](docs/combat.md#同一物种的不同个体)

[地图宿主选曲与三任务验收](docs/combat.md)
