# Daylight

让 Windows 在指定时间切换浅色和深色外观。只调整系统和应用的颜色模式，保留壁纸、鼠标指针和声音方案。

**[下载 Windows x64 版 Daylight.exe](https://github.com/ershisiqiaomingyue/Daylight/releases/latest/download/Daylight.exe)** · [版本记录与校验文件](https://github.com/ershisiqiaomingyue/Daylight/releases)

## 使用

1. 下载并运行 Daylight.exe。设置窗口需要 Microsoft Edge WebView2 Runtime。
2. 开启「自动切换」，分别设置白天和黑夜的开始时间，点击「保存设置」。默认 07:00 切换为浅色，19:00 切换为深色。两个时间可以独立修改，也支持跨午夜。
3. 如需登录 Windows 后自动运行，勾选「开机自启」并保存。启动、唤醒或系统时间变化时，程序会根据当前时段校正外观。

点顶部的白天或黑夜可立即切换外观。手动切换到另一种外观会将两个时间恢复为默认值，并保留已经保存的自动切换和自启开关。

关闭窗口后，设置页退出，Rust 托盘进程继续计时。左键点托盘图标打开设置，右键可退出。退出后，定时切换暂停，直到下次启动。

## 本地设置

- 时间和自动切换状态保存在 `HKCU\Software\Daylight`。
- 启用自启时，程序复制到 `%LOCALAPPDATA%\Daylight\Daylight.exe`，并在当前用户的 `Software\Microsoft\Windows\CurrentVersion\Run` 下注册 Daylight。取消勾选并保存后移除该启动项。
- 要卸载，请先取消开机自启并保存，再从托盘退出。删除下载的 EXE 和 `%LOCALAPPDATA%\Daylight` 目录即可。若要清除时间偏好，也可删除上述 Daylight 设置键。

## 构建

在 Windows x64 上安装 Rust stable（MSVC）、Visual Studio C++ 构建工具与 Windows SDK。在项目根目录用 PowerShell 执行：

```powershell
cargo test --release --locked
.\build.ps1
```

输出为 `dist\Daylight.exe`。构建脚本对发布文件执行小于 1,000,000 字节的体积检查。界面嵌入 EXE，复用系统 WebView2 运行时。

开关动效改编自 [Amicro Classic Toggle](https://github.com/Subhan-code/Amicro--Micro-transitions-/blob/main/registry/ui/toggles/classic-toggle.json)，保留其 [MIT 许可](LICENSE-Amicro.txt)。
