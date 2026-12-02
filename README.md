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

再次打开应用时会回到上次使用的列表。在搜索时退出，会回到搜索前的列表。窗口也会记住上次的位置、尺寸和最大化状态。上次使用的显示器断开时，窗口会回到主屏幕的可见区域。

导航底部的齿轮可以分别开启「最小化到托盘」和「开机自启」，两项默认关闭。开启「最小化到托盘」后，最小化或关闭窗口都会将 todo 收到托盘。点击托盘图标即可恢复窗口，右键选择「退出」可结束程序。开启自启后，当前用户登录 Windows 时 todo 会安静地进入托盘。

## 软件更新

Windows x64 版启动后会在后台检查版本。只有发现新版时才显示下载图标，宽窗口在左侧导航底部，窄窗口在菜单按钮旁。点击图标即可下载、安装并重启，重新打开时会恢复当前列表和未提交的草稿。断网时可继续处理任务。

设置中会显示当前版本。即使关闭了后台检查，也可点击「检查更新」立即查询，发现新版后可选择「更新并重启」。将鼠标移到托盘图标上也能看到当前版本。

更新直接访问 GitHub Releases 下载地址。遇到限速、连接失败或文件校验失败，会依次尝试 `gh-proxy.org` 和 `gh-proxy.com`。程序用内置公钥验证发布清单的 Ed25519 签名，并在安装前核对 EXE 的大小和 SHA-256。

v0.2.0 会按旧机制安装，下次启动进入新版。使用 v0.1.0 时需手动覆盖一次 EXE。若曾关闭后台检查，可删除数据目录下的 `automatic-updates.off` 后重新启动。[下载最新版](https://github.com/Hunlongyu/todo/releases/latest/download/todo.exe)

## 从源码构建

在 Windows x64 上安装 Rust 稳定版（1.89 或更高版本），以及 Visual Studio Build Tools 的「使用 C++ 的桌面开发」工作负载和 Windows SDK。在项目根目录运行以下命令。

```powershell
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
```

可执行文件位于 `target\x86_64-pc-windows-msvc\release\todo.exe`。

## 发布

GitHub Actions 会在 `main` 分支推送及拉取请求时测试并构建 Windows x64 版本。发布时更新项目版本并推送同版本标签（例如 `v0.2.1`）。标签工作流使用仓库密钥 `TODO_UPDATE_ED25519` 为清单签名，与客户端内置的 `assets/update-key.hex` 公钥核对后，发布 `todo.exe`、`SHA256SUMS.txt` 和 `update.json`。
