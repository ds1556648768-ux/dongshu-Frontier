# 通用迁悠种移植工具

适用于边境迁悠种回移 GU 1.4。以 [团队极吼工程](https://github.com/super-wzk/mhgu-mods/blob/HEAD/plugins/em057_11-howling-zinogre) 为参考，怪物、任务、地图、变种、PAC 后缀和强度均由外部输入决定。首次新物种验证见金色恐暴龙交接（工作区 `给Dot的金色恐暴龙验证指令.md`）。

## GU 共享离线工具链

每个新 PowerShell 会话先执行以下命令。仅影响当前会话，自动接入 Rust nightly、Forge 1.5.0、Unicorn 2.1.4 和团队裸转换器。无需重装或修改锁文件。

```powershell
. F:\GU\toolchain\Use-GU.ps1
cargo forge --help
python -B -c "import unicorn;print(unicorn.__version__)"
```

在插件根目录执行 cargo forge build --release。使用项目自己的 target，勿将 CARGO_TARGET_DIR 指向其他工程。团队提供的打包脚本会自行调用 Forge。优先复用共享 vendor，旧工程独立依赖缓存只在有实际差异时保留。mhfz-monster-port 为裸转换入口，完整 AI 继续用各插件的行为扩展。启动脚本不修改用户环境变量或系统 PATH。

## 入口

在 F:\GU\GU共享开发包\senyu 工作。使用 Python 3.11+。paths.toml 内相对路径从 GU 根目录计算，换机器只改路径和工具链。新建物种配置只要 species 数组，可选 project 与 overlay，命令行全局参数优先，放在子命令前。项目按团队的 emNNN_VV-name 目录格式命名。overlay 指包含 romfs 的单个 Mod 根目录。下列命令均不安装。

```powershell
$env:WORKSHOP_CALLER='Dot'
python -B -X utf8 senyu.py howling.toml discover --quest 55919
python -B -X utf8 senyu.py howling.toml inspect
python -B -X utf8 senyu.py deviljho.toml discover
```

1. discover 调用工坊 quest_core.encounter_catalog 建索引，对命中任务用 quest_payloads、Quest 读取各昼夜季节文件，按相同字段分组，列出多目标、原区域、坐标、目标条件、强度、形态及 SD/HD PAC 候选。首次全库会产生解包缓存。索引按任务取代表文件，特殊变体另用可重复的 --quest 指定编号复查。未读出的资源不等于不存在。按源实际选表、阶段、终盘与派生判定最强个体，标题、颜色、后缀和数值不能直接定案。
2. init 在已选定原种与独立变种后生成 port.toml，拒绝覆盖。检查本机原种、已装 ARC、常用工程的 port.toml、源任务和标准 PAC，以团队 monster_port.actors 回读。局部查重无法代替团队正式登记。rank 取 EMD，hp 取原参数及项目校准依据，不能照抄任务强度字段。多实体补 entities 与实际出生逻辑。
3. resources 调用团队 mhfz-monster-port；behavior 使用独立工程 assets/Cargo.toml 中 Extensions 的行为编译扩展。两者在执行后读 ARC 和 bindings 文件存在性，按原种路径归一后对照成员内容。--full 列出变化和新增路径。不要自动拼骨架、替换动作或删除同名资源。裸转换不含完整 AI。行为扩展提示仅看源码入口，必须另查源脚本、EMC、运行时执行、命中和恢复。
4. package 复用项目 package.py 与 frontier_monster.package_monster，按团队格式准备 Cargo 工程、专属 assets、运行时、quest.json、奖励和语言表。建议依赖引用用绝对路径或相对独立工程重算。封包后自动 inspect。构建需要 Rust、团队锁定依赖、可执行 cargo-forge 和项目所需的 Python 依赖。团队已有 Cargo.lock 时不改锁。若已有自用构建脚本能产出相同布局，可直接 inspect。不能将其他怪物定制的转换器二进制视为裸 CLI。
5. inspect 调用团队 actors、source_species、quest_data、reward_manifest、members，按主从实体核对命令成员与 main.emc、实际任务清单、任务 ARC 目录、NRO 头和现有地图文件线索。该步骤不会验证全部 EXT/QDL 坐标、骨架语义、回调可达性或联机行为。需要表级核对时沿用 [monster-audit](../monster-audit/README.md)。

## 新工程命令

以下变量由已核实的物种与任务决定。$project 是独立插件目录，$work 是其外部输出目录。每次转换选择一个尚不存在的输出子目录。resources、behavior 和 package 默认只列命令，实际构建时加 --execute。init 直接写入新配置。

```powershell
$base = @('-B','-X','utf8','senyu.py',$profile,'--project',$project)
python @base init --quest $quest --source $pacStem --target $guBase --variant $variant --rank $rank --hp $hp
python @base resources --out "$work\raw" --execute
python @base behavior --out "$work\behavior" --execute
python @base package --out "$work\overlay" --execute
python @base --overlay "$work\overlay" inspect
```

团队参考在仓库内只读，不能就地改造。这里只负责接线和静态核对，不替代物种自己的行为扩展。

## 静态基准

2026-12-19。独立读取极吼 port.toml 得 em146_b、57、11，预期 (11 << 8) | 57 = 2873。quest.json 三条任务 11000001 至 11000003，地图 70。直接用团队 members 读 GU 原种 609 个成员、已装极吼 1007 个。工具回读以上字段一致，ARC 命令与外置 EMC 均为 3776 字节且逐字节相等。路径和类型对照有 19 项变化、988 项新增、590 项仅原种存在、0 项相同。55919 六份任务读出地图 97、战区 461、形态 11、强度 55。只核对了既有资料与成品。本轮没有执行新物种 init 或实际转换、构建、装机与游戏验证。

附加参数：discover --details 使用现有工坊读取器附上每个源文件的任务时限、体型、原奖励组和实际出生记录；native-donor --native-quest 读取纯净 GU 的 EXT/QDL 双实例布局，分别报告同一物种下的各个实际 BOSS_SET；init --resources-only 可先建立不注册的资源工作树，不接受未证战斗数值。Windows 按工具链路径解析 Cargo 的绝对可执行文件，必要时显式指定 --cargo-home；保持原 Cargo.lock。

### 可选：原作浮点距离选择器

`exact-selector` 是可选 Cargo 库，不改变既有调用或默认 `0x16`。从团队 `behavior::Source` 读取已有 EMD 权重和四个距离，复用 `emc_selector` 的加权分支与宏槽分配，只改外层为 GU 原生三维 `0x77`，并为同一只物种的 DTT 提供配套 profile 0。调用方必须使用此配对 DTT，确认本物种采用附近已识别的真实头号目标、有效坐标和来源距离基点；不得把缺目标但未核实的动作作为默认候选。未知字段、动态偏移、复杂选择器、有其他 profile 的 DTT 都不会被静默覆盖。源码 `from_source` 和静态 `examples/readback.rs` 均不触发 Vita 行为模拟；未解决的动作或命中仍不要发布。
### 共享 SDT 判定族
若原作壳体创建器明确选择共享 SDT 族，调用团队转换器 Attack::sdt(...).in_sdt_family(id)。它对同一原生家族统一解析攻击行、几何、壳参数与辅助倍率，未选用时仍默认查该物种的表。该参数不会改变怪物身份、HDE 启动帧、攻击归属或玩家结算。确认无伤害的动作回调不能被加入伤害表。
## 原生描述符与资源转换

见 Dot 接入指令（工作区 `给Dot的迁悠资源与描述符接入指令.md`）。常量返回型提供方使用独立 descriptor 兼容库，原有团队工程保持不变。
