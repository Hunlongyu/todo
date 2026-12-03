# <img src="assets/logo.png" width="36" height="36" alt=""> todo

[![下载次数](https://img.shields.io/github/downloads/Hunlongyu/todo/total?style=flat-square)](https://github.com/Hunlongyu/todo/releases)

轻量、离线的 Windows 本地待办清单，单文件免安装，打开即用。

**[下载 Windows 版（x64 / ARM64）](https://github.com/Hunlongyu/todo/releases/latest)** · [更新日志](CHANGELOG.md) · [反馈问题](https://github.com/Hunlongyu/todo/issues)

![todo 界面预览](assets/screenshots/preview.png)

## 特性

- **本地离线**：数据保存在本机，无需账号与联网，下载对应架构的 EXE 后双击即可使用。
- **分类与标星**：支持自建列表归类任务、标星汇总重要事项以及跨列表搜索。
- **任务排序**：重要任务排在普通任务前面。长按标题上下拖动，指示线到达组内目标位置时松手，按 Esc 可取消拖动。重启后保留顺序。
- **自适应窗口**：宽窗口双栏展示，窄窗口自动切换为侧边导航抽屉。
- **记忆状态**：重新打开时自动恢复上次查看的列表与窗口位置、大小。
- **托盘与自启**：支持最小化到系统托盘及登录 Windows 自动启动。
- **应用内更新**：支持后台检查更新与应用内一键升级。

## 数据目录

默认数据目录为 `%LOCALAPPDATA%\QingTodo`。普通模式下可用环境变量 `TODO_DATA_DIR` 指定目录，旧版变量 `QINGTODO_DATA_DIR` 也可使用，两者同时设置时优先使用前者。

### 便携模式

下载便携 ZIP，完整解压后运行其中的 `todo.exe` 即可。压缩包已包含 `.portable` 标记。

打开「设置」，开启或关闭「便携模式」，下次启动时生效。如果 todo 正在托盘运行，右键托盘图标选择「退出」，再重新打开。也可以手动在 `todo.exe` 旁创建或移除 `.portable` 空文件。

有 `.portable` 时，程序会优先使用同级的 `data\` 目录，按需自动创建。普通模式和便携模式各自保存任务、列表、窗口位置和托盘偏好。退出后，复制整个便携程序文件夹即可换一台电脑继续使用。开机自启是当前 Windows 用户的设置。

要带走已有任务和偏好，先退出原来的 todo，在首次便携启动前把原数据目录里的文件复制到 `todo.exe` 旁的空 `data\` 文件夹。
