# Recordly-Rust 项目说明

> 版本：`0.2.0`　|　当前平台：Windows（x64）　|　目标平台：Windows / macOS / Linux　|　更新时间：2026-12-26
> 一句话定位：**本地优先的桌面录屏与视频剪辑工具**，录制 → 素材归档 → 时间轴编辑 → 预览 → MP4/GIF 导出，核心创作流程在本机完成，无需登录。
> 产品目标：在保留本地优先原则的前提下，对齐 GitHub 原版的跨平台录制、编辑、导出、本地自动化与系统体验；不引入账号、云分享、评论协作、订阅支付或许可证门控。

---

## 一、项目背景

### 1.1 缘起与目标

本项目是对 GitHub 开源桌面录屏软件 **Recordly 2.0**（原版为 Electron + React/TypeScript 架构）的 Rust 复刻实践。目标是在保留原版核心体验的前提下，用更轻量的技术栈实现一条完整可用的本地创作闭环：

- **录制**：屏幕采集（ddagrab / DXGI Desktop Duplication，原生排除悬浮条）+ 麦克风采集（dshow），支持暂停/继续/停止/丢弃，倒计时与原生 Win32 悬浮录制条；录制时同步采集鼠标轨迹与点击元数据（`.cursor.json`），画面不烧死系统光标；
- **素材管理**：录制产物自动归档到 `%LOCALAPPDATA%\com.recordly.rust\videos`，支持素材集分组、磁盘导入、单项与批量删除；
- **核心动效（对标原版 Recordly）**：按鼠标点击位置聚类**自动生成缩放片段**（焦点居中、平滑放大/回缩、不露黑边），支持手动缩放与倍率/焦点编辑；支持 8 种光标样式、光标大小/平滑/回弹/闲置隐藏，以及 6 种点击特效（圆点/圆环/涟漪/聚光灯/放射线/双环）的颜色/大小/不透明度/时长配置；
- **编辑**：真实多轨时间轴，片段裁剪、分割、变速、静音、音量调节与片段级撤销重做；已有片段移动逻辑但尚未接入 UI；字幕、标注、缩放图层与场景背景面板仍需补齐交互和一致性；
- **导出**：FFmpeg 真实渲染 MP4 / GIF，可烧录缩放、光标、点击特效、字幕和标注，支持画面背景与进度反馈；导出编码档位、动态效果和部分场景参数尚未真实接通；
- **项目持久化**：已有 `.recordly` 读写函数与临时文件机制，但磁盘工程入口、完整字段保存和严格原子覆盖仍待补齐。

当前实现与原版的逐项差异见本目录的[功能差异分析](与GitHub原版功能差异分析.md)；最终范围与验收口径见[功能对齐需求契约](../.claude/artifacts/designs/cross-platform-local-parity.md)。

### 1.2 功能对齐总目标（2026-12-26 确认）

对齐基线为官方原版 `webadderallorg/Recordly` 的 commit `58d2c41f4d81f92faafc3941391da384d2bd9f9d`。这里的“对齐”指用户可见能力、数据行为和产出效果对齐，不要求照搬原版的 Electron / React 技术实现；原版后续新增能力通过新的差异审计纳入，不默认并入当前基线。

| 功能域 | 最终目标 |
|---|---|
| 平台与采集 | Windows、macOS、Linux；全屏、窗口、区域、多显示器选择；麦克风、系统声音、摄像头及独立媒体轨；暂停/继续/丢弃、倒计时、悬浮控制、录制标记、崩溃恢复与光标遥测 |
| 素材与工程 | 素材搜索/筛选/重命名/定位/重链接/回收站；可靠的保存、自动保存、原子写入与恢复；上游 `.recordly` v2/v3 工程的读取、迁移与兼容导出 |
| 时间轴与音频 | 区间删除、区间变速、重排、合并、多选、复制粘贴、吸附、右键菜单、完整撤销重做；外部音频、多轨混音、分离音频、淡入淡出与归一化 |
| 动效与画面 | 自动/手动缩放、连续运镜、缓动与弹簧模型、运动模糊；系统光标形状、逐按键点击特效；图片/渐变/视频背景、真实裁剪、四边留白、阴影圆角；文字/图片/箭头标注及真实模糊、像素化与遮罩跟踪 |
| 字幕 | 本地 Whisper / Parakeet 语音识别、语言选择、词级时间戳、多语言字幕轨、字幕拆分合并、完整样式与动画，以及 SRT/VTT 导入和随片导出 |
| 预览与导出 | 预览与成片使用一致的渲染语义；MP4/GIF/音频导出、真实编码档位、硬件加速与失败回退、大小预估、阶段进度、取消清理和 GIF 优化 |
| 本地自动化 | 本地 MCP / CLI、令牌与细粒度权限、后台编辑、检查点与审阅、录制控制、字幕/时间轴/效果编辑、导出与画面质检、脚本演示录制；不提供云分享工具 |
| 系统体验 | 14 种界面语言、可配置快捷键、跨平台托盘与权限交互、稳定/实验更新通道、自动下载、签名校验与指定版本安装 |

**永久排除**：账号与登录、云分享、时间戳评论/在线协作、云配额、Stripe 订阅、桌面许可证门控及官方云服务运营。核心录制、编辑、本地 ASR 推理与导出必须可离线完成；自动更新、模型下载和用户主动使用的在线资源属于明确需要网络的辅助能力，不得默认上传视频或工程数据。

本节描述最终目标，不代表 `0.2.0` 已实现。各能力的当前状态以[功能差异分析](与GitHub原版功能差异分析.md)为准。

### 1.3 技术路线决策

早期设计曾设想纯 Rust 的 `eframe + egui` 界面；为复用 Vue 生态与已验证的 UI 原型，当前确定为 **Tauri 2.x + Vue 3 + Rust + FFmpeg**。以下描述以现有 Windows 实现为主，跨平台原生适配目标见第 1.2 节与 ADR 0001：

| 层 | 技术 | 职责 |
|---|---|---|
| 桌面壳与后端 | Rust 2021 / Tauri 2 | 窗口与托盘、系统对话框、FFmpeg 录制/探测/导出管线、文件系统与项目持久化 |
| 前端界面 | Vue 3.5 + Vite 6 | 首页、录制中心、时间轴编辑器、素材库、打开/导入页、设置页，主题与状态管理 |
| 通信桥 | `@tauri-apps/api` `invoke` / `listen` | `frontend/src/api.js` 统一封装；浏览器 dev 模式自动降级为 mock |
| 媒体引擎 | 随安装包分发的 `tools/ffmpeg.exe` | 采集、缩略图生成、媒体探测、时间轴合成与导出 |

### 1.4 目录结构

```text
RustRecordly/
├── frontend/          # 真实应用前端（Vue3 + Vite，端口固定 1420）
│   └── src/
│       ├── api.js     # Tauri IPC 封装与环境检测
│       ├── views/     # Home / Record / Editor / Library / Open / Settings
│       ├── components/# WindowControls / AssetLibrary / ConfirmDialog 等
│       └── stores/    # project / assets / editor / overlays / cursor / tray / theme
├── src-tauri/         # Rust 后端与 Tauri 配置
│   ├── src/main.rs    # 后端：命令注册、录制会话、FFmpeg 录制/导出管线、托盘
│   ├── src/bar.rs     # 原生 Win32 GDI 悬浮录制条（WDA_EXCLUDEFROMCAPTURE 排除捕获）
│   ├── src/cursor.rs  # 鼠标遥测采样、缩放模型、光标/点击特效软件渲染与透明轨道编码
│   ├── capabilities/  # 窗口权限声明
│   ├── tauri.conf.json
│   └── Cargo.toml
├── prototype/         # UI 原型工程（独立可运行，用于界面迭代验证）
├── tools/ffmpeg.exe   # 随包分发的 FFmpeg（构建时复制到 exe 同级 tools/）
└── doc/               # 当前项目说明与原版功能差异分析
```

---

## 二、开发进度

当前版本 `0.2.0` 已打通 **录制 → 素材库 → 时间轴编辑 → 预览 → MP4/GIF 导出** 的完整闭环，并产出可安装的 NSIS 安装包。

### 2.1 当前实现概况

| 模块 | 状态 | 说明 |
|---|---|---|
| 桌面框架与窗口控制 | ✅ | 无系统标题栏，自定义最小化/最大化/关闭；编辑器工具栏与主标题栏按钮规格统一；托盘常驻、关闭时可选「保留托盘 / 直接退出」 |
| 环境检测与诊断 | ✅ | 启动探测 FFmpeg；设置页提供 `diagnose_recording` 阶梯式录制自检 |
| 录制管线 | ✅ | ddagrab（DXGI Desktop Duplication）+ dshow 麦克风；`RecordingSession` 分段模型支持暂停/继续/停止；`draw_mouse=0` 配合鼠标轨迹重建；鼠标轨迹与点击写入同名 `.cursor.json`；`-movflags +faststart` |
| 悬浮录制条 | ✅ | 原生 Win32 GDI 圆角悬浮条（非 WebView），`WDA_EXCLUDEFROMCAPTURE` 真正从录像剔除（显隐后先重置 0 再设 0x11 防黑块）；停止/丢弃由后端完成后再恢复主窗口 |
| 自动缩放与光标动效 | 部分完成 | 点击聚类自动生成缩放区间；焦点安全区约束 + smoothstep 平滑出入；8 种光标样式/6 种点击特效及参数调节；基础预览与导出共用缩放和轨迹模型，但非 30fps、重叠缩放等边界仍未统一；录制结束自动进入编辑器 |
| 素材库与项目管理 | 部分完成 | 磁盘扫描真实录像、素材集归档、磁盘导入、打开项目/从录制创建项目、单项与批量删除已接入；合集过滤、重命名、重定位和录制派生项目保存仍存在断链 |
| 时间轴编辑器 | 部分完成 | 片段裁剪/分割/变速/静音/音量与片段级撤销重做已接入；移动逻辑未接 UI，字幕/标注/缩放的历史与拖拽交互待补；已有场景背景与光标参数面板 |
| 导出与项目文件 | 部分完成 | 真实 FFmpeg 渲染 MP4/GIF；`.recordly` 读写函数和原生选择器已存在，但 UI 入口、完整字段、编码参数和严格原子覆盖仍需补齐 |

### 2.2 验证记录

- `cargo check --offline` 与 `npm run build` 均通过，编译告警已清零。
- 安装版端到端实测：启动 → 录 8s → 暂停 → 继续 → 录 4s → 停止，产出 **14.66s / 1920×1080 / h264 + AAC / 615KB** 的成片，暂停分片拼接正确。
- 安装包 `RustRecordly_0.2.0_x64-setup.exe` 静默安装后布局为 `rust-recordly.exe` + `tools/ffmpeg.exe` + `uninstall.exe`，`find_ffmpeg()` 能正确命中随包 FFmpeg。
- 已内置 `RECORDLY_SELFTEST=1` 自检开关，可在真实 Tauri 进程中脱离前端页面验证录制链路。

### 2.3 当前限制与后续对齐方向

以下是 `0.2.0` 当前工作区的限制，不是最终产品边界：

- **平台与采集**：当前仅支持 Windows 主显示器全屏录制；macOS/Linux、窗口/区域与多显示器 UI、系统回环音频、独立麦克风轨和摄像头链路尚待实现或接通。
- **保存与可信度**：录制派生项目保存、自动保存、完整工程字段持久化、原子覆盖和磁盘工程入口仍需修复；预览与导出在背景、裁剪、字幕动画、标注和音频等方面尚未完全一致。
- **编辑与动效**：片段重排/合并、区间删除与变速、外部音频、多选吸附、完整撤销重做，以及高级缩放、系统光标形状和真实隐私遮挡仍待补齐。
- **字幕与智能化**：本地 ASR、词级时间戳、多语言字幕轨和自动敏感信息检测尚未实现。鼠标轨迹与光标特效只对带有 `.cursor.json` 的新录像生效；外部导入视频没有轨迹时不会凭空生成光标。
- **自动化与系统能力**：本地 MCP / CLI、国际化、自定义快捷键和自动更新尚未实现。
- **明确不做**：账号登录、云分享、评论协作、订阅支付与许可证门控不属于产品目标；现有假分享链接等误导性入口应移除，而不是补接云服务。

完整差距、证据和分阶段目标见[功能差异分析](与GitHub原版功能差异分析.md)。

---

## 三、项目构建方式

### 3.1 环境要求

| 依赖 | 版本 / 说明 |
|---|---|
| Rust（rustup） | 1.100+，edition 2021 |
| Node.js + npm | LTS 22+ |
| Microsoft C++ Build Tools | 勾选「使用 C++ 的桌面开发」+ Windows SDK |
| WebView2 Runtime | Win11 内置；Win10 需另行安装 |
| Git | 拉取依赖 |
| FFmpeg | **无需单独安装**：仓库 `tools/ffmpeg.exe` 已随构建打包，开发态 `find_ffmpeg()` 也会自动查找 |

在仓库根目录先安装前端依赖：

```bash
cd frontend
npm install
```

### 3.2 开发运行

```bash
# 在项目根目录执行（tauri dev 会同时启动 Vite 1420 端口与 Rust 桌面窗口）
frontend/node_modules/.bin/tauri dev --config src-tauri/tauri.conf.json
```

只调试前端界面（浏览器模式，IPC 自动降级为 mock）：

```bash
cd frontend
npm run dev        # http://localhost:1420
```

> 注意：直接 `cargo run` 或 `cargo build --release` 产出的 exe **不内嵌前端**（未启用 `custom-protocol` 特性），启动时会去找 `localhost:1420` 的 Vite 服务；正式出包必须使用 `tauri build`。

### 3.3 构建安装包

```bash
# 必须在仓库根目录执行，通过 --config 指向 Tauri 配置
frontend/node_modules/.bin/tauri build --config src-tauri/tauri.conf.json
```

构建流程：`tauri.conf.json` 的 `beforeBuildCommand` 会在 `frontend/` 内执行 `npm run build` → 生成 `frontend/dist` → Rust 以 `custom-protocol` 特性内嵌前端资源并编译 → 打包 NSIS 安装程序。

产物位置：

```text
src-tauri/target/release/rust-recordly.exe
src-tauri/target/release/bundle/nsis/RustRecordly_0.2.0_x64-setup.exe
```

### 3.4 运行时数据目录

应用数据固定落在用户可写目录（安装到 `Program Files` 时也可正常写入）：

```text
%LOCALAPPDATA%\com.recordly.rust\
├── videos\      # 录制与导入的视频文件（list_recordings / delete_recording 仅操作此目录）
├── cache\       # rec_{文件名}.png 缩略图缓存
└── ...          # 配置与日志
```

前端 localStorage 保存项目记录（`rl_projects`）、素材集归档（`rl_collections`）、主题与侧边栏折叠状态。

### 3.5 常见问题

- **构建报 Cargo 缓存锁**：确认没有残留的 `cargo build` 进程占用锁后再重试。
- **录制不出画面 / 只录到 1 秒**：检查是否有残留 `ffmpeg.exe` 占用 gdigrab 设备，结束残留进程；设置页「录制自检」可查看逐档启动尝试结果。
- **沙箱/无 GPU 环境下 WebView2 崩溃**：可设置 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--disable-gpu --no-sandbox --disable-gpu-compositing --disable-software-rasterizer --disable-features=RendererCodeIntegrity"`。
- **修改了 Rust 代码后界面没变化**：前端热更新不会重新编译 Rust 后端，需重启 `tauri dev` 或重新执行 `tauri build`。

---

## 四、文档索引

| 文件 | 内容 |
|---|---|
| [与GitHub原版功能差异分析.md](与GitHub原版功能差异分析.md) | 以固定原版 commit 为基线的逐项差异、证据等级、当前限制与改进优先级 |
| [功能对齐需求契约](../.claude/artifacts/designs/cross-platform-local-parity.md) | 已确认的全平台本地功能范围、排除项、边界与二值验收条件 |
| [ADR 0001](../docs/adr/0001-cross-platform-local-parity.md) | 采用 Windows / macOS / Linux、本地优先全量对齐目标的架构决策 |

> 文档中的“当前实现”“已完成”只描述对应代码快照；“最终目标”“规划”不代表当前版本已经交付。早期 `01`～`04` 号文档和 `assets/` 当前不在工作区，不再作为有效索引列出。
