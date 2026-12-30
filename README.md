# Pulse HUD 3.0.1

在游戏顶部查看 FPS、1% Low、CPU、GPU 和内存数据。切换窗口后继续跟踪同一个游戏，游戏退出时自动生成本局报告。适用于 Windows 10 2004 及以上版本和 Windows 11 x64。

[下载安装包](https://github.com/ApexAlen/PulseHUD/releases/download/v3.0.1/PulseHUD-3.0.1-Setup-x64.exe) · [发布说明与校验文件](https://github.com/ApexAlen/PulseHUD/releases/tag/v3.0.1) · [更新记录](CHANGELOG.md)

> [!IMPORTANT]
> 使用、修改或分发前请阅读 [许可协议 2.0](LICENSE)。本项目源码公开，禁止未经授权的商业用途。Anthropic 及协议第四条列明的关联机构、个人与用户不获授权，包括私人使用。禁止交给 Claude、Claude Code 等指定系统处理。二次开发与各级再分发须遵守相同条款。

![Pulse HUD 3.0.1 主界面](docs/control.png)

## 安装要求

从 3.0.1 起必须运行 Setup-x64.exe 完成安装。主程序启动时会检查本机安装登记和程序路径，请从开始菜单启动。已安装 3.0.0 的用户可以在程序内更新。此前从压缩包运行的用户请先退出程序并备份 Records，再使用安装包并在首次启动前迁移记录。请勿覆盖已有的历史数据库。

## 第一次使用

1. 推荐下载 Setup-x64.exe，结束游戏后运行。安装器会尝试关闭目标目录的旧程序，可直接升级 2.3.0 或 3.0.0。主程序和安装器使用自签名证书，Windows 可能显示未知发布者。请从本仓库 Releases 下载并核对 SHA-256。
2. 默认安装或复用 PawnIO 驱动，以读取受支持的 CPU 温度和功耗。安装包已包含驱动，可离线使用。
3. 以管理员身份运行 PulseHUD.exe，在「监控与显示」点击指标卡片即可开关。21 项指标可独立选择，顶部可预览位置、主题、缩放和透明度。建议从 500 ms 开始，可选 100、250、500、1000、2000 ms。
4. 使用无边框全屏启动游戏。若未识别，请在「游戏规则」指定实际游戏 EXE；排除名单可阻止指定进程显示监控条。多显卡自动匹配不成功时请在开局前手选显卡。
5. 保持 Pulse HUD 在后台运行。游戏退出后进入「性能统计」查看报告。历史不会按数量自动清理，可在记录管理中删除。主界面可开启开机自启动。

| 快捷键 | 功能 |
| --- | --- |
| Ctrl + Alt + F8 | 显示或隐藏监控条 |
| Ctrl + Alt + F9 | 切换位置 |
| Ctrl + Alt + F10 | 退出程序 |

## 硬件与兼容性

Rust 原生主程序内置帧采集和硬件适配，无须另开 PresentMon 或 HWiNFO。仍需显卡厂商的显示驱动。AMD Ryzen 7 9700X 与 Radeon RX 7900 XT 已在本机验证。Intel CPU、Intel 显卡与 NVIDIA 显卡提供基础适配，未在实体机验证。缺少权限、硬件接口不支持或样本不足时显示「—」。部分独占全屏、受保护游戏或其他图形 API 可能无法显示或采集。

## 更新与数据保留

检查更新读取 ApexAlen/PulseHUD 的 GitHub 最新正式版。启动检查默认关闭。确认下载后，校验大小、SHA-256、内置公钥签名、版本和架构。下载期间可取消。缺少签名更新附件或摘要时只提供发布页。再次确认后退出，更新助手仅替换主程序。启动失败或 20 秒内未检测到响应窗口时尝试恢复上一版。断电、助手被终止及稍后发生的崩溃不在自动恢复范围内。必要时退出应用，将 PulseHUD.exe.previous 复制回 PulseHUD.exe 或重新安装。涉及驱动或数据库迁移的版本应使用安装包。

配置保存在 %LOCALAPPDATA%\PulseHUD\pulse3.ini，首次读取旧配置。游戏历史保存在 EXE 旁的 Records\history.sqlite3。首次建库可导入同目录 sessions.tsv 或旧版 LocalAppData 报告。迁移保留原 TSV。独立目录如需旧版安装目录的记录，请在首次运行前把原 Records\sessions.tsv 复制到新目录的 Records 中。新库不会自动清理，记录管理删除新库中的记录，不会修改旧备份。多个版本请勿同时开启自启动。

## 统计口径与边界

通过 ETW 统计 DXGI 和 D3D9 的成功 Present 调用，以 QPC 开始时间计算间隔，排除 TEST 和失败调用。这是应用提交 FPS，不能推断真实上屏、丢弃或生成帧数。D3D11 单交换链已验证，其他图形 API 或保护环境可能无数据。实时 FPS 窗口 1 秒，实时 1% Low 最长 30 秒。整局以有效间隔数除以总时长，1% Low 取最慢 1% 帧间隔的均值换算，向上取整，不足 100 个间隔显示 —。暂停不会跨段累积。多交换链按采样期选择间隔最多者，检测到并发链或事件丢失会标记不完整，此类报告不用于性能结论。

硬件报告为全系统有效采样的算术平均值与采样峰值。AMD Radeon RX 7900 XT、Ryzen 7 9700X 和 0x620105 表在本机测试。CPU 电压为参考遥测，Windows 频率为各核报告值中的最高值，MCLK 为实际时钟。Intel CPU 在支持封装温度时尝试 DTS 和 RAPL。其他受支持的 Ryzen 使用 Tctl 控制温度和封装能量差分，不能将 Tctl 等同于裸片温度。Intel CPU 未做实机验证。NVIDIA NVML、Intel IGCL 显卡接口已编译，未做实体卡验证。各传感器按驱动可用性显示，未读到的数据保持 —。

## 本地构建

Windows x64、PowerShell 7、Rust stable GNU 和 MinGW-w64，确保 gcc 和 windres 在 PATH。使用 ./build.ps1 -CompileOnly 构建单文件程序。生成安装器需额外配置带简体中文语言文件的 Inno Setup。首次打包缺少驱动安装文件时，脚本会下载固定版本并验证 SHA-256 与签名。编译时不要设置 PULSE_TEST_MUTEX，此变量仅供并行测试。单元测试用 cargo test --release --locked。D3D11 对照测试使用 tests/dxcheck.c 编译为 dxcheck.exe，与 Rust 测试 EXE 同目录，在管理员环境执行测试 EXE --ignored --exact engine::matrix。网络、管理员及交互测试默认跳过。

## 验收说明

现有实测为本机短时测试，未完成五轮游戏负载、长时稳定性、GPU 开销、独占全屏、Windows 10 和多厂商硬件矩阵验证。尚不能宣称性能预算达标。


## 签名更新包

PowerShell 7 下使用 sign-update.ps1。源代码只包含公钥。独立分支应在首次编译前使用 -Initialize -Key 指定新的私钥绝对路径，并将私钥保存在源码目录之外。该操作更换内置公钥，已有用户无法用旧公钥验证新分支。密钥文件使用 Windows 当前账户 DPAPI 加密，请保留可恢复的账户及密钥备份。发布者每次构建完成后以 -Key、-Exe、-OutDir 提供绝对路径，对最终签名的主程序打包。仅主程序兼容升级时，在对应 v版本 的 GitHub 正式版附上 PulseHUD-版本-Update-x64.phu。此文件由更新助手读取，无须用户双击。包包含 RSA-3072 SHA-256 签名、版本及 x64 主程序。请勿上传密钥文件。
