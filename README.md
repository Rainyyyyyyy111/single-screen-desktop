# 一屏归桌

简体中文 · [English](README.en.md)

在 Windows 11 上同时使用多块显示器时，把鼠标移到想看桌面的那一屏，按 **Win + D**，只收起这一屏的窗口。再按一次，或点同一屏任务栏的最右端，就能还原。另一屏上的文档、视频或会议可以继续显示。

**[下载 Windows x64 版](https://github.com/Rainyyyyyyy111/single-screen-desktop/releases/latest/download/SingleScreen.exe)** · [版本说明与校验值](https://github.com/Rainyyyyyyy111/single-screen-desktop/releases/latest)

## 使用

双击 `SingleScreen.exe` 即可运行，默认只在当前登录会话生效。如果正在使用旧版 SmartCollapse 工具包，请先退出 SmartCollapse 和它的绿色 H 托盘脚本。

- **用键盘**　把鼠标放在目标屏幕上，按 **Win + D**。长按 D 只触发一次。
- **用鼠标**　点目标屏幕任务栏最右端的「显示桌面」。如果副屏没有系统按钮，可以点水平任务栏最右端 8 个逻辑像素宽的区域。悬停时会出现一条细线。普通应用覆盖该位置时，点击交给应用。
- **退出**　右击通知区域的「一屏归桌 · Win+D」双屏图标，选择「退出并还原收起的窗口」。也可以在程序目录运行 `.\SingleScreen.exe --exit`。

每块屏幕独立记录本次收起的窗口。键盘和鼠标可以交替使用。还原时，原先最大化的窗口仍然最大化，原先已最小化的窗口继续收起。跨屏窗口按占用面积最大的显示器归属。

## 实现与兼容性

一屏归桌是单进程 Rust 程序。输入线程处理按键和点击，主线程异步发出窗口操作。每个收起的窗口都有临时标记，还原前会核对标记和进程，避免打开后来复用同一句柄的其他窗口。

已在 Windows 11 原生水平任务栏上测试。权限更高的窗口可能会阻止操作。若强制结束程序，可以从任务栏手动打开仍然最小化的窗口。

## 编译

在 Windows x64 的 Rust 开发环境中运行以下命令。编译图标资源需要 Windows SDK（MSVC）或包含 GCC 和 binutils 的 MinGW-w64（GNU）。

```powershell
cargo build --locked --release
```

生成物位于 `target/release/single-screen-desktop.exe`。v0.1.0 使用 Rust 1.100.1 和 `x86_64-pc-windows-gnu` 工具链构建，可执行文件只依赖 Windows 系统 DLL。

## 测试

在 Windows 11 25H2（26200.9974）的两块实际显示器上，自动键鼠输入验证了按键收起后点击还原、点击收起后按键还原、长按去重、退出还原、点击后拖离，以及应用窗口遮住副屏热区时的行为。输入测试仅操作测试进程创建的窗口。另在隔离桌面上用正式 EXE 验证了两个进程、十二个窗口的按屏收起和还原。

要复现双屏输入测试，先退出正在运行的本程序，让两块屏幕的任务栏保持可见。测试驱动需要 Python 和 pywin32。

```powershell
cargo build --locked --release --features acceptance --target-dir target/acceptance
python tests/desktop_acceptance.py target/acceptance/release/single-screen-desktop.exe
```

同机各启动三次，取空闲私有提交内存（Private Bytes）的中位数。旧版 SmartCollapse 1.2.0 和 AutoHotkey 2.0.33 两个进程合计 **5.93 MiB**，一屏归桌为 **2.63 MiB**。实际占用会随 Windows 版本和任务栏环境变化。
