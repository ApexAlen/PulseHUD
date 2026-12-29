<p align="center">
  <img src="docs/icon.png" width="110">
</p>

<h1 align="center">Pulse HUD</h1>

<p align="center">
  一款专注于游戏场景的 Windows 性能监控工具
</p>

<p align="center">
  <img src="https://img.shields.io/github/v/release/ApexAlen/PulseHUD?style=flat-square&color=00C896">
  <img src="https://img.shields.io/github/downloads/ApexAlen/PulseHUD/total?style=flat-square&color=blue">
  <img src="https://img.shields.io/github/stars/ApexAlen/PulseHUD?style=flat-square">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat-square">
  <img src="https://img.shields.io/badge/License-Noncommercial-orange?style=flat-square">
</p>

<p align="center">
  <a href="https://github.com/ApexAlen/PulseHUD/releases/latest">
    <b>📥 下载最新版本</b>
  </a>
  ·
  <a href="https://github.com/ApexAlen/PulseHUD/issues">
    问题反馈
  </a>
  ·
  <a href="CHANGELOG.md">
    更新日志
  </a>
</p>

在游戏画面顶部或底部用一行看清帧率、硬件状态和游玩时间。Pulse HUD 是一款面向 Windows x64 的源码公开的性能监控工具。它会识别前台游戏，切回普通应用时自动隐藏。你也可以关闭自动识别，只在选定的游戏中显示。

**v1.1.0** · Windows 10 / 11 x64 · C# / WinForms · [非商业使用许可](LICENSE)

> 仅限非商业用途。禁止 Claude 和 Claude Code 处理代码。Noncommercial use only. No Claude or Claude Code. 《[完整许可](LICENSE)》

![顶部横条示例，依次显示 FPS、1% Low、显卡、处理器、内存、运行时间和时钟](docs/hud.png)

## 本地监控版

启动 Pulse HUD 后，本地采集线程持续刷新主窗口和横条。关闭主窗口会保留托盘进程。右击托盘选择退出，或按 Ctrl + Alt + F10 完全退出。没有安装常驻系统服务。

“实时监控与显示”页提供 15 个独立开关、6 个位置、3 套配色和 4 档大小及不透明度。亮线标示位置，下方实时读数与横条使用同一份采样。可单独关闭横条或暂停采集。直接从游戏切回控制中心时尽量保留原游戏作为帧率目标。

## 开始使用

1. 使用安装包时，请选择 `PulseHUD-1.1.0-Setup-x64.exe`。已有旧版时，先退出正在运行的程序。源码 ZIP 用于自行编译。
2. 安装后从开始菜单启动 Pulse HUD。采集帧事件需要管理员权限。当前安装包采用自签名证书，Windows 可能提示未知发布者。
3. 保持「自动识别游戏」开启，点击「最小化到托盘」，再进入游戏。建议使用无边框窗口。双击托盘图标可恢复主窗口。

![控制中心预览，包含刷新间隔、位置、排除名单与指定游戏](docs/control.png)

## 控制横条何时出现

| 使用场景 | 设置方法 |
| --- | --- |
| 只在几款游戏中显示 | 关闭自动识别，将对应 EXE 加入「指定游戏」 |
| 全屏播放器被误判成游戏 | 将播放器加入「排除应用」 |
| 游戏打开后没有横条 | 刷新运行列表，把实际渲染画面的游戏进程加入「指定游戏」 |
| 横条挡住游戏界面 | 在顶部、底部的左、中、右六个位置中切换 |

规则按 EXE 文件名匹配，不区分大小写。同名程序共用规则，**排除优先**。自动识别会参考持续出帧情况、游戏目录、进程名和窗口大小，可能出现误判。独占全屏或受保护的窗口可能无法显示横条。

| 快捷键 | 操作 |
| --- | --- |
| `Ctrl + Alt + F8` | 暂停或恢复横条 |
| `Ctrl + Alt + F9` | 切换横条位置 |
| `Ctrl + Alt + F10` | 退出程序 |

## 如何理解读数

- **FPS 与 1% Low**　FPS 按最近一秒的平均提交帧间隔计算。1% Low 取最近 30 秒最慢 1% 帧的平均间隔换算为帧率，至少需要 100 帧。切换前台进程后重新积累样本。存在多个交换链时选择当前提交帧率最高的一条。
- **GPU 与 CPU**　依次显示占用率、温度、频率和电压。缺少传感器读数时显示「—」。Windows 报告的 CPU 频率有时仅反映基础频率。
- **内存与时间**　显示已用物理内存、总容量、使用率和本地时间。运行时长从前台进程启动算起，包含暂停和后台时间。
- **刷新间隔**　可选 100、250、500、1000 或 2000 毫秒，默认 500 毫秒。帧事件独立采集，传感器自身的更新速度可能更慢。

## 兼容性与数据处理

需要 Windows 10 2004 或更新版本的 x64 系统及 .NET Framework 4.8。当前显卡采集使用 AMD ADL，针对 Radeon RX 7900 XT 开发。CPU 温度和电压目前仅匹配 Ryzen 7 9700X，需要另装 [HWiNFO64](https://www.hwinfo.com/) 并开启共享内存。其他硬件可能只能显示部分数据。

横条采用独立的鼠标穿透窗口，不向游戏注入代码。PresentMon 持续接收系统图形事件，Pulse HUD 在本地按前台进程过滤。排除应用会停止对该目标的帧统计和显示，系统事件采集仍在运行。规则保存在 `%LOCALAPPDATA%\PulseHUD\rules.ini`，卸载时保留。

[详细使用说明](docs/使用说明.txt) · [版本记录](CHANGELOG.md)

## 从源码构建

在 Windows x64 使用 PowerShell 7。构建脚本调用随 .NET Framework 安装的 64 位 C# 编译器。首次构建从 [PresentMon 2.6.1](https://github.com/GameTechDev/PresentMon/releases/tag/v2.6.1) 下载官方命令行程序并校验固定 SHA-256。离线构建可预先放到 build/PresentMon.exe。

~~~powershell
./build.ps1 -CompileOnly
~~~

这会编译并执行规则、设置与帧统计测试。安装 [Inno Setup 7.1.1](https://jrsoftware.org/inno-setup/downloads) 和简体中文语言文件，然后指定 ISCC 路径生成安装包。

~~~powershell
./build.ps1 -Iscc 'C:\Program Files\Inno Setup 7\ISCC.exe'
~~~

产物位于 build/。自建版本默认无签名。正式签名时先执行 -CompileOnly，用自己的代码签名证书签署主程序，再执行 -PackageOnly -Iscc 指定编译器，最后签署安装程序。不要将密钥提交到仓库。


## 参与开发

欢迎提交硬件兼容性报告和 Pull Request。反馈问题时请附上系统版本、CPU 和 GPU 型号、游戏窗口模式、复现步骤及预期结果。截图前请遮挡用户名和个人路径。提交代码前请运行构建脚本中的测试。

## 使用许可

仅限非商业使用。允许在许可范围内学习、修改、编译和分享。禁止商业使用，禁止通过 Claude、Claude Code 或接入 Claude 的第三方工具读取、处理或训练本项目代码。再分发须附上完整许可并保留版权及第三方声明。详见 [Pulse HUD 非商业使用许可协议](LICENSE)。

本项目公开源码，采用自定义限制性许可。提交贡献前请确认你有权按该协议授权所提交的内容。请勿使用 Claude 处理本仓库代码或配置接入 Claude 的自动审查。

安装包包含 Intel PresentMon 2.6.1，随附[上游版权及许可声明](vendor/PresentMon-License.txt)。HWiNFO 和显卡驱动适用各自的许可条款。


