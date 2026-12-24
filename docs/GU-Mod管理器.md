# GU Mod 管理器 2.1.1

在 Windows 上管理 GU 1.4 PC 重编版及 Switch SD 卡的 Mod。需要 .NET Framework 4.8。游戏端需先装好兼容的 Mod 加载器。

- [下载 GU Mod 管理器 2.1.1](https://raw.githubusercontent.com/ds1556648768-ux/MHGU-Frontier-Porting-Kit/main/tools/mod-manager/download/GU-Mod-Manager-v2.1.1.exe)
- 下载文件名为 `GU-Mod-Manager-v2.1.1.exe`，程序未做数字签名。

新增「任务分类」：自动扫描任务实际登记和资源，批量设置来源、保存玩家选择，并同步本端/双端分类。
详细作者文件格式及游戏侧插件见 [扩展任务分类开发者适配](GU-扩展任务分类开发者适配.md)。

## 使用

1. 关闭游戏并备份存档。运行 EXE，选择「重编版」或「Switch · SD 卡」，手动确认目标目录。
2. 拖入一个 Mod 压缩包、文件夹或 NRO。ZIP 可直接读取。7z、RAR 由 Windows 的归档库处理，系统无法读取时先解压再拖入。
3. 确认预览中的安装目录、替换范围与前置。卸载会按登记范围处理。点「回退上次」可恢复本工具最近的一次安装、更新或卸载。保留目录中的 `GU-ModManager-history` 才能回退。

Switch 通过已挂载的 SD 卡管理。加载器及游戏文件另行准备。

## 从源码构建

源码在仓库的 [tools/mod-manager](../tools/mod-manager) 中。使用 64 位 Windows 的 .NET Framework 4.8 编译器，从仓库根运行以下命令。

```powershell
powershell -NoProfile -File .\tools\mod-manager\build.ps1
```

EXE 输出到 `tools/mod-manager`，编译时嵌入仓库附带的三份索引。原有 `build.py` 和 `packages.py` 用于在维护工作区重建索引，需要本地交付清单和 Mod 包。常规编译运行上面的 PowerShell 脚本即可。
