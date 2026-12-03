# 单屏桌面

Windows 11 x64 原生 Rust 工具。双击 `SingleScreen.exe` 后，把鼠标移到要操作的屏幕，按 **Win + D** 即可收起这块屏幕上的窗口。在同一屏再按一次，或点击任务栏最右端，即可还原。两种操作可以交替使用。

**[下载 Windows x64 可执行文件](https://github.com/Rainyyyyyyy111/single-screen-desktop/releases/latest/download/SingleScreen.exe)** · [版本说明与校验值](https://github.com/Rainyyyyyyy111/single-screen-desktop/releases/latest)

主屏使用系统「显示桌面」按钮所在的位置。副屏有系统按钮时使用它的位置，否则在可见的水平任务栏末端提供 8 个逻辑像素宽的点击区域，悬停时显示一条细线。普通应用覆盖该位置时，点击交给应用。

一个 EXE 即可运行。开机启动由用户自行决定，程序默认只在当前登录会话运行。若正在使用旧版 SmartCollapse 工具包，请先退出旧版和它的绿色 H 托盘脚本，再启动本版。

右击通知区域的「单屏桌面 · Win+D」图标，选择「退出并还原收起的窗口」。也可在程序目录运行 `.\SingleScreen.exe --exit`。

## 窗口行为

- 每块屏幕分别保存本次收起的窗口。程序记住普通和最大化状态，跳过操作前已最小化的窗口。跨屏窗口按占用面积最大的显示器归属。
- 每个窗口附有一个临时标记。还原前核对标记和进程，避免把后来复用同一窗口句柄的新窗口打开。
- 输入线程只处理按键和点击，窗口操作由主线程异步发送。两个入口共用同一份记录。长按 D 只触发一次，带其他修饰键的组合交给系统。
- 支持本机已测试的 Windows 11 原生水平任务栏。权限更高的窗口可能由 Windows 阻止操作。强制结束进程后，仍可从任务栏手动打开已经最小化的窗口。

## 编译

在 Windows x64 的 Rust 开发环境运行：

```powershell
cargo build --locked --release
```

生成物是 `target/release/single-screen-desktop.exe`。本次交付使用 Rust 1.100.1 的 `x86_64-pc-windows-gnu` 工具链，PE 导入表只包含 Windows 系统 DLL。

## 验证

在 Windows 11 25H2（26200.9974）和两块实际显示器上，用自动生成的键鼠输入验证了主屏与副屏的交叉还原、普通和最大化窗口、已最小化窗口、长按去重、操作两屏后退出还原，以及点击后拖离和应用遮住副屏热区。双屏输入测试使用仅允许操作测试进程窗口的构建。另在隔离桌面用交付的正式 EXE 验证了两个进程、十二个窗口的按屏收起和还原。

要复现双屏输入测试，先退出正在运行的本程序，保持两块屏幕的任务栏可见。测试驱动需要 Python 和 pywin32。

```powershell
cargo build --locked --release --features acceptance --target-dir target/acceptance
python tests/desktop_acceptance.py target/acceptance/release/single-screen-desktop.exe
```

同机新旧版各启动三次，启动完成后在空闲状态取样，以三次的中位数报告私有提交内存（Private Bytes）。旧版 SmartCollapse 1.2.0 和 AutoHotkey 2.0.33 合计 **5.93 MiB**，本版 **2.63 MiB**。常驻进程从两个降到一个。内存数字随 Windows 版本和任务栏环境变化。
