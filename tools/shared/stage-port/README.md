# GU 区域资源转换

在 GU 根目录执行。使用 Use-GU 配置的 MHFZ_DAT 和 MHGU_ROMFS。按物理场景编号读取 stage/stNNN.pac，保留原坐标。已构建时只需加载环境并运行最后一行。

```powershell
. F:\GU\toolchain\Use-GU.ps1
$env:WORKSHOP_CALLER = 'Codex'
cargo build --locked --offline --release --manifest-path .\GU共享开发包\stage-port\Cargo.toml --target-dir F:\GU\toolchain\build-stage
python -B .\GU共享开发包\stage-port\stage.py 129 126 139
```

可单独指定一个区域。改转换规则时将 129 放在首位，与灼零 source-room-assets 中的两份原始基准逐成员比对，失败即停止后续转换。工具监视器使用同盘 MHF cn/equipment_workshop/tool_activity.py。MinGW 构建目标目录需保持英文路径。

## 转换范围

- build.rs 从两个二进制工程读取私有函数，在独立构建目录生成 shared.rs。团队 mhfz-stage-port 提供场景、材质、贴图和 ARC 处理，灼零 extreme-R32/stage-converter 提供 material_sources 和 raw_collision。上游函数名或源码结构变化时核对提取位置。
- Entry[0] 主模型配 Entry[3] 贴图，通过无摆放的临时对象交给团队转换器。Entry[31] 中有摆放记录的普通 NSO 同时按原变换加入。重复摆放目前报错，未摆放和可破坏对象单独提示。沿用团队静态场景过滤和白天色彩槽。
- Entry[2] HITS 生成地面、墙、地面壳、墙壳和镜头五份 SBC。保留原坐标，沿用灼零的坡度及深渊过滤。镜头碰撞由地面与墙组合生成。
- out 下每区各有 visual 和 collision 两份 unassigned ARC。写入后按类型、路径、解包字节逐成员核对。失败时旧成品可能仍在，以当前命令退出状态为准。
- 当前只读标准 stage 包，未合并 stage-hd。未生成 SIS、昼夜环境、动态机关、地图注册或任务绑定。此处输出用于后续装配，不能直接安装。
