# Recordly-Rust 项目说明

> 版本：`0.2.0`　|　当前平台：Windows（x64）　|　目标平台：Windows / macOS / Linux　|　更新时间：2026-12-27
> 一句话定位：**本地优先的桌面录屏与视频剪辑工具**，录制 → 素材归档 → 时间轴编辑 → 预览 → MP4/GIF 导出，核心创作流程在本机完成，无需登录。
> 产品目标：在保留本地优先原则的前提下，对齐 GitHub 原版的跨平台录制、编辑、导出、本地自动化与系统体验；不引入账号、云分享、评论协作、订阅支付或许可证门控。

---

## 一、项目背景

### 1.1 缘起与目标

本项目是对 GitHub 开源桌面录屏软件 **Recordly 2.0**（原版为 Electron + React/TypeScript 架构）的 Rust 复刻实践。目标是在保留原版核心体验的前提下，用更轻量的技术栈实现一条完整可用的本地创作闭环：

- **录制**：屏幕采集走 ddagrab（可选显示器）；窗口采集（gdigrab `hwnd`）与区域框选已由原生悬浮条菜单提供，主窗口「窗口录制 / 区域录制」按钮仍是禁用占位；麦克风与系统声音各自独立成轨（`mic.m4a` / `system.m4a`，WASAPI 回环优先匹配同声卡 dshow 设备）；摄像头独立轨并提供悬浮预览；支持暂停/继续/停止/丢弃、倒计时与原生 Win32 悬浮录制条（含录制源/设备菜单、摄像头形状与大小切换）；录制时同步采集鼠标轨迹与点击元数据（`.cursor.json`），画面不烧死系统光标；音频/摄像头/屏幕分段按首帧落盘时间在收尾时对齐，避免独立进程启动先后造成音画偏差；
- **素材管理**：录制产物自动归档到 `%LOCALAPPDATA%\com.recordly.rust\videos`，支持素材集分组与重命名、磁盘导入、筛选/排序/分页、多选与单项/批量删除；单个录制素材的物理重命名、回收站与真正的重链接尚未实现（现有「重链接」仅重新探测元数据）；
- **核心动效（对标原版 Recordly）**：按鼠标点击位置聚类**自动生成缩放片段**（焦点居中、平滑放大/回缩、不露黑边），支持手动缩放与倍率/焦点编辑；支持 8 种光标样式、光标大小/平滑/回弹/闲置隐藏，以及 6 种点击特效（圆点/圆环/涟漪/聚光灯/放射线/双环）的颜色/大小/不透明度/时长配置；
- **编辑**：真实多轨时间轴（录屏 + 摄像头 + 麦克风 + 系统声音 + 字幕 + 缩放；标注只存在于左侧面板，没有时间轴轨道），片段裁剪、分割、复制、变速、静音、音量调节与撤销重做（撤销只覆盖录屏片段和媒体片段，不含字幕与标注），支持 Ctrl+S 保存、Ctrl+D 复制、S 分割等快捷键；片段左右移动命令已实现但尚未接入界面；场景面板可选图片/视频/颜色预设并调节内边距、模糊、阴影、圆角与裁剪，但导出只读取其中部分参数（视频预设仍是静态渐变）；摄像头可自由拖到整幅场景（含背景与留白区）并保存自由坐标，支持九宫格锚点、画框宽高、边距、圆角、阴影、镜像与「随缩放变化」，画面样式提供「标准 / 柔和模糊 / 隐藏」三档（柔和模糊按原版语义只虚化画框四周一圈、中心保持清晰），预览与导出共用同一套坐标换算；
- **导出**：FFmpeg 真实渲染 MP4 / GIF，可烧录缩放、光标、点击特效、摄像头与多音轨混音、画面背景与进度反馈；编码「快速/均衡/画质」三档已分别映射到 `ultrafast crf23` / `veryfast crf21` / `medium crf18`，输出宽高统一取偶数；背景、阴影与圆角预渲染为静态 PNG 后复用，圆角遮罩改为预渲染 PNG，圆形摄像头遮罩单帧渲染后循环复用，回退滤镜链的阴影改为 1/4 分辨率模糊，纯色背景不再做无意义 boxblur，滤镜分支启用多线程；导出先写临时文件，完整成功后才替换目标文件，中断/取消不会留下无法播放的半成品，导出中可取消；设置页「硬件加速」开关仍不影响导出（后端没有 GPU 编码路径）；预览与成片在背景模糊、裁剪、字幕动画等细节上尚未完全一致；
- **隐私遮挡**：标注里的「遮挡」已改为真实模糊/像素化/纯色区域：预览用 `backdrop-filter` 模糊底层画面，导出用 FFmpeg `crop + boxblur/pixelize/drawbox + overlay` 按时间区间处理，不再叠加半透明灰块；
- **项目持久化**：`.recordly` 读写、录制后自动生成初始工程、返回首页自动保存、Ctrl+S、工具栏保存与导出成功后保存均已接通；保存使用同目录临时文件 + `MoveFileExW` 原子替换，失败时保留原文件；设置页「自动保存」开启后编辑器每 5 秒比对工程快照并落盘；崩溃恢复能力尚未实现，界面已标为「未支持」。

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
├── frontend/                    # 真实应用前端（Vue3 + Vite，端口固定 1420）
│   ├── src/
│   │   ├── api.js               # Tauri IPC 封装与环境检测
│   │   ├── views/               # Home / Record / Editor / Library / Open / Settings
│   │   ├── components/          # 通用组件；projects/ 项目与录制列表；editor/ 编辑器面板
│   │   ├── composables/         # 流程组合函数：editor/ 编辑流程、recorder/ 录制流程
│   │   ├── stores/              # editor（timeline/media/clips/export）、cursor、project、assets 等
│   │   └── styles/              # 主题与全局样式
│   └── tests/                   # Node 原生测试（npm test），覆盖工程保存、场景配置与导航状态
├── src-tauri/                   # Rust 后端与 Tauri 配置
│   ├── src/main.rs              # 入口：模块声明与命令注册
│   ├── src/window.rs            # 主窗口初始化、系统托盘、命令注册表
│   ├── src/capture.rs           # 录制启动：采集模式选择与设备解析
│   ├── src/recording/           # args / process / segments / session：FFmpeg 录制会话
│   ├── src/exporter/            # plan / scene / filters / camera / cursor / process / pipeline：导出管线
│   ├── src/cursor/              # 遥测采样、缩放模型、软件光栅化与透明轨道编码
│   ├── src/bar/                 # 原生 Win32 悬浮条：window / draw / view / region / camera_preview / ffi
│   ├── src/library.rs、library/ # 素材库命令与列表扫描
│   ├── src/project.rs、project/ # 工程读写、原子保存、项目列表与打开
│   ├── src/file_store.rs        # 同目录临时文件 + MoveFileExW 原子替换
│   ├── src/diagnostics.rs       # FFmpeg 状态、音频设备枚举与录制自检
│   ├── src/tests.rs、tests/     # 集成测试：参数、录制、导出、光标、真实鼠标
│   ├── capabilities/            # 窗口权限声明
│   ├── tauri.conf.json
│   └── Cargo.toml
├── prototype/                   # UI 原型工程（独立可运行，用于界面迭代验证）
├── tools/ffmpeg.exe             # 随包分发的 FFmpeg（构建时复制到 exe 同级 tools/）
└── docs/                        # 当前项目说明与原版功能差异分析
```

---

## 二、开发进度

当前版本 `0.2.0` 已打通 **录制 → 素材库 → 时间轴编辑 → 预览 → MP4/GIF 导出** 的完整闭环，并产出可安装的 NSIS 安装包。

### 2.1 当前实现概况

| 模块 | 状态 | 说明 |
|---|---|---|
| 桌面框架与窗口控制 | ✅ | 无系统标题栏，自定义最小化/最大化/关闭；编辑器工具栏与主标题栏按钮规格统一；托盘常驻、关闭时可选「保留托盘 / 直接退出」 |
| 环境检测与诊断 | ✅ | 启动探测 FFmpeg；设置页提供 `diagnose_recording` 阶梯式录制自检 |
| 录制管线 | 部分完成 | 全屏 ddagrab（可选显示器）、窗口 gdigrab `hwnd` 与区域框选均已由悬浮条菜单接通；主窗口的窗口/区域按钮仍禁用且 `tray.js` 写死 `regionEnabled:false`；麦克风与系统声音独立成轨、摄像头独立轨；`RecordingSession` 分段模型支持暂停/继续/停止；`draw_mouse=0` 配合鼠标轨迹重建；鼠标轨迹与点击写入同名 `.cursor.json`；录制结束自动生成工程并进入编辑器；`-movflags +faststart` |
| 悬浮录制条 | ✅ | 原生 Win32 GDI 圆角悬浮条（非 WebView），`WDA_EXCLUDEFROMCAPTURE` 真正从录像剔除（显隐后先重置 0 再设 0x11 防黑块）；录制源（显示器/窗口/区域）、麦克风、系统声音、摄像头、倒计时菜单；摄像头悬浮预览支持九宫格定位、形状与缩放；停止/丢弃由后端完成后恢复主窗口 |
| 自动缩放与光标动效 | 部分完成 | 点击聚类自动生成缩放区间；焦点安全区约束 + smoothstep 平滑出入；8 种光标样式/6 种点击特效及参数调节；预览与导出共用缩放和轨迹模型，但非 30fps、重叠缩放等边界仍未统一 |
| 素材库与项目管理 | 部分完成 | 磁盘扫描真实录像、素材集分组与重命名、磁盘导入、筛选/排序/分页、多选、单项与批量删除；单个素材重命名、回收站、真正的重链接尚未实现 |
| 时间轴编辑器 | 部分完成 | 多轨（录屏/摄像头/麦克风/系统声音/字幕/缩放，标注不上时间轴）；裁剪/分割/复制/变速/静音/音量与撤销重做（不含字幕/标注）；Ctrl+S 保存、Ctrl+D 复制、S 分割等快捷键；片段左右移动命令已实现但未接界面 |
| 导出与项目文件 | 部分完成 | 真实 FFmpeg 渲染 MP4/GIF，支持摄像头与多音轨混音、缩放/光标/点击特效、真实隐私遮挡、背景与分阶段进度；编码三档已映射到不同 x264 preset/CRF，输出宽高自动取偶，支持导出取消与半成品清理；工程保存为原子替换，返回首页/快捷键/导出成功/自动保存均会落盘；硬件加速开关与崩溃恢复仍未实现 |

### 2.2 验证记录

- 2026-12-27 静态场景导出优化验证：Rust 导出用例 **6/6**、前端测试 **14/14**、Clippy 与前后端构建通过；真实 1080p 素材的 10 秒链路（背景/阴影/圆角、圆形摄像头、缩放、混音、H.264/AAC）用时 **9.02 秒**，整段解码无错误且抽帧画面正确。完整 Rust 套件 25 项中 21 项通过，4 项依赖真实屏幕/摄像头采集的用例因 FFmpeg 未输出画面失败，不作为全绿验证。
- 提交 `30e4a16` 后的本轮验证：`npm test` **14/14 通过**（含场景默认值、场景配置持久化、音频轨道映射回归），`npm run build` 通过。
- 结构约束抽查：`main.rs` 32 行；本轮扫描 `src-tauri/src` 与 `frontend/src` 未发现超过 500 行的源文件；函数长度未逐项复验。
- 历史记录（提交 `ed85665`，本轮未复验，仅作当时快照）：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test -- --test-threads=1`（22/22）、`npm test`（9/9）、`npm run build` 通过；安装版实测产出 14.66s / 1920×1080 / h264 + AAC 成片。
- 已内置 `RECORDLY_SELFTEST=1` 自检开关，可在真实 Tauri 进程中脱离前端页面验证录制链路。

> 前端测试数量会随用例补充变化，以上数字只对应所列提交；Rust 侧测试依赖真实录屏/摄像头/鼠标设备，未在本轮重新执行。

### 2.3 当前限制与后续对齐方向

以下是 `0.2.0` 当前工作区的限制，不是最终产品边界：

- **平台与采集**：当前仅支持 Windows；macOS/Linux 原生适配未开始；多显示器选择已在悬浮条接通，但主窗口录制页的窗口/区域按钮仍禁用，跨屏合并录制与窗口跟随缩放仍待完善。
- **保存与可信度**：返回首页、Ctrl+S、工具栏、导出成功与「自动保存」都会保存；崩溃恢复未实现，界面已明确标注「未支持」；工程以时间轴快照为主，上游 `.recordly` v2/v3 迁移未实现；预览与导出在背景模糊、裁剪、字幕动画和音频细节上尚未完全一致。
- **编辑与动效**：片段左右移动命令未接入界面；区间删除与变速、片段合并、多选吸附、外部音频、分离音频、淡入淡出与归一化未实现；标注不显示在时间轴轨道上，撤销重做不覆盖字幕与标注；连续运镜、运动模糊与系统光标形状读取未实现；真实隐私遮挡已支持模糊/像素化/纯色，跟踪遮挡未实现；非 30fps 与重叠缩放边界未统一。
- **导出与设置真实性**：编码三档已生效；「硬件加速」开关不改变实际输出（没有 GPU 编码路径）；倒计时与麦克风开关已改为直接控制真实录制参数。
- **字幕与智能化**：本地 ASR、词级时间戳、多语言字幕轨与自动敏感信息检测尚未实现，字幕需手动录入；鼠标轨迹与光标特效只对带有 `.cursor.json` 的新录像生效，外部导入视频不会凭空生成光标。
- **自动化与系统能力**：本地 MCP / CLI、国际化、自定义快捷键和自动更新尚未实现；后端注册的 `primary_resolution`、`make_thumbnail`、`pick_video`、`rename_recording`、`choose_storage_folder` 五个命令目前没有前端调用（`list_audio_devices` 已用于首页环境检测，`reveal_path` 已用于导出后定位文件）。
- **明确不做**：账号登录、云分享、评论协作、订阅支付与许可证门控不属于产品目标；编辑器已移除假的分享链接，导出完成后提供「打开位置」而非伪分享入口。

完整差距、证据和分阶段目标见[功能差异分析](与GitHub原版功能差异分析.md)。

---

## 三、项目构建方式

### 3.1 环境要求

| 依赖 | 版本 / 说明 |
|---|---|
| Rust（rustup） | 稳定版，建议 1.77 及以上（`Cargo.toml` 使用 edition 2021，未声明 `rust-version`） |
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

### 3.5 测试与静态检查

```bash
# 前端：工程保存、删除确认与导航状态回归（Node 原生 test，无额外依赖）
cd frontend
npm test

# 后端：格式化、静态检查与全量测试（单线程避免录屏/摄像头/鼠标用例争用设备）
cd src-tauri
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test -- --test-threads=1
```

### 3.6 代码组织约定

- 单个源文件不超过 **500 个物理行**；一个文件只承担一个主要职责。
- 单个函数以 **40 行以内**为目标、**60 行为硬上限**；缩进不超过 3 层，参数不超过 4 个。
- 超过限制时按业务职责拆分模块（Rust 采用「原文件 + 同名目录子模块」），不按行数机械切段，也不靠压缩语句规避。
- 多参数入口使用有领域含义的参数对象（如 `StartParams`、`BarSettingsInput`、`CursorRenderRequest`、`ZoomPanRequest`）。
- Rust 使用 `cargo fmt` 默认风格；前端沿用现有风格；代码注释使用中文并解释原因而非复述代码。

### 3.7 常见问题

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
| [ADR 0001](adr/0001-cross-platform-local-parity.md) | 采用 Windows / macOS / Linux、本地优先全量对齐目标的架构决策 |

> 文档中的“当前实现”“已完成”只描述对应代码快照；“最终目标”“规划”不代表当前版本已经交付。早期 `01`～`04` 号文档和 `assets/` 当前不在工作区，不再作为有效索引列出。
