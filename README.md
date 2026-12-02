# <img src="assets/logo.png" width="36" height="36" alt=""> todo

[![下载次数](https://img.shields.io/github/downloads/Hunlongyu/todo/total?style=flat-square)](https://github.com/Hunlongyu/todo/releases)

轻量、离线的 Windows 本地待办清单，单文件免安装，打开即用。

**[下载 Windows x64 单文件版](https://github.com/Hunlongyu/todo/releases/latest/download/todo.exe)** · [更新日志](CHANGELOG.md) · [反馈问题](https://github.com/Hunlongyu/todo/issues)

![todo 界面预览](assets/screenshots/preview.png)

## 特性

- **本地离线**：数据保存在本机，无需账号与联网，下载 `todo.exe` 双击即可使用。
- **分类与标星**：支持自建列表归类任务、标星汇总重要事项以及跨列表搜索。
- **自适应窗口**：宽窗口双栏展示，窄窗口自动切换为侧边导航抽屉。
- **记忆状态**：重新打开时自动恢复上次查看的列表与窗口位置、大小。
- **托盘与自启**：支持最小化到系统托盘及登录 Windows 自动启动。
- **应用内更新**：支持后台检查更新与应用内一键升级。

## 数据目录

默认数据目录为 `%LOCALAPPDATA%\QingTodo`。普通模式下可用环境变量 `TODO_DATA_DIR` 指定目录，旧版变量 `QINGTODO_DATA_DIR` 也可使用，两者同时设置时优先使用前者。

### 便携模式

在 `todo.exe` 旁新建一个名为 `.portable` 的空文件，再启动程序。可以在程序所在目录打开 PowerShell，运行 `New-Item -ItemType File .portable`。

有 `.portable` 时，程序会优先使用同级的 `data\` 目录，首次启动时自动创建。任务、列表、窗口位置和托盘偏好都保存在这里。退出后，复制整个程序文件夹即可换一台电脑继续使用。开机自启是当前 Windows 用户的设置。

要带走已有任务和偏好，先退出原来的 todo，在首次便携启动前把原数据目录复制为 `todo.exe` 旁的 `data\` 文件夹。要切回普通模式，退出便携版、移除 `.portable` 后重新启动。
