# Pulse HUD

**Windows 游戏顶部性能监控条 · Rust / Win32 · x64**

游戏中实时查看 FPS、1% Low、CPU、GPU 和内存数据。切到其他程序时继续跟踪同一个游戏进程，游戏退出后自动生成本局报告。

> [!IMPORTANT]
> 使用、修改或分发前请阅读 [许可协议 2.0](LICENSE)。本项目源码公开，禁止未经授权的商业用途。Anthropic 及协议第四条列明的关联机构、个人与用户不获授权，包括私人使用。禁止交给 Claude、Claude Code 等指定系统处理。二次开发与各级再分发须遵守相同条款。

[下载安装版](https://github.com/ApexAlen/PulseHUD/releases/download/v2.3.0/PulseHUD-2.3.0-Setup-x64.exe) · [便携版](https://github.com/ApexAlen/PulseHUD/releases/download/v2.3.0/PulseHUD-2.3.0-Portable.zip) · [校验值与版本说明](https://github.com/ApexAlen/PulseHUD/releases/tag/v2.3.0) · [更新记录](CHANGELOG.md)

![Pulse HUD 2.3.0 监控与显示页面](docs/control.png)

## 开始使用

1. 在 Windows 10 2004 或更高版本、Windows 11 的 x64 系统上安装，或将便携包完整解压到受信任的目录。程序需要管理员权限，自签名版本可能显示未知发布者。
2. 打开「监控与显示」，从 19 项指标中选择需要的内容，预览位置、配色、比例和透明度。刷新间隔可设为 100、250、500、1000 或 2000 毫秒。
3. 启动游戏，建议使用无边框全屏。若没有自动识别，在「游戏规则」中添加实际游戏 EXE。排除名单优先。切到桌面也会保留横条，按 Ctrl + Alt + F8 可暂时隐藏。
4. 退出游戏后打开「性能统计」。在「记录管理」中翻页、查看或删除报告。记录保存在安装目录下的 `Records/sessions.tsv`，没有自动清理期限。同一安装目录的用户共享记录。

| 快捷键 | 操作 |
| --- | --- |
| Ctrl + Alt + F8 | 显示或隐藏性能栏 |
| Ctrl + Alt + F9 | 切换位置 |
| Ctrl + Alt + F10 | 退出程序 |

关闭主窗口后程序驻留托盘，双击图标即可返回。首页的开机自启动默认关闭，开启后在当前账户登录时通过任务计划程序以最高可用权限启动。请使用其他普通用户无法修改的目录。

## 指标和兼容性

- 随附 PresentMon 采集帧间隔。1% Low 按最慢 1% 帧的平均耗时换算，少于 100 帧时留空。后台限帧也会影响报告，硬件统计为系统采样均值和峰值。
- 主要适配 Ryzen 7 9700X 与 Radeon RX 7900 XT。Radeon 指标来自 AMD 驱动。受支持的 Ryzen 温度、电压、PPT 与内存时钟需要另装 [PawnIO](https://pawnio.eu/)，无需 HWiNFO 共享内存。未知指标显示为 —。
- 独占全屏和部分反作弊环境可能限制显示。升级前建议先结束游戏，避免丢失尚未结算的报告。详见[使用说明](docs/使用说明.txt)。

## 从源码构建

在 Windows x64 上准备 PowerShell 7、Rust stable GNU 和 MinGW-w64，确保 gcc 与 windres.exe 在 PATH 中。

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
rustup override set stable-x86_64-pc-windows-gnu
./build.ps1 -CompileOnly
```

脚本下载并校验 PresentMon，运行测试后将程序写入 build 目录。生成安装包还需带简体中文语言文件的 Inno Setup，见[构建说明](docs/GITHUB.md)。

## 许可与第三方组件

[完整许可](LICENSE)适用于本项目自有内容。未经许可使用可能被依法追究责任并要求赔偿。第三方组件遵循[各自许可](vendor/ThirdParty.txt)，不受项目自有许可替代。
