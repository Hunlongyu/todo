# <img src="assets/logo.png" width="36" height="36" alt=""> todo

todo 是一款 Windows 本地离线待办工具，使用 Rust 和 [CPUI](https://github.com/DEEIX-AI/cpui) 构建。打开就是任务列表，在底部写下一件事，按 `Enter` 即可添加。

**[下载 Windows x64 单文件版](https://github.com/Hunlongyu/todo/releases/latest/download/todo.exe)** · [查看版本和 SHA-256 校验文件](https://github.com/Hunlongyu/todo/releases/latest)

下载后双击 `todo.exe` 即可运行，免安装。

## 界面预览

宽窗口在左侧显示列表导航。缩窄窗口后，当前任务列表占满窗口，点左上角菜单即可切换列表。图中为示例任务。

<img src="设计稿/01-任务列表.png" width="640" alt="宽窗口，左侧为列表导航，右侧为当前任务">
<img src="设计稿/02-窄窗口.png" width="236" alt="窄窗口，任务按单列排列，底部为输入框">

## 使用

- 点击任务标题就地编辑，按 `Enter` 保存，按 `Esc` 取消。
- 点击圆圈完成任务，展开「已完成」可查看或恢复任务。
- 点击星标，跨列表的重点事项会集中显示在「重要」里。
- 创建列表来归类任务。通过任务的「⋯」菜单可移动或删除任务。
- 按标题搜索所有列表，点击搜索结果即可跳转到任务所在的列表。

任务和列表自动保存在 `%LOCALAPPDATA%\QingTodo\tasks.json`。备份时复制这个文件即可。若需更换存储位置，可在启动前设置环境变量 `TODO_DATA_DIR`。旧版设置的 `QINGTODO_DATA_DIR` 仍然有效，两者同时设置时优先使用 `TODO_DATA_DIR`。

## 软件更新

Windows x64 版默认在启动后于后台检查 GitHub Releases。发现新版本时，程序会下载 EXE，核对文件大小和 SHA-256 后安装，下次打开时生效。离线时仍可正常使用任务列表。

点击列表导航底部的「检查更新」，可以手动检查版本，也可以关闭自动更新。使用 v0.1.0 的用户第一次升级需要退出程序，下载新版 `todo.exe` 覆盖原文件。[下载最新版](https://github.com/Hunlongyu/todo/releases/latest/download/todo.exe)

## 从源码构建

在 Windows x64 上安装 Rust 稳定版（1.89 或更高版本），以及 Visual Studio Build Tools 的「使用 C++ 的桌面开发」工作负载和 Windows SDK。在项目根目录运行以下命令。

```powershell
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
```

可执行文件位于 `target\x86_64-pc-windows-msvc\release\todo.exe`。

## 发布

GitHub Actions 会在 `main` 分支推送及拉取请求时测试并构建 Windows x64 版本。发布新版本时，更新 `Cargo.toml` 和 `Cargo.lock` 中的项目版本，提交后推送同版本的标签（例如 `v0.1.1`）。工作流会创建 GitHub Release，上传 `todo.exe`、`SHA256SUMS.txt` 和供客户端检查版本的 `update.json`。
