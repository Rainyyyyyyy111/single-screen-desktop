# Single Screen Desktop

[简体中文](README.md) · English

On Windows 11, move the pointer to the monitor whose desktop you want to see and press **Win + D**. Only the windows on that monitor minimize. Press the shortcut again or click the far end of the same taskbar to restore them. A document, video, or call on your other monitor stays in view.

**[Download for Windows x64](https://github.com/Rainyyyyyyy111/single-screen-desktop/releases/latest/download/SingleScreen.exe)** · [Release notes and checksums](https://github.com/Rainyyyyyyy111/single-screen-desktop/releases/latest)

## Usage

Double-click `SingleScreen.exe` to run it for the current sign-in session. If you use the earlier SmartCollapse bundle, exit both SmartCollapse and its AutoHotkey script (the green H in the notification area) first.

- **Keyboard.** Move the pointer to a monitor and press **Win + D**. Holding D triggers the action once.
- **Mouse.** Click **Show desktop** at the far end of that monitor’s taskbar. If a secondary monitor has no system button, use the last eight logical pixels of its horizontal taskbar. A thin line appears on hover. If an application covers that area, the application receives the click.
- **Exit.** Right-click the mint and indigo dual-monitor icon in the notification area and choose the exit command to restore the windows the program minimized. Its tooltip reads `一屏归桌 · Win+D`. You can also run `.\SingleScreen.exe --exit` from the executable’s directory.

Each monitor keeps its own list of minimized windows. You can use the keyboard to minimize and the mouse to restore, or vice versa. Maximized windows return maximized, and windows you had already minimized stay that way. A window spanning two monitors belongs to the one containing the larger part of it.

## Implementation and compatibility

The program uses one native Rust process. An input thread handles key presses and clicks, and the main thread sends window commands asynchronously. Before restoring a window, it checks a temporary marker and the owning process so that a newly created window reusing an old handle is left alone.

Tested with the standard horizontal Windows 11 taskbar. Windows may block operations on apps running with higher privileges. If the process is forcibly terminated, you can reopen minimized windows from the taskbar.

## Build

In a Windows x64 Rust development environment, run the following command. Building the icon resource requires the Windows SDK for MSVC or MinGW-w64 with GCC and binutils for GNU.

```powershell
cargo build --locked --release
```

The executable is written to `target/release/single-screen-desktop.exe`. Version 0.1.0 was built with Rust 1.100.1 and the `x86_64-pc-windows-gnu` toolchain. It imports only Windows system DLLs.

## Tests

Automated keyboard and mouse input on two physical monitors running Windows 11 25H2 (26200.9974) verified both input methods in either order, key-repeat suppression, restoration on exit, dragging off the button, and an application covering the secondary taskbar corner. The input test is restricted to windows owned by its test process. A separate test used the release executable on an isolated desktop with twelve windows across two processes to verify per-monitor minimize and restore.

To run the two-monitor input test, exit any running instance and make both taskbars visible. The test driver requires Python and pywin32.

```powershell
cargo build --locked --release --features acceptance --target-dir target/acceptance
python tests/desktop_acceptance.py target/acceptance/release/single-screen-desktop.exe
```

On the test machine, median idle private bytes across three launches were **5.93 MiB** for SmartCollapse 1.2.0 and AutoHotkey 2.0.33 combined, and **2.63 MiB** for Single Screen Desktop. Memory use varies with the Windows build and taskbar configuration.
