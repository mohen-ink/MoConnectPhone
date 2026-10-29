# MoConnect — scrcpy 可视化投屏工具 · 界面与架构规划

> 状态：规划稿，待验收。未写业务代码。

## 1. 目标

- 图形化完成 Android 调试连接：USB、无线调试配对（配对码 / 二维码）、有线转无线（`adb tcpip`）。
- 图形化配置 scrcpy 的投屏选项，保存为可复用的“方案”。
- 支持 **纯音频模式**：不开窗口，只把手机声音传到电脑。
- 运行环境随软件附带：adb 与 scrcpy 放在安装目录内，不依赖系统 PATH、Android Studio 或 Java。

## 2. 已就绪的运行时（`vendor/`）

| 目录 | 来源 | 版本 | 说明 |
|---|---|---|---|
| `vendor/scrcpy/` | GitHub Release `scrcpy-win64-v5.0.1.zip` | scrcpy 5.0.1，内置 adb 37.0.1-15733141 | SHA256 `b12a2c4e…6227a5`，与官方 `SHA256SUMS.txt` 一致 |
| `vendor/SHA256SUMS.txt` | 官方发布 | — | 校验用 |

只使用 scrcpy 包自带的 adb（`adb.exe`、`AdbWinApi.dll`、`AdbWinUsbApi.dll`），不单独附带 platform-tools，也不依赖 Android Studio。它与本机 Studio 的 adb 逐字节相同，已验证可以在 scrcpy 目录内独立运行。启动 scrcpy 时设置环境变量 `ADB=<安装目录>\runtime\scrcpy\adb.exe`，保证 scrcpy 调用的是同一份 adb。以后升级 scrcpy 时，整个目录一起替换。

## 3. 技术选型

| 层 | 选择 | 理由 |
|---|---|---|
| 桌面外壳 | **Tauri 2（Rust）** | 本机已有 cargo 1.99 和 Node 24；生成单个 exe 和安装包，体积约 10 MB（Electron 约 150 MB）；用 Rust 管理子进程、解析日志很顺手 |
| 前端 | React + TypeScript + Vite | 组件生态成熟，适合做表单和设置界面 |
| UI 组件 | shadcn/ui（Tailwind） | 风格干净，可自定义深色/浅色主题 |
| 二维码 | `qrcode`（前端生成） | 用于无线调试的二维码配对 |
| 打包 | Tauri bundler → NSIS 安装包 + 绿色版 zip | `runtime/` 作为 resources 一起打进去 |

WebView2：Windows 11 系统自带。若要兼容老旧的 Win10，可在 NSIS 中嵌入 WebView2 离线安装器（体积多约 2 MB），或使用 Fixed Runtime（体积多约 150 MB），二选一。

## 4. 总体架构

```
┌──────────────────────── 前端 (React) ────────────────────────┐
│  设备页  │  配对向导  │  投屏方案编辑器  │  会话监控  │  设置   │
└───────────────┬──────────────────────────────────────────────┘
                │ Tauri invoke（命令）/ event（推送）
┌───────────────▼──────────── 后端 (Rust) ──────────────────────┐
│ RuntimeLocator   定位 runtime/scrcpy（含 adb），自检版本        │
│ AdbService       devices -l / pair / connect / disconnect /   │
│                  tcpip / mdns services / shell getprop        │
│ DeviceWatcher    轮询 adb devices（或 track-devices），推送变化 │
│ PairingService   配对码配对、二维码配对（mDNS 监听）            │
│ ProfileStore     方案 JSON 读写（%APPDATA%\MoConnect\）         │
│ ArgBuilder       方案 → scrcpy 命令行参数（纯函数，可单测）     │
│ SessionManager   启停 scrcpy 进程，一台设备一个会话，读 stdout/ │
│                  stderr 推日志与状态，异常退出时提示原因         │
│ Tray             托盘图标；纯音频会话在托盘常驻、可一键停止     │
└───────────────┬──────────────────────────────────────────────┘
                │ std::process（CREATE_NO_WINDOW，不弹黑框）
        runtime\scrcpy\adb.exe     runtime\scrcpy\scrcpy.exe
```

要点：

- **所有子进程都用 `CREATE_NO_WINDOW` 启动**，不弹控制台窗口；环境变量里注入 `ADB` 路径，并把 `runtime\scrcpy` 放在 PATH 最前面。
- **adb server 冲突**：默认共用 5037 端口。当前内置 adb 与 Studio 版本相同，二者可以共存；如果 Studio 以后升级导致版本不一致，两个 adb 会互相重启 server。设置中提供“使用独立端口”开关（`ANDROID_ADB_SERVER_PORT`），并在启动时检测 5037 上的 server 版本，不一致时提示。
- **停止会话**：先尝试正常结束；超时后 `TerminateProcess`。手机端的 scrcpy-server 会在 socket 断开后自动退出。
- **日志**：scrcpy 的 stderr 按行解析，识别 `ERROR:`、`WARN:`、音频不支持（Android < 11）、编码器失败等，转成界面上可读的中文提示。

## 5. 功能模块

### 5.1 设备连接与配对

| 方式 | 适用 | 实现 |
|---|---|---|
| USB | 所有设备 | 自动列出 `adb devices -l`；未授权（`unauthorized`）时引导用户在手机上点“允许” |
| 配对码配对 | Android 11+ | 用户输入 `IP:配对端口` 和 6 位配对码 → `adb pair` → 再 `adb connect IP:调试端口`（调试端口通过 `adb mdns services` 自动查找，也可手填） |
| 二维码配对 | Android 11+ | 生成 `WIFI:T:ADB;S:<服务名>;P:<密码>;;` 二维码；轮询 `adb mdns services`，发现 `_adb-tls-pairing._tcp` 后自动 `adb pair`，配对成功后通过 `_adb-tls-connect._tcp` 自动连接 |
| 有线转无线 | Android 10 及以下 | 已连 USB → 读取手机 IP → `adb tcpip 5555` → `adb connect IP:5555`（等价于 scrcpy 的 `--tcpip`） |
| 手动连接 | 已配对过的设备 | 输入 `IP:端口` 后执行 `adb connect`；记住历史地址，提供一键重连 |

启动时执行一次 `adb mdns check`，不可用时只隐藏二维码入口，配对码方式不受影响。

### 5.2 投屏方案（Profile）

一个方案就是一组 scrcpy 参数的结构化描述，内置 4 个预设，用户可以复制、修改：

| 预设 | 关键参数 |
|---|---|
| 标准投屏 | 默认参数，`--stay-awake` |
| 低延迟/游戏 | `--max-size=1280 --max-fps=60 -b 8M --video-buffer=0` |
| 高画质 | `--video-codec=h265 -b 16M --max-fps=60` |
| **纯音频** | `--no-video --no-window --no-control --audio-source=output`（可选 `playback` + `--audio-dup`，让手机同时出声） |

方案编辑器的分组（括号内为对应参数）：

1. **视频**：开/关（`--no-video`）、来源（屏幕 / 摄像头 `--video-source`）、分辨率上限 `-m`、码率 `-b`、帧率 `--max-fps`、编码 `--video-codec` h264/h265/av1、编码器 `--video-encoder`（下拉框数据来自 `--list-encoders`）、裁剪 `--crop`、方向 `--orientation`、缓冲 `--video-buffer`
2. **音频**：开/关（`--no-audio`）、来源 `--audio-source`（output / playback / mic 等）、手机同时出声 `--audio-dup`、编码 `--audio-codec` opus/aac/flac/raw、码率 `--audio-bit-rate`、缓冲 `--audio-buffer`
3. **窗口**：显示窗口（`--no-window`）、置顶 `--always-on-top`、全屏 `-f`、无边框 `--window-borderless`、标题/位置/大小、禁用屏保 `--disable-screensaver`
4. **控制**：允许控制（`--no-control`）、键盘/鼠标模式 sdk/uhid/aoa、剪贴板同步、显示触摸 `-t`
5. **设备行为**：保持唤醒 `-w`、投屏时关闭手机屏幕 `-S`、结束时锁屏 `--power-off-on-close`
6. **显示器**：目标显示器 `--display-id`（数据来自 `--list-displays`）、新建虚拟显示器 `--new-display`、启动应用 `--start-app`（数据来自 `--list-apps`）
7. **录制**：录制到文件 `-r`、格式 `--record-format`、时长限制 `--time-limit`
8. **高级**：附加自定义参数（原样追加），日志级别 `-V`

编辑器底部实时预览最终生成的命令行，方便排查和复制。参数之间的冲突在 ArgBuilder 中校验，例如：`--audio-dup` 要求 `playback`；关闭视频时隐藏窗口相关选项；关闭视频且关闭音频时禁止启动。

### 5.3 会话

- 设备卡片上点“投屏”或“仅音频”即启动对应方案；一台设备同一时间只运行一个会话，不同设备之间互不影响。
- 纯音频会话没有窗口：在设备卡片和托盘菜单中显示“音频中”，提供停止按钮。
- 会话结束或异常退出时推送通知，并附上日志中的错误原因。
- 关闭主窗口时默认缩到托盘（不影响正在进行的会话），可在设置中修改。

## 6. 界面草图

### 6.1 主窗口（左侧导航 + 内容区）

```
┌────────┬───────────────────────────────────────────────────────┐
│ MoConnect│  设备                                    [+ 添加设备] │
│        │  ┌──────────────────────────┐ ┌──────────────────────┐ │
│ ▣ 设备  │  │ 📱 Pixel 8   USB         │ │ 📱 Mi 14   Wi‑Fi     │ │
│ ⚙ 方案  │  │ Android 15 · 已连接       │ │ 192.168.1.23:41235   │ │
│ ▶ 会话  │  │ 方案: [标准投屏 ▾]        │ │ ♪ 音频中  00:12:31   │ │
│ ☰ 日志  │  │ [▶ 投屏] [♪ 仅音频] [⋯]  │ │ [■ 停止]        [⋯]  │ │
│ ⚒ 设置  │  └──────────────────────────┘ └──────────────────────┘ │
│        │                                                         │
│ adb ●  │  历史设备: 192.168.1.30:5555  [重连] [移除]              │
│ 37.0.1 │                                                         │
└────────┴───────────────────────────────────────────────────────┘
```

卡片上的 `⋯` 菜单：转为无线、断开、重启 adb、截图、安装 APK（拖拽）、打开 shell 命令窗口（后续版本）。

### 6.2 添加设备（向导弹窗，三个标签页）

```
┌ 添加设备 ─────────────────────────────────────────────┐
│ [ 二维码配对 ] [ 配对码配对 ] [ USB 转无线 ] [ 手动 ]    │
│                                                        │
│   ┌──────────┐   1. 手机：开发者选项 → 无线调试 → 开启   │
│   │ ▓▓ QR ▓▓ │   2. 点“使用二维码配对设备”               │
│   │ ▓▓▓▓▓▓▓▓ │   3. 扫描左侧二维码                       │
│   └──────────┘   状态：⏳ 正在等待手机扫码…              │
│                  ✔ 已配对  ✔ 已连接 192.168.1.23:41235  │
│                                          [完成] [取消]  │
└────────────────────────────────────────────────────────┘
```

配对码页：输入 IP:端口、配对码 → [配对] → 自动查找调试端口 → [连接]。每一步都显示状态和失败原因。

### 6.3 方案编辑器

```
┌ 方案: 纯音频 ──────────────────────── [复制] [重置] [保存] ┐
│ 视频  音频  窗口  控制  设备  显示器  录制  高级            │
│ ───────────────────────────────────────────────────────── │
│ 音频转发      [● 开]                                       │
│ 音频来源      (•) 整体输出 output   ( ) 应用播放 playback   │
│               ( ) 麦克风 mic …                             │
│ 手机同时出声  [○ 关]   (仅 playback 可用)                   │
│ 编码          [opus ▾]   码率 [128K]   缓冲 [50] ms        │
│ ───────────────────────────────────────────────────────── │
│ 命令预览：scrcpy -s <serial> --no-video --no-window         │
│           --no-control --audio-source=output   [复制]      │
└───────────────────────────────────────────────────────────┘
```

### 6.4 会话 / 日志页

会话页列出正在运行的会话：设备、方案、时长、PID、[停止]。日志页可按设备和级别筛选，支持导出 txt。

### 6.5 设置

运行时信息（adb/scrcpy 版本与路径、自检按钮）、adb server 端口与冲突策略、关闭窗口行为、开机自启、语言、主题。

## 7. 目录结构

```
mo_connect_phone/
├─ docs/ARCHITECTURE.md
├─ vendor/                    # 运行时原始文件（已就绪）
│  ├─ scrcpy/  SHA256SUMS.txt
├─ src/                       # 前端 React
│  ├─ pages/ (Devices, Profiles, Sessions, Logs, Settings)
│  ├─ components/ (DeviceCard, PairingDialog, ProfileEditor, …)
│  ├─ lib/ (api.ts 封装 invoke, profile schema, i18n)
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs  runtime.rs  adb.rs  pairing.rs  devices.rs
│  │  ├─ profile.rs  args.rs  session.rs  tray.rs  log_parse.rs
│  ├─ tauri.conf.json        # bundle.resources: vendor → runtime/
│  └─ Cargo.toml
└─ package.json
```

打包后的目录结构：

```
MoConnect/
├─ MoConnect.exe
└─ runtime/
   └─ scrcpy/   scrcpy.exe, scrcpy-server, adb.exe + AdbWin*.dll, SDL3/ffmpeg/libusb dll, LICENSE.txt
```

## 8. 数据存储

`%APPDATA%\MoConnect\`：`profiles.json`（方案）、`devices.json`（历史设备、别名、各设备默认方案）、`settings.json`、`logs/`（按天滚动，保留 7 天）。

方案的数据结构示例：

```json
{ "id": "audio-only", "name": "纯音频", "builtin": true,
  "video": { "enabled": false }, "audio": { "enabled": true, "source": "output", "codec": "opus", "bitRate": "128K", "dup": false },
  "window": { "enabled": false }, "control": { "enabled": false },
  "extraArgs": [] }
```

## 9. 开发里程碑

1. **M1 骨架**：Tauri + React 脚手架、RuntimeLocator 自检、adb 设备列表实时刷新、USB 投屏（默认参数）
2. **M2 无线**：配对码配对、二维码配对、USB 转无线、手动连接与历史重连
3. **M3 方案**：方案数据结构、ArgBuilder（附单元测试）、编辑器 UI、命令预览、4 个预设
4. **M4 会话**：多设备会话管理、纯音频托盘常驻、日志解析与中文错误提示
5. **M5 打包**：NSIS 安装包与绿色版、许可证文件、图标；去掉 scrcpy 包中用不到的 `open_a_terminal_here.bat`、`scrcpy-noconsole.vbs`

## 10. 验收要点（由你手动验收）

- 在一台没有 adb/scrcpy 环境的机器上（或临时改名 Studio 的 platform-tools 目录），软件能正常列出设备
- USB 连接 → 点“投屏”出现画面且可以操作
- 二维码配对、配对码配对各成功一次，之后断开再重连成功
- “仅音频”：电脑上不出现任何窗口（包括控制台黑框），电脑能听到手机声音；托盘可以停止
- 修改方案后，命令预览与实际启动参数一致

## 11. 已知限制

- 音频转发需要 Android 11+；`--audio-source=output` 会让手机本身静音，需要手机同时出声时改用 `playback` + `--audio-dup`（部分应用会禁止被录音）。
- 二维码配对依赖 adb 内置的 mDNS 和同一局域网；部分路由器会隔离 AP 内的客户端或屏蔽组播。
- 摄像头投屏需要 Android 12+。

## 12. 许可证

scrcpy 采用 Apache-2.0（`LICENSE.txt`），其中附带的 adb 属于 Android platform-tools（AOSP，Apache-2.0）。随包分发时保留 `LICENSE.txt`，并在“关于”页注明 scrcpy 与 adb 的来源和版本。
