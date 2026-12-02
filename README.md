# <img src="assets/logo.png" width="36" height="36" alt=""> todo

[![下载次数](https://img.shields.io/github/downloads/Hunlongyu/todo/total?style=flat-square)](https://github.com/Hunlongyu/todo/releases)

todo 是一款 Windows 本地待办工具。任务保存在这台电脑上，离线也能按列表整理、标星和搜索。

**[下载 Windows x64 单文件版](https://github.com/Hunlongyu/todo/releases/latest/download/todo.exe)** · [版本日志](CHANGELOG.md) · [反馈问题](https://github.com/Hunlongyu/todo/issues)

下载后双击 `todo.exe` 即可运行，免安装。在窗口底部输入第一项任务，按 `Enter` 添加。

## 界面预览

下图为宽、窄两种窗口布局的设计示意。宽窗口常驻左侧导航。窄窗口点左上角菜单，导航面板会从左边缘滑入，填满标题栏下方到窗口底部的高度。动画跟随 Windows 的动画效果设置。

<img src="设计稿/01-任务列表.png" width="640" alt="宽窗口，左侧为列表导航，右侧为当前任务">
<img src="设计稿/02-窄窗口.png" width="236" alt="窄窗口，任务按单列排列，底部为输入框">

## 使用

- 点击任务标题就地编辑，按 `Enter` 保存，按 `Esc` 取消。
- 点击圆圈完成任务，展开「已完成」可查看或恢复任务。
- 点击星标，跨列表的重点事项会集中显示在「重要」里。
- 创建列表来归类任务。通过任务的「⋯」菜单可移动或删除任务。
- 按标题搜索所有列表，点击搜索结果即可跳转到任务所在的列表。

## 窗口和托盘

下次打开时，todo 会回到上次查看的列表，包括自己创建的列表和「重要」。在搜索时退出，则回到搜索前的列表。窗口会恢复上次的位置、尺寸和最大化状态。上次使用的显示器断开时，窗口会回到主屏幕的可见区域。

点击导航底部的齿轮打开「设置」。以下两项默认关闭。

- **最小化到托盘**。最小化窗口或点击右上角的关闭按钮，todo 都会留在托盘运行。点击托盘图标恢复窗口，右键选择「退出」可结束程序。
- **开机自启**。当前用户登录 Windows 时，todo 会自动启动并进入托盘。

## 软件更新

打开「设置」即可看到当前版本。点击「检查更新」，如果有新版，可选择「更新并重启」。运行最新版时会显示「已是最新版本」。将鼠标停在托盘图标上，提示的第二行也会显示版本号。

todo 默认在启动后检查更新。发现新版时，宽窗口会在导航底部显示下载图标，窄窗口的图标在菜单按钮旁。点击图标即可下载并重启，当前列表和未提交的草稿会一同恢复。关闭后台检查后，仍可从设置中手动检查。

程序优先从 GitHub Releases 获取更新。遇到限速、连接失败或校验失败时，会依次尝试 `gh-proxy.org` 和 `gh-proxy.com`。安装前会验证更新清单的 Ed25519 签名，并核对 EXE 的大小和 SHA-256。自行下载时，可在发布页找到 `SHA256SUMS.txt`。[最新发布](https://github.com/Hunlongyu/todo/releases/latest)

使用 v0.2.0 时，安装更新后需再次启动应用。使用 v0.1.0 时，需手动下载并替换一次 `todo.exe`。若曾关闭后台检查，可删除数据目录下的 `automatic-updates.off` 后重新启动。

## 数据与备份

任务和列表自动保存在 `%LOCALAPPDATA%\QingTodo\tasks.json`，备份时复制该文件即可。若需更换存储位置，可在启动前设置环境变量 `TODO_DATA_DIR`。旧版的 `QINGTODO_DATA_DIR` 仍然有效，两者同时设置时优先使用 `TODO_DATA_DIR`。

## 从源码构建

todo 使用 Rust 和 CPUI 构建。在 Windows x64 上安装 Rust 稳定版（1.89 或更高版本），以及 Visual Studio Build Tools 的「使用 C++ 的桌面开发」工作负载和 Windows SDK。在项目根目录运行以下命令。[CPUI 项目](https://github.com/DEEIX-AI/cpui)

```powershell
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
```

可执行文件位于 `target\x86_64-pc-windows-msvc\release\todo.exe`。
