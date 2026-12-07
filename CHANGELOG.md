# 更新日志

各版本的下载和 SHA-256 校验文件见 [GitHub Releases](https://github.com/Hunlongyu/todo/releases)。

### 下载最新版本

| 操作系统 | 下载 |
|---|---|
| Windows | [![Windows x64 单文件 EXE](https://img.shields.io/badge/EXE-x64-2d7d9a?style=flat-square)](https://github.com/Hunlongyu/todo/releases/latest/download/todo.exe)<br>[![Windows x64 便携 ZIP](https://img.shields.io/badge/Portable%20ZIP-x64-2d7d9a?style=flat-square)](https://github.com/Hunlongyu/todo/releases/latest/download/todo-windows-x64-portable.zip)<br>[![Windows ARM64 单文件 EXE](https://img.shields.io/badge/EXE-ARM64-8056a3?style=flat-square)](https://github.com/Hunlongyu/todo/releases/latest/download/todo-arm64.exe)<br>[![Windows ARM64 便携 ZIP](https://img.shields.io/badge/Portable%20ZIP-ARM64-8056a3?style=flat-square)](https://github.com/Hunlongyu/todo/releases/latest/download/todo-windows-arm64-portable.zip) |

## Unreleased

## v0.6.1 · 2026-12-07

- 修复了 Windows 在 100% 缩放下，任务标题里“制”字顶部笔画显示不全的问题。

[查看 v0.6.0 到 v0.6.1 的完整改动](https://github.com/Hunlongyu/todo/compare/v0.6.0...v0.6.1)

## v0.6.0 · 2026-12-03

- 长按任务标题后上下拖动，松手即可将任务移到指示线所在的位置。靠近列表边缘时会自动滚动，按 Esc 可取消拖动。调整后的顺序会自动保存。
- 标为重要的任务会排在普通任务前面，重要任务和普通任务都可以在各自组内拖动排序。已完成的任务仍保留在「已完成」中。

[查看 v0.5.2 到 v0.6.0 的完整改动](https://github.com/Hunlongyu/todo/compare/v0.5.2...v0.6.0)

## v0.5.2 · 2026-12-03

- 标为重要后，任务右侧的灰色空心星会变成蓝色实心星。悬停和选中时，星标按钮的背景都保持透明。
- 移除任务行右侧的三点按钮，给标题留出更多空间。右键点击任务即可编辑标题、移动到其他列表或删除任务。
- 长标题和所属列表名称会随窗口宽度自动换行，任务行随内容增高。即使标题里有很长的文件名，右侧星标也始终可见。

[查看 v0.5.1 到 v0.5.2 的完整改动](https://github.com/Hunlongyu/todo/compare/v0.5.1...v0.5.2)

## v0.5.1 · 2026-12-02

- 新增原生 Windows ARM64 版本。x64 和 ARM64 均提供免安装单文件 EXE 和便携 ZIP。可在 Windows「设置 → 系统 → 系统信息」的「系统类型」中查看处理器架构。
- 便携 ZIP 自带 `.portable` 标记。完整解压到可写目录后运行 `todo.exe`，任务和设置会保存在同级 `data\` 文件夹。单文件版也可以在应用设置中切换便携模式，重启后生效。
- 应用内更新会下载并校验与当前程序架构匹配的文件。在 ARM 电脑上使用 x64 版的用户，可退出后用 ARM64 程序替换原文件并保留原文件名。普通模式会继续读取原有任务，便携模式请保留原来的 `.portable` 和 `data\` 文件夹。

[查看 v0.5.0 到 v0.5.1 的完整改动](https://github.com/Hunlongyu/todo/compare/v0.5.0...v0.5.1)

## v0.5.0 · 2026-12-02

- 设置中可以开启或关闭「便携模式」，下次启动生效。也可以在 `todo.exe` 旁创建 `.portable` 文件启用。便携任务和设置保存在同级的 `data\` 目录，便携副本可以与普通版同时运行。

### 从 v0.4.0 升级

打开「设置」，点击「检查更新」，找到新版后选择「更新并重启」。

普通模式和便携模式各自保存任务。要把已有任务带到便携版，先退出程序，把原数据目录（默认 `%LOCALAPPDATA%\QingTodo`）中的文件复制到 `todo.exe` 旁的空 `data\` 文件夹，再以便携模式启动。

[查看 v0.4.0 到 v0.5.0 的完整改动](https://github.com/Hunlongyu/todo/compare/v0.4.0...v0.5.0)

## v0.4.0 · 2026-12-02

### 新增

- 重新打开 todo 会回到上次查看的列表，包括自建列表和「重要」。在搜索界面退出时，下次打开的是搜索前的列表。
- 设置里新增「检查更新」按钮，并显示当前版本。发现新版后可选择「更新并重启」。鼠标停在托盘图标上时，提示会在第二行显示版本号。
- 窄窗口的导航面板会显示待完成任务总数，以及各列表和「重要」中的待完成数量。

### 窗口和托盘

- 改用 Windows 原生标题栏，修复关闭按钮右侧有空隙的问题。
- 窄窗口的导航面板现在贴齐左边缘，从标题栏下方一直延伸到窗口底部。展开和收起时会滑动，关闭 Windows 动画效果时会直接切换。远程桌面会优先使用已保存的动画设置。
- 修复开启「最小化到托盘」后点击关闭按钮仍会退出的问题。现在点击关闭按钮即可进入托盘，点击托盘图标可恢复窗口。

### 从 v0.3.1 升级

启动 todo，等后台发现新版后点击下载图标。宽窗口的图标在左侧导航底部，窄窗口的图标在左上角菜单旁。如果之前关闭了后台检查，也可以退出 todo，下载本版的 `todo.exe` 替换旧文件。

[查看 v0.3.1 到 v0.4.0 的完整改动](https://github.com/Hunlongyu/todo/compare/v0.3.1...v0.4.0)

## v0.3.1 · 2026-12-01

- 调整橙色应用图标的勾形轮廓和折角。

## v0.3.0 · 2026-12-01

- 恢复上次的窗口位置、大小和最大化状态。上次使用的显示器断开时，窗口会回到主屏幕。
- 新增最小化到托盘和开机自启设置。开启自启后，登录 Windows 时 todo 会进入托盘。

## v0.2.1 · 2026-12-01

- 启动时在后台检查更新，发现新版才显示下载图标。点击图标后开始安装，随后自动重启并恢复当前列表和编辑草稿。
- 更新支持镜像下载，安装前会验证清单签名和程序文件。

## v0.2.0 · 2026-12-01

- Windows x64 单文件版新增后台更新。默认在启动后检查版本，发现新版时自动下载并安装，下次打开时生效。

## v0.1.0 · 2026-12-01

- 首次发布 Windows x64 免安装版。支持本地保存、创建列表、标星、完成和搜索任务，界面可随窗口宽度切换布局。
