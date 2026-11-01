# MoConnect — 界面与架构

> 2026-10-29：首版源码和配置已写入。按用户要求，不执行测试、编译检查、开发启动或真机操作。本文描述代码意图，不代表功能已经验证通过。当前没有构建产物。

## 1. 项目状态

- Git 仓库已在开发前初始化，初始提交 `91f1e52` 包含规划和内置运行时。
- 前端：React 19、TypeScript 5.9、Vite 8、Tailwind 4、Lucide；使用项目自有轻量组件，没有引入 shadcn/ui。
- 后端：Tauri 2、Rust、Tokio；未构建，因此尚未生成 Cargo.lock。npm 依赖及 package-lock.json 已准备。
- 首版面向 Windows x64，不包含跨平台运行保证。
- 无测试文件，不执行任何测试；测试和验收由用户完成。

## 2. 内置运行环境

只使用 `vendor/scrcpy/` 中官方预编译包，包含 scrcpy 5.0.1、adb 37.0.1、scrcpy-server、SDL3、FFmpeg 和配套 DLL；不克隆源码，不复制独立 Android SDK。

原包 SHA256：`b12a2c4ee8be317422451fc7dcf8ee20a71b5ea7ef9ad73ddd825a25316227a5`。官方校验文件在 `vendor/SHA256SUMS.txt`。

开发模式定位 `vendor/scrcpy/`；安装版定位资源目录下的 `runtime/scrcpy/`。始终按绝对路径启动程序，不回退系统 PATH。

子进程环境：

- `ADB`：随包 `adb.exe` 的绝对路径。
- `SCRCPY_SERVER_PATH`：随包 `scrcpy-server` 的绝对路径。
- `ANDROID_ADB_SERVER_PORT`：统一客户端与 scrcpy 的 ADB 服务端口；同时清除 `ADB_SERVER_SOCKET`，否则 adb 会把 `127.0.0.1` 视为远程主机而拒绝自动启动服务。
- Windows `CREATE_NO_WINDOW`：隐藏控制台黑框，不影响 scrcpy 自身图形窗口。

默认 5037，与其他 adb 客户端共用服务。用户可手动换端口，但不同 server 仍可能争用 USB 设备；不自动杀死或重启 Studio 的 adb 服务，也不宣称版本相同即可保证没有冲突。

## 3. 代码结构

```text
src/
  main.tsx                    React 入口
  App.tsx                     导航、全局状态、通知、主题
  styles.css                  深浅色桌面样式
  lib/api.ts                  Tauri invoke / event 与快照
  lib/types.ts                前后端共享数据契约
  components/ui.tsx           表单、开关、对话框、按钮
  components/PairingDialog.tsx 配对码、二维码、USB 转无线、手动连接
  pages/Devices.tsx           设备卡片、启动/停止、设备信息、历史地址
  pages/Profiles.tsx          八组投屏选项、方案 CRUD、命令预览
  pages/Activity.tsx          会话与日志页
  pages/Settings.tsx          主题、托盘、自启、端口和运行时信息
src-tauri/
  src/main.rs                 插件、命令、窗口行为、托盘
  src/model.rs                设备、方案、设置、会话数据结构
  src/core.rs                 共享状态、配置持久化、日志缓冲
  src/runtime.rs              运行时定位、隐藏进程、命令超时
  src/adb.rs                  设备列表、mDNS、连接、配对码、USB 转无线
  src/pairing.rs              二维码凭据与配对生命周期
  src/args.rs                 结构化方案 → 参数数组
  src/session.rs              scrcpy 进程、stdout/stderr、停止与状态
  src/commands.rs             前端可调用命令
  tauri.conf.json             窗口、资源、安全策略和 NSIS 配置
  capabilities/default.json  桌面权限
scripts/portable.mjs           便携目录组装入口
scripts/release-notes.mjs      从 CHANGELOG.md 抽取发布说明
.github/workflows/release.yml  推送 v* 标签时打包并发布 Release
vendor/scrcpy/                内置 adb 与 scrcpy 预编译运行时
```

前端通过 `invoke` 发命令；设备、会话、日志通过 Tauri event 更新。二维码进度另有轮询查询，避免向导开启瞬间丢失事件。

## 4. 连接与配对

### USB

启动软件后每 3 秒读取一次 `adb devices -l`。显示已连接、未授权、离线等状态。USB 调试开关和授权必须由用户在手机端完成，软件不能绕过。

### 配对码

输入手机“使用配对码配对设备”弹窗的 IP:配对端口和六位码。配对码通过子进程 stdin 传入，不放在命令行、不保存到配置、不写应用日志。

配对后优先使用用户填写的连接 IP:端口；否则尝试同 IP 的唯一 mDNS 连接服务。配对成功不等同于连接成功；没有发现连接端口时明确引导用户填写手机无线调试主页地址。

### 二维码

用户点击生成时才检查 mDNS。生成 `WIFI:T:ADB;S:studio-<随机值>;P:<随机密码>;;`，有效期 120 秒。只匹配当前随机服务名对应的配对服务，然后按设备 IP 发现唯一连接端口。向导关闭或重新生成会取消旧任务。手机、路由器或防火墙限制组播时，回退配对码/手动连接。

### USB 转无线

只接受已授权的 USB 设备；读取 wlan0 的 IPv4 地址，切换 `adb tcpip 5555` 后连接。界面显示安全警告：该方式不是 Android 11+ 的 TLS 无线配对，仅适用于可信网络。若设备没有 wlan0 或未连接 Wi-Fi，会返回提示而不编造地址。

### 手动与历史

输入明确的 IP:端口；IPv6 使用 `[地址]:端口`。成功地址最多保存 30 条，可手动重连和移除。不在启动时自动连接历史设备。

## 5. 投屏方案

内置四种：标准、低延迟/游戏、高画质、纯音频。可复制、编辑、删除，至少保留一个方案；恢复预设需要确认。

八组设置：

1. 视频：来源、分辨率上限、帧率、码率、编码器、裁剪、方向和缓冲。
2. 音频：来源、编码、码率、缓冲、手机同时出声、要求音频成功。
3. 窗口：显示/隐藏、置顶、全屏、无边框、标题和尺寸。
4. 控制：SDK/UHID/AOA 键鼠、剪贴板、触摸显示。
5. 设备行为：保持唤醒、投屏熄屏、结束关闭屏幕。
6. 显示器：显示器 ID、新建虚拟显示器、应用包名。
7. 录制：输出路径、格式、时长限制。
8. 高级：日志级别、每行一个 `--长参数[=值]`。

设备支持的编码器、显示器、摄像头和应用在设备信息弹窗按需读取，以原始列表展示；首版尚未做成动态下拉选项。

ArgBuilder 使用参数数组，不调用 shell。校验数值、枚举和常见互斥；附加参数不允许覆盖设备选择、启动模式、已生成参数或关闭 adb 等危险选项。预览显示最终参数，不代表设备一定支持该方案。

### 纯音频

设备卡片只保留“启动所选方案”按钮。选择内置“纯音频”方案即可只传声音，不再提供重复的独立音频按钮或侧栏提示卡。首页不再展示历史地址；会话页仅展示当前连接中、运行中或停止中的任务，已结束任务的细节可在日志中查看。

会话管理使用 scrcpy 的 DEBUG 解码器连接信息识别纯音频连接，连接后同步更新状态和说明文字。内部至少收集 DEBUG 输出，用户可见日志仍按方案设置的级别过滤。弹窗显式使用固定定位、四边归零和自动外边距，在可用视口内居中；高度受限时在弹窗内滚动。

核心参数：`--no-video --no-window --no-control --require-audio`。默认来源 `output`；若想手机与电脑同时播放，选 `playback` 并启用 `--audio-dup`。Android 版本与应用录音限制依然适用。

## 6. 会话、托盘与日志

- 一个设备同时一个会话；多个设备可各自运行。
- 启动后先显示“连接中”，根据 scrcpy 输出更新运行状态，结束后记录结果。
- Windows 控制台不显示；关闭主窗口默认缩托盘，音频继续运行。
- 托盘可打开窗口、停止全部会话、退出。单设备停止在设备卡片/会话页操作。
- 当前停止实现会终止所管理的 scrcpy 子进程。录制时强制停止存在封装不完整风险，优先设置录制时长上限、让进程自然结束；后续可补充正常关闭窗口机制。
- 不停止其他程序的 adb server。
- 内存保留最近 2,000 条日志，退出清空，支持按级别/设备/关键字筛选及手动导出全部缓冲。尚未实现按天日志文件和七天轮转。

## 7. 存储与隐私

通过 Tauri `app_config_dir()` 确定用户配置目录，设置页显示实际路径。`store.json` 保存 `schemaVersion`、`profiles`、`history`、`settings`，采用临时文件写入后替换。

方案采用扁平 camelCase 字段，和 `src/lib/types.ts` / `src-tauri/src/model.rs` 一致。

ADB 密钥仍由 adb 在 Windows 用户目录管理，不额外复制或删除。日志可能包含 IP、序列号、应用包名和文件路径，导出前用户需留意。

## 8. 打包与离线运行边界

NSIS 通过 Tauri `bundle.resources` 携带完整 scrcpy 目录；`webviewInstallMode` 设为 `downloadBootstrapper`，安装包不内嵌 WebView2 运行时，目标机缺少时由安装程序联网下载引导程序。安装包约 10MB；构建机首次打包需要联网下载打包工具。

绿色版脚本默认随包微软 WebView2 引导安装器（约 1.8MB，来自 `go.microsoft.com/fwlink/?linkid=2124703`），放在：

`vendor/webview2/MicrosoftEdgeWebview2Setup.exe`

也可用环境变量 `WEBVIEW2_OFFLINE_INSTALLER` 指向离线安装器（约 215MB）以支持完全离线部署。脚本不会在缺失时降级为依赖目标机环境的包。脚本构建后复制 exe、内置 scrcpy 和引导安装器，生成 `release/MoConnect-portable/Start-MoConnect.cmd`。首次通过此入口安装 WebView2，已安装的机器会自动跳过；该形式免安装主程序，但仍安装 WebView2，并非使用 Fixed WebView2 的完全免安装绿色运行时，用户配置也不写入绿色目录。

Windows SDK / MSVC C++ 构建工具、Rust、Node 只属于开发机需求，目标电脑无需安装 Node、Rust、Java、Android Studio 或独立 adb。当前未检查本机 C++ 工具链能否构建。

第三方原包及 LICENSE.txt 保持原样。FFmpeg、SDL、ADB 等第三方组件还需在对外分发前按实际构建组成完成许可清单审阅；不要将 scrcpy 本身的 Apache-2.0 当成所有二进制唯一许可。

## 9. 由用户执行

在项目根目录：

```powershell
# 开发启动；首次会由 Cargo 下载 Rust 依赖并构建
npm run desktop

# 生成 NSIS 安装包
npm run package:installer

# 生成便携目录（需先放入 WebView2 引导器，见第 8 节）
npm run package:portable
```

`npm run dev` 只打开网页开发服务器，没有桌面 adb 功能。当前 npm 依赖已安装；若换机器，先 `npm ci`。需要代理时，在执行命令的 PowerShell 设置 `HTTP_PROXY` / `HTTPS_PROXY`，地址使用用户自己的本地代理。

用户验收关注：首次启动、USB 授权、两种无线配对、手动重连、投屏控制、纯音频无窗口、托盘停止、方案保存、日志导出、离线安装和无外部 adb 环境运行。

本轮未执行上述任何命令，未编译、未启动、未测试、未生成安装包；所有运行结果等待用户验收。