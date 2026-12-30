# Windows 构建与发布

按 [README](../README.md) 配置 Rust GNU 和 MinGW-w64，安装提供 ChineseSimplified.isl 的 Inno Setup，将 ISCC.exe 加入 PATH。使用 PowerShell 7 运行以下命令。

```powershell
./build.ps1
```

输出位于 build 目录。默认构建不签名。公开发布前核对版本、第三方许可、安装包与签名更新包内容，检查 SHA-256。不要上传个人配置、历史报告、测试日志或签名私钥。
