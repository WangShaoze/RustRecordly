# RustRecordly 与 GitHub 原版 Recordly 功能差异深度对照报告

> **文档编号**：`DOC/05`（重建版，整篇替代旧版同名文档；Windows 下 `doc/` 与 `DOC/` 为同一目录，当前 `doc/README.md` 的文档索引已链接到本文件）  
> **报告日期**：2026-12-25（UTC+8）  
> **旧版声明**：此前 `doc/05-与GitHub原版功能差异分析.md` 基于 2026-12-18 的旧路径和旧代码快照，且存在“暂停/继续未实现”与“字幕/缩放已烧录”等自相矛盾的表述，其结论**全部废止**，以本文为准。  
> **审计方式**：逐文件源码静态审计 + Git 元数据核对 + 随包 FFmpeg 二进制 `-version/-encoders/-filters` 实测 + 上游 i18n/IPC 静态计数。**本次未运行 `cargo test`、未重跑真实录屏/导出、未编译或启动上游 Electron 应用**。代码中实现但未经本次运行验证的功能，均按代码事实描述，不等同于“当日真机零缺陷”。

> **产品目标更新（2026-12-26）**：已确认最终目标为 Windows / macOS / Linux 三平台支持，并对齐原版本地录制、素材库、时间轴、动效、字幕、预览与导出、本地 MCP、国际化和自动更新能力。账号、云分享、评论协作、订阅支付与许可证门控永久排除。本文差异表仍描述审计快照的当前实现，新增目标不代表已经交付；完整验收口径见[功能对齐需求契约](../.claude/artifacts/designs/cross-platform-local-parity.md)。

---

## 0. 对比对象、精确基线与证据规则

### 0.1 两个对比对象是谁（排除同名项目干扰）

GitHub 上名为 Recordly 的项目不止一个（例如 Chrome `<video>` 录制扩展 `u1aryz/recordly`，以及多个滞后数月、README 和许可证标注不一致的 fork）。本报告中的“GitHub 原版 Recordly”**唯一指代官方组织仓库 `https://github.com/webadderallorg/Recordly`**（GitHub API `fork: false`、owner 为组织 `webadderallorg`、主页 `recordly.dev`）。

本地“现在 Rust 的 Recordly”指 `D:\Devleop\code\pythonCode\RustRecordly`。候选目录 `D:\工作\协助\rust-recordly` 经核实只存放早期技术规范文档和 `prototype` 目录，不是当前 Git 工程。

| 项目 | 本地 RustRecordly | GitHub 原版 Recordly |
| --- | --- | --- |
| 仓库 / 来源 | `origin = https://github.com/WangShaoze/RustRecordly.git` | `https://github.com/webadderallorg/Recordly`（浅克隆至临时缓存目录审计） |
| Git 基线 | `main`，HEAD `217514f2fa1b91ae4b6ee449dc6d38e12474b968`（`2026-12-22 09:31:18 +0800`，提交说明 `V0.0.1`），与 `origin/main` 一致 | `main`，commit `58d2c41f4d81f92faafc3941391da384d2bd9f9d`（`2026-12-24T14:03:58+01:00`，说明 `Merge pull request #1499 from webadderallorg/fix/export-memory-1427`） |
| 工作区状态 | **含大量未提交改动与未跟踪核心文件**。`main.rs`、`EditorView.vue`、`App.vue`、`tray.js` 等已修改；`src-tauri/src/bar.rs`、`src-tauri/src/cursor.rs`、`frontend/src/stores/cursor.js` 均为 **Git 未跟踪（`??`）** 但已接入编译/运行的真实文件 | `--depth 1` 干净克隆，无本地改动 |
| 版本号字段 | `Cargo.toml`、`tauri.conf.json`、`frontend/package.json` 均为 `0.2.0`（Git 提交说明仍写 `V0.0.1`） | `package.json` `version: 2.0.0`（`.recordly` 工程格式已存在 v2 / v3） |
| 时点热度（仅供参考） | — | 审计查询时 GitHub API：stars 38,902、forks 3,246、open issues 292，仓库体积约 460 MB |

**特别重要**：如果只看 Rust 仓库的最后一次提交 `217514f`，会漏掉原生悬浮条（`bar.rs`）、鼠标轨迹与光标重建（`cursor.rs`）、前端光标与自动缩放 store（`stores/cursor.js`）等当前工作区最关键的新增能力。本报告评估的是**包含未提交与未跟踪文件的真实工作区代码**。

### 0.2 不计入产品能力的目录与模式

- `prototype/`：独立的 Vue UI 原型工程，与 `frontend/src` 大量文件已经分叉（无真实的 `api.js`、`editor.js`、`overlays.js`、`cursor.js`），含模拟数据和独立测试脚本（如 `test-copy.mjs`）。**原型里演示的界面不视为已实现功能**。
- `RecorderBarApp.vue` / `components/FloatingRecorder.vue` 与 `main.js` 的 `#/recorder-bar` 分支：属于旧 WebView 悬浮条方案残留。当前 `show_recorder_bar`（`main.rs:2531` 附近）只调用 `bar::show(&app)` 创建**原生 Win32 GDI 悬浮条**，并隐藏主窗口；`tauri.conf.json` 只配置了 `main` 窗口。`App.vue` 向 `recorder-bar` 发送的 `emitTo('recorder-bar', 'recorder-bar:state', ...)` 和 `RecorderBarApp.vue` 之间的事件链在当前原生悬浮条模式下**实际没有接收者**。
- `frontend/src/api.js` 的浏览器降级模式：在非 Tauri 浏览器环境直接 `invoke` 会打印警告并返回 mock 数据，不能将浏览器预览中的表现当作桌面端真实能力。
- 上游 `ExtensionManager.tsx`：上游自 v1.4.0 起**已禁用扩展安装与扩展市场**（根目录 `EXTENSIONS.md` 全文仅 5 行，明确说明面板仅为导航和旧工程兼容保留，界面文案 `extensionsAreNoLongerAvailable` / `extensionsUnavailableDescription` 亦印证）。因此“原版有可用插件市场”属于过时印象，不作为原版现行优势计入。

### 0.3 证据等级标记（全文表格通用）

- **A｜源码实装可达**：前后端链路接通，UI 有可达入口并调用真实后端/渲染逻辑（本次未重跑真机时仍会注明）。
- **B｜代码存在但未接线**：后端或函数已实现，但 UI 禁用、无按钮、参数被前端写死或目标窗口不存在。
- **C｜占位 / 降级 / 展示与实现不符**：UI 有开关、按钮或文案，但实际不生效、传错参数、只生成静态替代品或返回假数据。
- **—｜未实现**：源码中无对应功能链路。

### 0.4 审计期间目标目录发生的外部并发变动（如实记录）

会话开始时 `doc/` 下存在被 Git 跟踪的 `01-产品功能规格.md` 至 `05-与GitHub原版功能差异分析.md`、`README.md` 和 `assets/` 下 3 张 PNG。约 06:52 前后，外部进程将这些已跟踪文件删除（`git diff --name-status` 显示未暂存 `D`），同时目录内出现了未跟踪的 `doc/开发环境搭建清单.md`（原修改时间 12 月 17 日）。截至本文写入时，`doc/` 磁盘上仅剩 `README.md` 与该新增文件。

2026-12-25 初次重建本文时未恢复 01–04 或图片，也未删除、改动他人的未跟踪文件。2026-12-26 经用户确认目标后，本轮已同步更新 `doc/README.md` 的当前能力口径、最终范围、限制和索引；具体差异仍可参照本文第 1、3、13 节交叉核对。本文补充了代码内部大量“后端已写但前端未接通/未生效”的细节，README 不再将相关能力笼统标为已完成。

### 0.5 产品目标与审计现状的边界

2026-12-26 已确认：最终产品不是“仅 Windows 的轻量录屏工具”，而是 **Windows / macOS / Linux 三平台、本地优先、覆盖原版本地创作与自动化能力** 的桌面应用。

- 目标范围包括录制、素材库、工程持久化与兼容、时间轴、音频、动效、字幕、本地 ASR、预览与导出、本地 MCP / CLI、国际化、自定义快捷键和自动更新。
- 云账号、云分享、评论协作、云配额、订阅支付、桌面许可证门控及官方云服务运营明确不做；原版中的这些差异不是待补项。
- “三平台支持”指核心创作闭环在三平台真实可用；原版本身仅限特定操作系统的功能按平台支持矩阵标注。平台差异应通过原生适配和明确提示表达，不得用假数据、无响应按钮或伪造结果掩盖。
- “功能对齐”指用户可见行为、工程数据和成片效果对齐，不等于复制上游源码、品牌资产或内部技术栈。
- 本报告其余现状表仍以第 0.1 节代码快照为准；目标状态与当前等级 `A/B/C/—` 不得混用。

---

## 1. 一页结论（Executive Summary）

### 1.1 总体判断

两者已经**不在同一个成熟度量级，也不是简单的“同一软件的 Rust 重写”**：

- **RustRecordly（本地工作区）**是一个 **Windows 单机、本地优先、围绕外部 FFmpeg 进程构建的轻量录屏与粗剪工具骨架**。底层用 FFmpeg `ddagrab`（DXGI Desktop Duplication）+ `d3d11va` 硬解帧下载到 CPU + `libx264` 编码录制，编辑器用 Vue + 原生 `<video>` + CSS transform + Canvas 2D 做预览，导出时用 FFmpeg `filter_complex`（`concat`、`zoompan`、`overlay`、`geq` 圆角蒙版、`palettegen` GIF 调色板）合成。
  - 它的**代码实现度高于 UI 接线完成度**：暂停/继续分段拼接、鼠标轨迹/点击 sidecar、8 款光标样式、7 种点击特效、光标点击缩放回弹、点击聚类自动缩放、原生 Win32 防采集悬浮条、裁剪/变速/音量/静音导出、静态背景+圆角+阴影导出、SRT/VTT 导入解析均已写入代码。
  - 但它同时存在大量**“界面有、后端没有/收不到/忽略”的断链与伪功能**：标注检查器不可达、区域录制入口关闭且参数写死、`.recordly` 导入导出函数无按钮、导出编码三档无效、视频背景全是静态渐变、背景模糊逻辑错误、字幕动画导出静态化、遮挡标注只是半透明灰块（**不能真正防泄密**）、分享链接是随机字符串、`Ctrl+S` 对最常用的录制派生项目假保存等。
- **GitHub 原版 Recordly**是一个 **跨 macOS / Windows / Linux 的成熟桌面产品 + 本地 AI/自动化平台 + 云服务生态**：
  - 原生采集辅助程序矩阵：macOS Swift `ScreenCaptureKitRecorder` / `VisionMasks` / `MetalVideoExport` / `SystemCursorAssets`；Windows C++ WGC 采集（`electron/native/wgc-capture`、`windows-capture`）、原生音频、Windows GPU 导出（D3D11/MediaFoundation/NVENC 诊断字段）、NVIDIA CUDA compositor；Linux X11 / Wayland Portal（含 Rust 编写的 `electron/native/portal-cursor` crate）。
  - 现代媒体栈：PixiJS 8（WebGPU/WebGL 渲染）+ WebCodecs + Mediabunny + mp4box + web-demuxer + 多后端多路由回退导出管线，而非单一 FFmpeg 滤镜图。
  - 远超 Rust 版的功能域：系统声音与麦克风独立音轨、摄像头独立录制与后期叠加、区间红色删除 Trim、按区间变速 SpeedRegion、外部音频轨与淡入淡出、本地 Whisper base/small 与 Parakeet v3 语音转字幕（多语言、词级时间戳、SRT/VTT 随片导出）、macOS Vision Redact 隐私自动检测与遮罩跟踪、专业缩放弹簧/运镜连接/运动模糊模型、未压缩/压缩代理预览（Preview Proxy）、真实云分享（分片上传、时间戳评论、密码/过期、私密库）、账号与 Stripe/桌面许可证、自动更新多通道与指定版本安装包下载、14 种语言、自定义快捷键，以及完整的**本地 MCP / CLI Agent 接口**（可被外部 AI 编程助手驱动剪辑、转写、审阅、渲染、检查画面和脚本录制演示）。

### 1.2 规模与接线率客观指标

| 指标 | 本地 RustRecordly（工作区） | GitHub 原版（commit `58d2c41`） | 口径说明 |
| --- | --- | --- | --- |
| 前端到后端 IPC 字面量通道数 | Tauri `generate_handler!` 注册 **35** 个命令，前端实际 `invoke('名称')` 调用 **27** 个，**8 个注册后无人调用** | `preload.ts` 中 `ipcRenderer.invoke` 字面量 **155** 个不同 channel；`electron/` 内 `ipcMain.handle` 字面量 **185** 个 | 仅按静态字符串字面量统计，不含动态拼接、`ipcMain.on` 事件推送；两者体量与抽象层级不同，仅作量级参考 |
| 后端核心代码分布 | `main.rs` 3,069 行、`cursor.rs` 1,312 行、`bar.rs` 953 行 | `electron/`、`src/lib/exporter/`、`src/components/video-editor/`、`electron/native/`（C++/Swift/CMake/Rust crate）多模块分层 | Rust 大量逻辑集中在单个 `main.rs` |
| 测试资产（静态文件计数，未运行） | Rust `#[test]` 共 **12** 个（`main.rs` 7、`cursor.rs` 5，含真实录屏/鼠标链路测试）+ `RECORDLY_SELFTEST` 运行期自测；前端无 Vitest 配置 | `src/`、`electron/`、`services/` 下 `*.test.*` 共 **579** 个文件；`tests/`（`ui`、`studio`）下 `.ts` **213** 个；构建脚本含 Vitest/Playwright/Biome/`i18n:check` | 只证明文件存在，不代表本次全部跑通 |
| 界面语言 | **仅中文硬编码**，无 i18n 框架；语言下拉只写 localStorage | **14** 种语言目录；英文 15 个命名空间合计 **2,132** 个叶子文案键，运行时可切换并持久化 | 14 种：`de, en, es, fr, it, ja, ko, nl, pt-BR, ru, tr, vi, zh-CN, zh-TW` |

8 个“后端已注册但前端零调用”的 Tauri 命令（逐一精确核对）：  
`primary_resolution`、`make_thumbnail`、`pick_video`、`reveal_path`、`list_audio_devices`、`list_displays`、`rename_recording`、`choose_storage_folder`。  
（注意：`choose_storage_folder` 即使在设置页附近被间接引用，经字面量 `invoke` 精确匹配确认前端无任何调用；而另有一处 `open_storage_folder` 调用传 `kind:'cache'` 也会打开错目录，见第 7 节。）

### 1.3 Rust 版相对原版的真实优势或差异化亮点

客观说，Rust 版并非全面落后，以下点有其自身价值：

1. **零账号、零联网、零订阅门控的纯粹本地链路**：录制、编辑、导出不需要登录，不存在云额度或桌面许可证激活检查。原版虽可本地免费使用 dev build、不登录也能本地录制导出，但包含账号、Stripe/桌面许可证、云分享配置与多种在线壁纸/反馈入口。
2. **录制端悬浮条的防采集处理直接且轻量**：原生 Win32 GDI 窗口通过 `SetWindowDisplayAffinity(..., WDA_EXCLUDEFROMCAPTURE)` 让悬浮条不出现在录屏中（`bar.rs`），不依赖 WebView2 子窗口透明与合成时序，逻辑代码独立、内存开销小。原版也支持 HUD 捕获保护（`set-hud-overlay-capture-protection` / `hideHud` 设置），但实现链更长（Electron overlay 窗口 + 原生保护）。
3. **FFmpeg 命令透明、排障与自检工具直观**：外部 `ffmpeg.exe` 子进程可直接复现命令；内置 `ffmpeg_status`（版本重试、目录写探针）和 `diagnose_recording`（真实录 1–10 秒并量字节数后清理）两个真诊断命令；录制启动有 `Default` / `AllowConsole` / 复制到缓存 `Copied` 三种方式各重试 2 次的阶梯容错（退避 600ms / 1800ms，仅对无输出的瞬时退出 `TRANSIENT:` 换方式重试）。这种对特定 Windows 环境 `CreateProcess` 异常的规避设计很务实。
4. **停止与拼接兜底考虑细致**：停止时向 FFmpeg stdin 写 `q` 优雅收尾（最多等 10s 再 `taskkill /F /PID`），暂停分段用 `concat` 先 `-c copy` 流复制，失败自动回退 `libx264 veryfast crf20 + aac 128k` 重编码；多段拼接成功后清理临时分段；无音轨或静音片段在导出时补 `anullsrc` 静音保持 `concat` 音画对齐。
5. **少量面向用户的字幕文件导入入口是原版界面没有的**：Rust 编辑器支持导入 SRT / VTT / TXT 字幕文本解析为字幕条目（虽然导出预览有样式缺陷）。原版源码里也有 SRT 解析器（`electron/ipc/captions/parser.ts` 的 `parseSrtCues`），但它是用来**解析 Whisper 运行输出**的（`output.ts`），未发现面向用户导入外部 SRT/VTT 字幕文件的界面入口。

### 1.4 最关键的十大差距（按用户感知与风险排序）

1. **采集源严重受限**：只有主显示器屏幕采集真实可用（`ddagrab`）；窗口录制和区域录制 UI 禁用、前端参数写死；系统回环音频、摄像头完全未实现。
2. **工程保存不可信**：最常用的录制派生项目（ID 为 `rec:...`）按 `Ctrl+S` 不会把 timeline/overlays 写进任何持久化记录，却把“未保存”标记清掉；自动保存开关无效；撤销栈只管视频片段。
3. **预览与成片多处不一致**：编码档位、四边留白、裁剪、渐变/壁纸背景、背景模糊、字幕/标注动画、音量静音、标注图片显示、缩放重叠/帧率等存在明确差异。
4. **隐私遮挡（Blur 标注）是假的像素遮挡**：只是画半透明灰块叠上去，原画面细节仍透在下方且不做像素模糊，**用来给密码/邮箱打码会泄露隐私**。原版有真实模糊/像素化/纯色遮罩与跟踪。
5. **没有语音转字幕（ASR）与隐私自动检测（Redact）**：原版支持本机 Whisper base/small（多语 99 种）和 Parakeet v3（25 种欧洲语言、词级时间戳）及 macOS Vision 邮箱/电话/人脸/文字扫描与遮罩跟踪；Rust 只能手工敲字幕或导入文本文件。
6. **时间轴编辑深度差距**：原版是连续紧凑序列 + 区间删除 Trim + 区间变速 + 多选合并 + 片段拖拽重排 + 分离音频 + 多轨外部音乐/音效 + 淡入淡出 + 8px 吸附 + 右键菜单 + 多选框选 + Tab 切换重叠项；Rust 是固定 5 条 lane 的简化拼接，标注甚至不在时间轴上显示。
7. **导出引擎与编码能力差距**：Rust 导出硬编码 `libx264 veryfast crf20`（GPU/硬件编码器虽然在 FFmpeg 里编译了但代码完全不用）、无码率控制、无大小预估、无取消按钮、光标轨道先全尺寸 CPU 渲染成 qtrle 中间片；原版有原生 Metal / Windows GPU / NVIDIA CUDA / WebCodecs / FFmpeg 多路由自动回退、真实 `fast/balanced/quality` 调优、文件大小预估、阶段进度与取消、GIF 帧率/尺寸档位和“缩小 90% 目标”二次优化。
8. **项目互操作与文件兼容性为零**：两边扩展名虽都叫 `.recordly`，JSON schema 完全不同，互相打不开；导入上游多轨录制产物只能导入单视频，丢失分轨音频与摄像头信息。
9. **平台与生态**：Rust 强绑定 Windows（路径、Win32 API、dshow、ddagrab、`taskkill`、写死的盘符 scope）；无自动更新、无真实云分享与评论、无国际化、无插件/脚本/MCP 自动化（原版有本地 MCP 全套工具与脚本演示录制）。
10. **合规与品牌风险**：原版 `AGPL-3.0` 且官方下载/商业分发另有商业许可要求；Rust 仓库根目录**无 LICENSE 文件**却随包分发 `--enable-gpl` 静态编译的 FFmpeg，应用内和分享链接直接使用 `Recordly` / `record.ly` 品牌（详见第 9 节）。

---

## 2. 技术栈、架构与运行链路对比

### 2.1 技术栈与依赖

| 维度 | 本地 RustRecordly | GitHub 原版 Recordly |
| --- | --- | --- |
| 桌面壳 | Tauri `2`（Rust 2021），`productName: RustRecordly`，`identifier: com.recordly.rust` | Electron `^43.8.13` + `electron-builder ^26.16.1` + `electron-updater ^6.8.9` |
| UI 框架 | Vue `3.5` + Vite `6`，HeroUI styles、Phosphor icons、Tailwind | React `^19.3.0` + TypeScript + Vite + `@heroui/react ^3.2.6` + `react-aria`、`react-rnd`、`react-resizable-panels`、`@tanstack/react-virtual` |
| 预览渲染 | 原生 `<video>` 单实例顺序切源 + CSS `transform` 缩放/裁剪 + DOM + Canvas 2D（字幕/标注 canvas 与光标 canvas 叠加） | PixiJS `^8.14.0` 场景渲染器（WebGPU / WebGL 后端，`ExportRenderBackend = "webgpu" \| "webgl"`）+ 现代帧渲染管线（`modernFrameRenderer.ts` 等）+ HTML UI |
| 视频编解码与封装 | **外部进程** FFmpeg `8.1.2`（无 ffprobe 独立依赖，用 `ffmpeg -i` stderr 正则解析媒体信息；无 Mediabunny/WebCodecs） | WebCodecs + Mediabunny `^1.66.2` + mp4box `^2.2.0` + web-demuxer `^4.0.0` + FFmpeg / ffprobe（`ffmpeg-static` + 固定版本安装脚本）+ 原生 Metal / Windows GPU / CUDA 编码 |
| 原生辅助模块 | 无独立 C++/Swift helper；直接 Rust Win32 API（GDI 悬浮条、`GetCursorPos`/`GetAsyncKeyState` 轮询、`SetWindowDisplayAffinity`、系统托盘） | C++/CMake：WGC capture、Windows capture、Windows GPU export、NVIDIA CUDA compositor；Swift：ScreenCaptureKit、VisionMasks、MetalVideoExport、SystemCursorAssets、OpenProject/WindowCapture；Node 原生模块 `uiohook-napi`；Rust crate：`portal-cursor`、`cursor-monitor` |
| 字幕 AI | 无 | `build:whisper-runtime` 编译打包 whisper runtime；Parakeet v3 本地推理（`parakeet.ts`） |
| 账号 / 云 / 支付 | 无相关依赖 | `@supabase/supabase-js ^2.116.0`、`auth-storage:*` 安全存储（Keychain / Electron safeStorage）、Stripe 订阅门户与桌面许可证校验 |
| 自动化接口 | 无外部接口；仅 Tauri commands 供自身前端调用，及环境变量 `RECORDLY_SELFTEST` | 本地 stdio MCP server（`services/recordly-mcp`）+ CLI + Electron Unix Domain/Named Pipe socket 桥（`electron/editorAgent.ts`），带细粒度 token 权限 |
| 打包产物 | NSIS（`bundle.targets: ["nsis"]`），仅随包映射 `../tools/ffmpeg.exe` → `tools/ffmpeg.exe` | NSIS/Windows 安装器、Microsoft Store 构建脚本（`build:win:store`）、macOS（含分发校验脚本 `verify:macos-distribution`）、Linux（AppImage/deb 等 electron-builder 目标） |

### 2.2 随包 FFmpeg 8.1.2 实际能力（已用二进制实测核对）

仓库根目录 `tools/ffmpeg.exe` 实测输出：

- 版本：`ffmpeg version 8.1.2`（`libavutil 60.26.102`、`libavcodec 62.28.102`）。
- 编译配置关键项：`--enable-w32threads --enable-mediafoundation --enable-d3d11va --enable-dxva2 --disable-autodetect --disable-nonfree --enable-gpl --enable-version3 --enable-libx264 --enable-libvpx --enable-zlib`。
- **包含的相关编码器**：`libx264`、`libx264rgb`、`gif`、`qtrle`、`libvpx-vp9`、`aac`、`aac_mf`、`av1_mf`、`h264_mf`。
  - 注意：`h264_mf` / `av1_mf`（Media Foundation 硬件编码入口）虽然在二进制中存在，但应用**录制和导出代码硬编码 `libx264`**，没有任何地方选用它们；也没有 `h264_nvenc` / `hevc_nvenc`（`--disable-autodetect` 且无 NVIDIA 头）。
- **包含的相关滤镜**：`zoompan`、`overlay`、`concat`、`boxblur`、`gblur`、`avgblur`、`pixelize`、`xfade`、`atempo`、`loudnorm`、`format`、`scale`、`geq` 等。
- **明确不包含**：`drawtext`、`subtitles` / `libass`（`--disable-autodetect` 未启用 `libfreetype`/`libass`，二进制 filters 列表验证无 `drawtext`/`ass`）。因此 Rust 前端采用“Canvas 画字幕 PNG 再 overlay”的绕行方案是被 FFmpeg 构建配置倒逼的，不是无缘无故的设计。

### 2.3 录制与导出的数据通路对比

**原版（以 Windows/macOS 原生录制路径为例）**：
`原生采集器（ScreenCaptureKit / WGC）` → 主视频流 + 独立麦克风 sidecar / 系统声音 sidecar / 摄像头 sidecar + 光标遥测（原生 monitor / `uiohook-napi` / Portal cursor）+ 会话清单 → 编辑器 PixiJS 合成预览（WebGPU/WebGL）+ 可切换预览代理（Preview Proxy）→ 导出按 eligibility 与路由健康度依次尝试 `native-stream` / `native-static-layout` / `webcodecs` / `media-source` / `renderer` 及 Metal/Windows GPU/CUDA 加速，失败自动降级并记忆下次可用路径（`exportRouteHealth.ts`、`modernVideoExporter.recovery.test.ts`）→ 音轨离线处理（变速、混音、音量/归一化、外部音频）→ FFmpeg/原生 finalize 封装 → 可选 `.srt`/`.vtt` sidecar 或云分享上传。

**本地 RustRecordly**：
`FFmpeg lavfi ddagrab`（`draw_mouse=0` 不画系统光标）+ `d3d11va` 设备初始化 → `-vf hwdownload,format=bgra`（把显卡帧下载回 CPU 内存）→ 可选 `dshow` 麦克风单轨混入 → `libx264 -preset veryfast -crf 18|23|28 -pix_fmt yuv420p` + `aac 128k` + `+faststart` 写 `<stem>.mp4`（暂停/恢复则写 `<stem>-part<n>.mp4`）  
同时：Rust 侧 16ms 轮询 `GetCursorPos`/`GetAsyncKeyState` 写内存轨迹，停止后落盘 `<stem>.cursor.json`（`PathBuf::with_extension("cursor.json")`，即替换扩展名，不是 `foo.mp4.cursor.json`）。

导出时：
`逐片段 -ss/-t -i` → 每段 `fps,format=rgba,scale(iw,ih decrease lanczos),pad,setsar,setpts/speed` → 视频 `concat`、音频（补静音或 `atempo` 串联 + `volume` 后 `concat`）→ `geq` 圆角 alpha + `alphamerge` → 多个 `zoompan` 串联 → `color` 或静态 `background_image` 底板（`+ 可选 gblur 阴影`）→ 居中 `overlay` → 按时间区间 `overlay=0:0` 叠中点 PNG 字幕/标注 → 叠加 CPU 预渲染的 `qtrle` 光标透明轨道 `.mov` → MP4 统一 `libx264 veryfast crf20 + aac 128k +faststart`（GIF 则 `split` → `palettegen=max_colors=256` → `paletteuse=dither=bayer` → `-loop 0`），末尾带 `-shortest`。

**架构层面的关键后果**：
1. **采集与导出都是 CPU 密集且显存来回搬运**：`ddagrab` 输出 D3D11 硬件纹理后立刻 `hwdownload` 成 BGRA 系统内存，交给 CPU `libx264`；导出时 `zoompan`、光标逐帧 ARGB 绘制、圆角 `geq` 蒙版也全在 CPU 跑。在 4K60 或高分辨率多片段导出时，内存带宽与编码速度是明显瓶颈，也无法调用原版具备的 GPU 合成+GPU 编码直通路径（原版 `windowsGpuSummary` 中专门有 `gpuDecodeSurface`、`webcamOverlay`、`cursorOverlay`、`zoomOverlay` 等指标）。
2. **录制光标与画面彻底解耦（优点与代价并存）**：Rust 录制不烧系统光标（`draw_mouse=0`），完全靠后期 sidecar 画光标，好处是录后可换皮肤、改大小、加特效，且不存在光标抖动进原片的问题；代价是**任何没有 `.cursor.json` 的旧录像/外部导入视频都没有光标可画**（`render_cursor_track` 无轨迹点直接返回 `None`，即便用户在发布面板开着“显示光标”开关也不会凭空出现光标），且轨迹只有位置和按键边沿，没有系统光标形状（`cursorType`）。
3. **FFmpeg 查找存在开发机残留**：`find_ffmpeg()`（`main.rs:79–104`）依次找 exe 旁 `tools/`、`resources/`、相对目录，然后硬编码检查 `E:\develop\recordly-windows\node_modules\ffmpeg-static\ffmpeg.exe`，最后回退 PATH `ffmpeg`。正常 NSIS 安装后第一顺位命中安装目录 `tools/ffmpeg.exe`，但开发机残留路径不应留在产品代码里；也没有外部 FFmpeg 路径配置界面或自动下载/更新机制。
4. **构建 feature 陷阱**：`Cargo.toml` 用 `custom-protocol` feature 决定是否内嵌 `frontend/dist`；若开发者不带该 feature 直接 `cargo build`（非 `tauri build` 标准流程），二进制会去连接 `http://localhost:1420`。`assetProtocol.scope` 固定放行 `$EXE/**` 和 `C:/**`～`F:/**`，`csp: null`——仅限 Windows 盘符思维，且开放了全盘 C–F 静态资源读取范围。

---

## 3. 录制功能逐项严格对照

### 3.1 采集能力总表

| 功能 | GitHub 原版 | 本地 RustRecordly | 等级与关键证据 |
| --- | --- | --- | --- |
| 操作系统支持 | macOS、Windows、Linux（含 Wayland Portal 与 X11 分支处理） | 仅 Windows（Win32 API、`ddagrab`、dshow、`taskkill`、盘符 asset scope） | Rust `—`（非 Windows 未适配） |
| 全屏录制 | 整屏 `Entire screen`；多显示器可选 | 主显示器全屏可用（`output_idx` 默认 0）；后端支持传 `display` 索引指定屏，但前端不传 | Rust `A`（主屏）/ `B`（指定副屏） |
| 显示器选择 UI | 录制源选择器列出 Screens，可切换刷新；支持“暗化其他显示器”（`dimOtherDisplays` + 强度滑块） | `list_displays` 后端命令存在但前端零调用；`tray.js` 不传 `display` | Rust `B`（多显示器 UI 未接线） |
| 窗口录制 | Screens / Windows 源列表选择；macOS 支持原生窗口采集（含重叠窗口处理）与后台窗口录制（MCP README 注明 macOS 15+ 支持单独后台窗口录制） | `RecordView.vue` “窗口录制”按钮 disabled 标“即将支持”；`source` 循环切换 screen/window/region 只改标签文字，后端模式始终 `Screen`，底层 `ddagrab` 只能抓显示器输出 | Rust `—` / `C`（标签切换造成“能选窗口”错觉，实际永远录屏幕） |
| 区域录制 | `area` / 区域选择；平台差异明确：macOS 绝对桌面坐标点，Windows/Linux 归一化 `x,y,w,h`，Wayland Portal 需用户在系统弹窗手动框选 | 后端 `start_recording` 支持 `region_enabled` + `region`（`main.rs:1450–1476` 把选区中心映射到所在显示器、计算相对 `offset_x/offset_y/video_size` 传给 ddagrab），但 `tray.js:127` 硬编码 `regionEnabled:false, region:null`，UI 按钮禁用 | Rust `B`（后端基本就绪、前端完全未接） |
| 暂停 / 继续 | 原生会话控制 IPC：`pause-native-screen-recording`、`resume-native-screen-recording`；会话连续性测试覆盖 | 已实现：暂停时停当前 FFmpeg 段并 `clock.pause()`，恢复新开 `<stem>-part<n>.mp4`；`SessionClock` 扣除暂停时长，每段起点回拨 100ms 补偿 ddagrab 首帧 PTS 延迟（`cursor.rs` 注释说明）；停止时 `concat` 拼接（先 `-c copy` 失败回退重编码）并清理分段 | 双方 `A`（实现机制完全不同） |
| 丢弃录制 | `discardRecording` / `discardingRecording` 文案与流程 | 原生悬浮条 `discard` 按钮 + `discard_recording` 命令清理分段文件、轨迹 sidecar 并恢复主窗口 | 双方 `A` |
| 录制倒计时 | 有录制前准备/控制流程与设置项 | 前端 `3 → 5 → 10 → 0` 秒循环，后端 50ms 步进 `countdown_ms` 状态并支持 `cancel_recording_start`；悬浮条倒计时态可按 Esc / 关闭取消 | 双方 `A`（Rust 设置页的“倒计时开关”不生效，见 `C` 类清单） |
| 录制中标记缩放 | 快捷键 macOS `⌘+Option+Z`、Windows/Linux `Ctrl+Alt+Z`，在录制时刻写入缩放标记供后期自动生成缩放区 | `RecordView` 的 `marks` 数组 + `M` 键或“标记”按钮只写前端内存 ref，**不写入 `.cursor.json`、不转成缩放片段、录完即丢** | Rust `C`（标记动作不产出任何后期数据） |
| 系统回环声音 | 支持系统音频，与麦克风分开录成 companion sidecar；可在编辑器分别调系统轨/麦克风轨音量与 normalize | 不支持：`systemAudioOn = ref(false)`、`systemAudioSupported = false`，录制页系统声音开关 disabled | Rust `—`（首页“系统回环可用”文案为假） |
| 麦克风 | 开关、设备选择、麦克风电平（`microphoneLevel`）、独立 sidecar 保存（`store-microphone-sidecar`），可与主轨分离 | `dshow` 输入 `audio=<mic>` 在录制时直接混进 MP4 单音轨（AAC 128k）；若 `mic_device` 为空后端自动取 `probe_dshow_devices` 第一个；`list_audio_devices` 能枚举 dshow 麦克风和摄像头但前端无调用 → **无设备选择 UI、无输入电平表**；录后无法把麦克风与系统声拆开（因本来就没录系统声） | Rust 部分 `A`（能录默认/指定参数麦克风）+ `B`（设备枚举无 UI）+ `—`（电平/独立音轨） |
| 摄像头录制与画中画 | 录制时可开 webcam（权限独立管理）；摄像头 sidecar 与主视频分开；编辑器后期叠加位置/裁剪/形状/镜像/阴影（详见 §5） | 录制页摄像头开关 disabled（`cameraSupported=false`），`tray.js` `cameraOn=false`；`cameraPipEnabled`、`cameraPipPosition` 两个开关/位置虽持久化到 localStorage 但没有任何业务读取渲染；编辑器“摄像头”轨永远为空 | Rust `—` + `C`（设置项空转） |
| 录制悬浮控制条 HUD | Electron HUD overlay 窗口，含开始/暂停/继续/停止/丢弃、麦克风/系统声/摄像头/缩放标记等控制（`get-capture-picker-context`、`show-recording-hud`）；支持托盘菜单控制、录制中隐藏控制条于捕获外（`hideHud`） | 原生 Win32 GDI 窗口（逻辑尺寸 400×80 DPI 缩放），`Layout` 只有 **4 个动作按钮**：暂停/继续（`pause`）、打开主窗口（`open_main`）、丢弃（`discard`）、停止（`stop`）；倒计时态支持取消；`WDA_EXCLUDEFROMCAPTURE` 排除采集（可用环境变量 `RECORDLY_NO_EXCLUDE_CAPTURE=1` 关闭便于截图调试） | 双方 `A`（Rust 功能子集明显更小） |
| 系统托盘与菜单栏 | `createTray()`：Linux 默认用托盘；Windows 在用户隐藏 HUD 或需要桌面驻留时启用；macOS 可配置 Dock/菜单栏显示与录制时隐藏；左键激活主入口、右键菜单（win32/darwin）、Linux 双击激活；`Launch at login` | Tauri `tray-icon`：左键切换主窗口显隐，右键菜单“显示/隐藏主窗口、最小化到托盘、开始/停止录制、退出 Recordly”；开始/停止发 `tray://toggle-recording` 让前端状态机执行 | 双方 `A`，但 Rust 托盘录制依赖前端 JS 存活与响应（见下） |
| 关闭窗口与退出保护 | 未保存更改拦截对话框（保存/放弃/取消，`project.unsavedChanges*`）；录制/导出中状态由原生会话与导出控制器管理 | `CloseRequested` 被拦截并 emit `app://close-requested`，前端弹窗选“最小化到托盘”或“退出”；`exit_app` 和进程退出若录制中会先 `session.finish()` 写完 MP4 索引再退出；`stopping` 状态期间轮询仍报 `recording:true`，防止主窗口在收尾完成前弹出被录进视频尾巴 | 双方 `A`（Rust 在未保存工程更改的关闭保护上依赖编辑器页面自身弹窗逻辑） |
| 异常启动重试与恢复 | 原生录制恢复 `recover-native-screen-recording` / `recover-recording-owner`、会话恢复提示 | 启动三级方式重试与 10 秒零字节超时判死（`main.rs:275–483`）；停止 10 秒超时强杀后把残缺分段交给拼接兜底；`crashRecovery` 设置开关没有对应恢复流程代码（若进程直接崩溃，没有 UI 引导恢复未闭合的 MP4 分段） | Rust 启动重试 `A` / 崩溃恢复开关 `C` |

### 3.2 录制参数与设置细节（容易踩坑的地方）

1. **录制页帧率按钮存在会导致启动失败的类型 bug**（A 级代码证据链）：
   - `RecordView.vue:171`：`v-for="f in ['30', '60', '120']"`，`@click="fps = f"` 把 `tray.js` 中初始为数字的 `fps` ref 赋成了**字符串**。
   - 直接后果一：按钮高亮判断 `fps === f` 是严格相等，初始数字 `30` 与字符串 `'30'` 不相等 → **默认进入页面没有任何帧率按钮高亮**。
   - 直接后果二：`tray.js:126` 把 `fps: fps.value` 原样传给 `invoke('start_recording', ...)`，而后端签名是 `fps: u32`（`main.rs` `start_recording`）。Tauri 用 serde 从 JSON 反序列化 `u32` 时通常**拒绝 JSON 字符串**，因此用户在录制页点过 30/60/120 任一按钮后再点开始录制，极可能直接收到参数反序列化错误而录不起来。
   - 补充：刷新/重启应用后 `Number(localStorage.getItem('recordly:fps')) || 30` 又会转回数字，所以问题表现为“点过帧率按钮后本次必现”。
2. **录制画质参数与导出画质参数要分开看**：
   - 录制页 `quality`（`high/standard/...`）在 `ffmpeg_args` 中**真实生效**：映射 `libx264` 的 CRF `18`（高画质）/ `23`（标准）/ `28`（小体积），preset 固定 `veryfast`。
   - 发布/导出页的编码“快速/均衡/画质”三档**不生效**（前端 `startExport` 根本没把 `encoder` 放进传给后端的 `settings`，见 §6.2）。
3. **录制时长与时间轴时基**：`RecordingState` 轮询返回 `elapsed_ms` 来自 `SessionClock`，排除了暂停时长；多段拼接前 `cursor.rs` 对每段轨迹起点做 100ms 回拨补偿 ddagrab 首帧延迟。这属于原生采集器（上游 ScreenCaptureKit 用样本 PTS 队列对齐）与 FFmpeg lavfi 录制在时基精度上的路线差异。
4. **录制源文案不实**：`RecordView.vue` 把录制源描述写为 “Windows Graphics Capture”，但实际实现是 FFmpeg lavfi `ddagrab`（DXGI Desktop Duplication）。这两个 API 在 Windows 上行为不同（例如某些独占全屏/受保护内容的表现、窗口排除能力、鼠标绘制方式）。
5. **鼠标轨迹追踪开关不生效**：`RecordView.vue` 的 `mouseTrackOn` 只是本地 ref，未传给 `start_recording`；后端 `RecordingSession` 永远启动光标采样器。若用户关闭“鼠标轨迹追踪”，导出的光标仍会出现（只要发布面板 `showCursor` 开着）。
6. **系统光标形状 vs 固定皮肤**：原版光标遥测包含 `cursorType`（`src/shared/cursorVisualTypes.ts`），并配合 `get-system-cursor-assets`、`SystemCursorAssets.swift`、大量系统光标 SVG/PNG 资产（I-beam 文本光标、左右/斜向 resize、openhand/closedhand、pointinghand、notallowed 等）以及 `applyDefaultCursorShape` 和 `alwaysUsePointerCursor`（强制使用手型/指针）设置。因此原版在文字输入框上能显示文本光标、拖边缘显示缩放光标。Rust 只记录坐标与左右中键按下边沿，**永远只绘制用户在编辑器里选的那一款固定光标精灵**（例如始终是箭头），不会随鼠标所在控件变成 I 型光标。
7. **鼠标按键类型记录但未使用**：Rust `ClickEvent.button` 记录 `0/1/2`（左/中/右），但点击特效和点击缩放回弹代码（`cursor.rs:512–527` 与 `draw_click_effect_progress`）**不按 `button` 过滤**——右键、中键点击也会触发和左键完全一样的特效。原版有完整的 `perButtonClickEffects`（左/中/右键各自独立的开关、样式、颜色、尺寸、透明度、时长，见 §5.2）。

---

## 4. 编辑器与时间轴对照

### 4.1 时间轴模型与剪辑操作

原版主视频轨采用“**有序连续紧凑序列**”（`docs/timeline-sequence.md` 明确设计规范）：`ClipRegion` 的分隔符没有时长，修剪一侧不会改变另一侧；重排或插入只是选插入索引，不会留下空隙；旧工程中带空隙的历史时间轴在加载时会被归一化为无空隙连续位置。Rust 同样是顺序拼接语义（`concat` 滤镜），但在操作粒度、轨道类型和交互上差距很大。

| 功能点 | GitHub 原版 | 本地 RustRecordly | 差异评级 |
| --- | --- | --- | --- |
| 轨道布局 | 主视频轨（clips）+ 缩放层（zoom）+ 修剪层（trim）+ 变速层（speed）+ 字幕层（caption tracks）+ 标注层 + 音频层（外部 `AudioRegion` + 源分离音轨 `SourceAudioTrack`）；支持折叠/展开时间轴 | 固定 5 条 lane：**缩放、视频1、摄像头（永远空）、音频（永远空）、字幕**（`EditorView.vue:777–795`）；**标注不在时间轴任何 lane 显示** | 原版轨道类型与可视化密度显著更高 |
| 多素材导入与多片段 | Clips 库内搜索、全选/多选、“添加到时间轴”或拖拽入轨；支持 mp4/webm/mov 等解码器支持的视频；导入过程异步 finalize 并可取消（`projectChangedWhileImporting`、`stopImportFailed`）；同一素材可多次放置 | `import_video` 仅允许 `mp4/mkv/webm` 并复制到 `videos/`（重名自动加 `_1`）；`addAssetClip` 如果该 `assetId` 已存在片段，只选中已有片段而不新增（想放第二份必须先 `duplicateClip`） | 原版更直观 |
| 头尾裁剪 Trim | 片段手柄 resize，受源可用素材和最小片段长度约束；另有独立红色 Trim 区域层，按 `T` 或剪刀按钮在时间轴上标记一段“删除区”，红区内内容导出时被扣除并 ripple 收紧后续片段（`trim.deleteRegion`、教程 `tutorial.descriptionP1`） | 只有视频片段左右拖动 trim 手柄改 `trimStart/trimEnd` 源入出点（`trimClip`/`applyTrim`），外加工具栏“裁剪到播放头起点/终点”类操作（以模板绑定为准）；**无时间轴中段“删除某区间并自动合拢前后”的红区 Trim 概念**（用户只能用“分割两次 + 删中间片段”间接实现） | 原版中段删除交互是专为教程剪辑设计的 |
| 按区间变速 Speed | 独立 `SpeedRegion` 层（`S` 添加），档位 `0.25 / 0.5 / 0.75 / 1.25 / 1.5 / 1.75 / 2`（`PlaybackSpeed`），支持区间重叠冲突检测与设备预览不支持提示 | 按**片段**变速（`changeSpeed` 限 `0.25–4`），通过分割片段间接实现区间变速；后端导出把 speed clamp 到 `0.1–16`，若导入外部构造的项目 JSON 可注入超出 UI 范围的值 | 模型粒度不同 |
| 分割 Split | `splitClip`（默认快捷键 `Ctrl+B` / 设置标签显示 `(C)` 与快捷键表存在配置化差异，以自定义快捷键为准），支持按源连续性映射 | `splitClipAt` 按当前播放头在输出时间轴的位置折算源切点 `trimStart + local*speed`（`MIN_SOURCE=0.2` 秒），快捷键 `S`（避免与 `Ctrl+S` 冲突） | 双方 `A`，均按变速比换算切点 |
| 片段移动 / 重排 | 拖拽片段改变插入顺序、源切点保持独立（`sourceStartMs` 不随新时间轴位置推导）；支持框选/多选缩放块 | `editor.js` 有 `moveClip` / `doMove` 函数，但**模板没有任何按钮或拖拽事件调用它**；不能拖动片段改顺序 | Rust `B` |
| 片段合并 Merge | `mergeSelectedClips`：多选连续片段可合并，要求“连续素材且 speed 与 audio 设置匹配”，不满足时按钮禁用并说明原因（`mergeClipsUnavailable`） | **无合并功能** | Rust `—` |
| 复制 / 重复 | `duplicateSelected`（默认 `Ctrl+Shift+D`）及右键菜单复制/粘贴（`clipboard.ts`、16 个快捷键动作含 `copySelected`、`paste`） | 支持 `Ctrl+D` 复制当前选中片段（`duplicateClip`，插在原片段后）；**无剪贴板复制/粘贴机制**（不能复制到另一位置或另一工程） | 原版更完整 |
| 静音与音量 | 片段菜单 `Mute clip`、源音轨独立音量（`Source System` / `Source Mic` / `Source`）与 `normalize`；外部音频 `AudioRegion.volume`；预览有播放音量/静音控制（`playback.muteUnmute`、`playback.volume`） | 片段有 `muted`、`volume`（UI 限 `0–2`，后端导出 clamp `0–4`）；**但预览 `<video>` 标签没有绑定 `:muted` 或 `:volume`**（`EditorView.vue:1384–1386`），所以编辑器里调节音量/静音预览无声效变化，只有导出成片才生效 | Rust `C`（预览与导出不一致） |
| 分离音频 / 外部音乐音效 | `separateClipFromAudio`（把片段音画拆开独立移动/编辑）；支持导入独立音频文件生成 `AudioRegion`（多 `trackIndex` 音轨、`sourceStartMs` 偏移、trim、音量、`loop` 场景），音频波形 peaks 可视化；MCP `edit_audio` 支持音量与淡入淡出（fade 会生成独立 WAV） | **无独立音频轨道编辑**：底部“音频” lane 永远空；只能调内嵌在视频里的单音轨音量/静音。也不能给视频加背景音乐/配音轨 | Rust `—` |
| 拖拽吸附与块编辑 | 拖动/拉伸缩放、标注、字幕、音频块时，距其他块边界、片段切点 **8 屏幕像素内自动吸附**（`docs/timeline-sequence.md`）；拖动保持时长；缩放块可跨片段接缝连续存在 | 缩放和字幕块**只能点击选中，不能拖拽移动或拉伸边缘**，必须去右侧检查器手动输入开始时间和时长数字；只有视频片段有左右 trim 手柄；无吸附逻辑 | 原版明显更好用 |
| 重叠与层级关系 | 缩放、标注、字幕、音频均为独立时间段层，可在时间上重叠共存；`Tab` / `Shift+Tab` 循环选中当前播放头重叠的多个标注（`cycleAnnotationsAtCurrentTime`） | 视频轨片段首尾相接不重叠；缩放和字幕可重叠存储，但**导出重叠缩放会被 `normalize_zooms` 串行推后**，与预览重叠权重逻辑不同；标注重叠只能靠预览点击（且检查器不可达） | 原版确定性强 |
| 多选与右键菜单 | 支持多选块、选择框批量选中缩放、右键菜单及键盘 `Shift+F10` 上下文菜单、`TimelineContextMenu.tsx` | 无多选（只有当前 `selectedClipId` / `selectedOverlayId` 单选模型）；无右键上下文菜单；无框选 | Rust `—` |
| 轨道锁定 / 可见 / 静音按钮 | 各轨道功能由对应层与源音轨设置真实控制 | 轨道左侧画了“可见 / 静音 / 锁定”三个图标按钮（`EditorView.vue:1618–1620`），但**三个按钮都没有绑定 `@click`**；`toggleTrackMute`（813–816）无人调用；`trackVisible`、`trackLocked` 永远是初始值 | Rust `C`（纯装饰按钮） |

### 4.2 撤销/重做与快捷键

| 项 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 撤销/重做覆盖范围 | `editorHistory.ts` + `editorHistoryPersistence.ts`：覆盖时间轴、缩放、标注、字幕、视觉、音频等工程编辑，并支持历史持久化与回滚保护 | `editor.js` 历史栈上限 `MAX_HISTORY = 200`，但**每次快照只保存 `{ clips, selectedClipId }`**（41–46 行）。字幕增删改、标注增删、缩放调整、光标配置、场景背景、发布参数**统统不进撤销栈**；`resetClips` 还会清空历史 |
| 默认可配置快捷键 | `shortcuts.ts` 列出 16 个动作：`addZoom, addTrim, addSpeed, addAnnotation, addKeyframe, deleteSelected, duplicateSelected, copySelected, paste, playPause, cycleForward, cycleBackward, deleteSelectedAlt, panTimeline, zoomTimeline, openExportMenu`（部分代码表还含 `splitClip, trimStart, trimEnd`），配套 `ShortcutsConfigDialog.tsx` 区分 **可自定义（configurable）与固定（fixed）** 快捷键，支持改键与快捷键帮助弹窗 | 固定写死：`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`、`Ctrl+S`、`Space`、`Delete/Backspace`、`S` 分割、`Ctrl+D` 复制、`←/→` 前后跳 1 秒；App 级另有 `Ctrl+B` 切侧边栏、`Ctrl+Shift+R` 开始/停止录制或取消倒计时。无改键界面，且帮助文案存在错误（见 §7.4） |
| “关键帧”的真实含义（防误读） | 快捷键 `F`（`addKeyframe`）在 `useTimelineSelection.ts:51–63` 中实际只是向 `keyframes: { id, time }[]` 数组添加一个**时间轴位置标记点**（用于跳转/吸附/选中删除标记，1ms 内去重），**不是给缩放、透明度或位置参数打动画关键帧**。真正的参数级关键帧动画在 `annotationMotion.ts`（叠加物 `dx/dy/scale/rotation/opacity` 的 2–64 个关键帧）和 MCP `edit_effect` 中定义，见 §5.4 边界说明 | 无任何关键帧或时间轴标记点功能 |

### 4.3 项目保存、工程文件与持久化（Rust 版最严重的可靠性短板之一）

#### 4.3.1 原版项目管理机制

- **工程库与命名项目**：原版把命名项目保存在 Recordly Projects 文件夹下，设置页明确说明 **“Named projects save automatically”（命名项目自动保存）**，`autosaveDescription` 指出回到 Projects 页会自动刷新预览。工程文件为 `.recordly`（JSON），MCP 服务支持 v2 和 v3 格式（最大 32 MiB；`services/recordly-mcp/README.md`），其中 **v3** 用于包含备选字幕轨（alternate captions）、语言元数据、精确片段端点或叠加物运动参数（overlay motion）的工程；同时文档专门警告了**降级回旧版编辑器可能恢复旧快照覆盖 v3 新编辑**的回滚风险（`docs/beta-upgrade.md`）。
- **可靠的文件写入与并发保护**：`electron/ipc/project/` 下有专门的 `atomicSave.ts`（原子保存）、`recentMetadata.ts`、`renameLibraryProject.ts`、`relinkRecording.ts`（媒体路径失效后重新定位）、`trashProjects.ts`（移入系统回收站，支持撤销恢复提示 `restoreVideosFailed`）、`libraryDeletion.ts` 和 `review-project-deletion`。
- **首页项目库（Dashboard / Library）**：i18n `ui.json` / `editing.json` 证实支持项目列表（未保存示例图 `noSavedProjectsYet`）、按创建时间/编辑时间/名称排序（`ui.json` 相关排序键）、按全部时间/近 7 天/近 30 天筛选、批量选择原始录像或项目移入回收站、Shared（已分享链接）管理页、公告轮播（`announcements.ts`）、项目缩略图生成（`projectThumbnail.ts`）与预览缓存刷新。崩溃或中断后重开可恢复上次保存版本（`projectRecovered`：“Recovered the previous saved version”）与未保存更改确认对话框（保存/放弃/继续操作）。

#### 4.3.2 Rust 版的双轨割裂与具体缺陷（均已核对源码）

Rust 目前存在**两套互不自动同步的工程存储**：

1. **localStorage 内的 `customProjects`**（`project.js`）：存项目元数据和 `timeline` 等字段。
2. **磁盘 `.recordly` JSON 文件**：`exportProjectFile` / `importProjectFile`（`EditorView.vue:858–898`）调用后端 `pick_project_save` / `save_project_file` 与 `pick_project_file` / `read_project_file` 读写。

逐项核对后的事实：

- **B 级｜`.recordly` 磁盘文件导入导出没有入口按钮**：`exportProjectFile` 和 `importProjectFile` 两个函数都写好了，但在 `EditorView.vue` 模板里**没有任何按钮调用它们**；`OpenView.vue` 也只列 localStorage 项目与录像，不打开磁盘 `.recordly` 文件。因此这四个已注册的工程文件命令（前端 invoke 次数各为 1，均在无 UI 入口的函数里）**用户从界面根本触发不到**。
- **格式与上游完全不兼容**：Rust 导出格式写死 `{ format: 'recordly-rust', version: 1, ... }`，导入时若 `data.format !== 'recordly-rust'` **直接 throw 拒绝**。上游 `.recordly` 工程打开它不会识别；反之把上游 `.recordly` 喂给 Rust 也会因 `format` 不符而报错。两者只是碰巧用了同一个扩展名（详见 §11）。
- **C 级｜`Ctrl+S` 对录制派生项目“假保存”**：`saveCurrentTimeline`（`project.js:88–100`）只在 `customProjects` 数组里查找 `id === currentProject.id` 的项并覆写其 timeline。可是从录像点击进入编辑器的项目 ID 固定为 `'rec:' + assetId`，它**不在 `customProjects` 里**（只有 `NewProjectDialog` 新建的空项目 `p-...` 才 push 进 `customProjects`）。结果：对最常见的“录完直接剪”的项目按 `Ctrl+S`，循环匹配不到任何项，**时间轴和字幕标注修改没有写入 localStorage 任何地方**，但函数末尾照样把 `timelineDirty` 设为 `false`、界面显示“已保存”。刷新或重新打开后修改丢失。
- **C 级｜自动保存开关是假的**：`SettingsView` 的 `autosave` 开关只写入 localStorage 键 `recordly:toggles`，全工程没有任何定时器或 `watch` 读取它来定时调用 `saveCurrentTimeline`。
- **保存字段不全**：即便对 `p-...` 空项目保存成功，也只存 timeline（及特定路径下的 overlays），**不保存光标配置 `cursorCfg`、场景背景/模糊/圆角/阴影、导出的 `advRes`/`customW`/`customH`/`encoder` 档位**。`saveCurrentTimeline` 同样不调用磁盘文件保存。此外导出成功后 `EditorView.vue` 会**无条件调用 `saveCurrentTimeline` 并把 dirty 清零**（而 `startExport` 本身在 `editor.js:398` 也会把 `timelineDirty.value = false`），形成“导出即视为已保存工程”的错觉。
- **空项目与录像的关联回退**：`openProject`（`project.js:116–122`）在打开 timeline 为空但关联了录像的项目时，会退回装入原始录像片段。也就是说即使一个空项目曾被保存过空时间轴（用户删光了所有片段），下次打开也会自动把原录像塞回来。
- **撤销历史不持久化**：`restoreTimeline` 会调用 `clearHistory()`，重开项目后无法撤销加载前的操作（原版有 `editorHistoryPersistence.ts`）。
- **后端磁盘保存不是严格原子覆盖**：`save_project_file`（`main.rs:1197–1247` 附近）先写 `.tmp` 临时文件，然后**先删除目标文件再 rename** 替换。Windows 上若进程恰好在“删除后、rename 前”崩溃，原工程文件已不存在；且 `.tmp` 清理/并发写冲突保护不如专门的 atomic save 实现（写临时文件本身比直接覆盖好，值得肯定）。扩展名非 `.recordly`/`.json` 时自动补 `.recordly`；保存对话框默认目录为 `videos/Projects`。
- **新建项目对话框字段落地不全**：`NewProjectDialog.vue` 里注释写着“模拟 Rust 侧 create_project 的异步落盘过程”，实际纯由前端 `project.js` 写 localStorage，没有 Rust `create_project` 命令。对话框收集的 `ratio` 画幅比例存进项目对象后，**不影响编辑器预览画幅也不影响导出分辨率**；`mediaRoot` 存了也不是实际媒体存储目录。

---

## 5. 画面效果、光标、缩放、背景、标注与字幕逐项对照

### 5.1 缩放（Zoom / 运镜）

| 维度 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 数据模型 | `ZoomRegion { id, startMs, endMs, depth, focus, focusSpace?: 'source' \| 'viewport', mode?: 'auto' \| 'manual' }` | `{ id, start, end, focusX, focusY, amount }`（秒为单位，`amount` 约束 `1..5`） |
| 缩放倍率档位 | 编辑器可调 zoom depth/amount，并有预设与全局运动配置 | 检查器倍率输入（1–5 倍），焦点 X/Y 坐标可调；`focus` 安全区约束在 `[0.5/amount, 1 - 0.5/amount]`（`cursor.rs` / 前端 `zoomStateAt` 一致） |
| 自动 vs 手动焦点 | `zoom.modeAuto`（Auto：光标接近放大视野边缘时摄影机重新居中跟随）与 `zoom.modeManual`（Manual：固定焦点不动）；有 Auto/Manual 切换按钮 | 只有固定焦点中心（`focus_x`, `focus_y`），放大后相机**不随光标移动重新居中** |
| 运镜曲线与时长 | 独立控制 Zoom In Duration、Zoom In Overlap、Zoom Out Duration、Connected Zoom Gap、Connected Zoom Duration；**5 种缓动曲线**：`recordly`、`glide`、`smooth`、`snappy`、`linear`；还有 Classic Animation 开关与弹簧刚度/阻尼/质量调参（`cameraSpringStiffness/Damping/MassMultiplier`） | 固定 `smoothstep` 淡入淡出，过渡时长写死 `min(0.35, max(0.06, dur/3))`；无独立入/出时长、无重叠过渡比例、无 easing 下拉、无弹簧物理参数 |
| 连接连续缩放（Connect Zooms） | `connectZooms`：把相邻多个缩放区域平滑连接成一段连续相机移动（`connectZoomsDescription`），中间不缩回 1 倍再放大，配合独立的 Between Zooms 时长与曲线设置 | 无连接概念，每段缩放各自从 1 倍淡入、淡回 1 倍 |
| 缩放运动模糊 | `zoomMotionBlur` 开关与强度（`motionBlurFilter.ts` / `zoomBlurFilter.ts`，GIF 导出配置同样接收 `zoomMotionBlur`） | 无（纯 `zoompan` 像素采样裁剪放大，高速移动时无方向性模糊） |
| 预设 | Motion presets：`Focused`（利落，适合演示/日常）与 `Cinematic`（更柔和、直线光标路径、减少短暂悬停偏移）；设置页切换预设会替换缩放时长、光标尺寸、平滑度与点击回弹（`motionPresetScope`） | 无运镜预设 |
| 光标建议自动缩放 | `Suggest Zooms from Cursor`（`timeline.json` 提示）：基于光标轨迹分析驻留点（dwell points）、停顿与点击交互时刻给出建议数量；会检查现有缩放冲突与空间（`zoom.existsOrNoSpace`）、轨迹缺失或无足够运动反馈具体原因（`noTelemetry` / `notEnoughMovement` / `noInteractionMoments`）；新录像可自动应用建议（`autoApplyFreshRecordingZooms` 开关） | 前端 `stores/cursor.js:498–590` 按**点击事件**聚类：映射到输出时间轴后，相邻点击间隔 `≤1.6s` 且（距簇均值距离 `≤0.32` 或距上一点距离 `≤0.18`）合并；每段前导 `PRE=0.35s`、后延 `POST=1.8s`、最短 `MIN_LEN=2.0s`；段间隔 `<0.4s` 且区间重叠或焦点距离 `<0.22` 时再合并。聚类规则明确可预测，但**只依据点击、不分析无点击的鼠标驻留/停顿兴趣点** |
| 自动缩放覆盖风险 | 建议以空位插入为主，有空间/冲突检测（`noAutoZoomSlots`、`dwellPointsOverlap`） | **每次“重新生成”自动缩放都会直接 `zooms.value = ...` 整体替换现有数组**——用户手动调好的缩放段也会被一并清空 |
| 自动缩放初始化持久化 | 工程保存 `zoomRegions`；开关设置跨项目记忆 | `autoZoomInitKeys`（标记“该项目已自动生成过缩放”的集合）只是**内存里的 `Set`**，不持久化到 localStorage 或工程文件，重启后靠 `restoredSavedOverlays` 等标记避免重复；打开项目时有新点击轨迹可能触发自动生成 |
| 录制时标记缩放 | `Ctrl+Alt+Z` 直接写入带时间戳的缩放建议标记 | 录制页“标记”只进前端内存 `marks` 数组，不落盘、不参与缩放生成（见 §3.1） |
| 预览/导出缩放计算一致性 | 预览（Pixi 场景相机模型）与导出共用 `modernFrameGeometry` / 运动模型配置，按目标帧率/时间映射 | 核心 smoothstep 公式同源（`cursor.rs` `zoompan_filter` 与前端 `zoomStateAt`），但有**三处不一致**：① 预览硬编码传 `fps=30` 计算 ramp，导出按发布面板 `fps`（24/30/60）计算帧号 `on`；② 重叠区间预览取“权重最大者”，导出先调 `normalize_zooms` 把后一段 `start` 推到前一段 `end`（剩余 `≤0.05s` 直接丢弃后段）再串行 `zoompan`；③ FFmpeg `zoompan` 像素窗口插值采样与浏览器 CSS `transform: scale()` GPU 插值在边缘亚像素上不可能做到像素级 100% 一致 |

### 5.2 光标外观、平滑、点击特效与点击回弹

| 维度 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 光标轨迹来源 | 原生光标监控（macOS Accessibility / 原生 helper；Windows 原生 monitor 与钩子；Linux Wayland `portal-cursor`）+ `uiohook-napi`，带 `cursorType`（当前系统光标形状类型） | Rust 线程 16ms 周期调用 Win32 `GetCursorPos` + `GetAsyncKeyState`（左/右/中键边沿），Per-Monitor V2 DPI 感知，坐标归一化到 `0..1`，按 `SessionClock` 映射各分段输出时间 |
| 轨迹跟随与平滑 | 弹簧物理模型（`Cursor Spring Stiffness`、`Damping`、`Mass` 可调）+ Cursor Smoothing + Cursor Sway（摆动）+ Cursor Motion Blur（光标运动模糊） | 零相位偏移的对称三角核加权平均：`win = 0.04 + (sway/100)*0.2` 秒（`cursor.rs:484`），`sway` 在 UI 里叫“平滑/摆动”；无弹簧刚度/阻尼/质量参数、无光标运动模糊 |
| 光标皮肤数量与样式 | 设置项列出 **11 个样式 key**：`macos`、`tahoe`、`tahoe-inverted`、`windows11`、`dot`（Touch）、`figma`（Minimal）、`lavender`、`parched`、`chooper`、`amongus`、`turtle`；资产目录另有 `bold-outline`、`community`、`custom`、`golden-gate`、`pixel-glove` 等；且默认能按 `cursorType` 切换真实系统光标形状（I-beam、resize 箭头等），或开 `alwaysUsePointerCursor` 强制统一指针 | 前端 Canvas 在 128×128 画布预绘制 **8 种固定 RGBA 精灵**：0 经典箭头、1 深色阴影、2 空心描边、3 圆点、4 纯白柔光、5 加粗高亮、6 手掌、7 食指手型；`defaultOnly` 开关强制只用 index 0。**不随系统光标形状变化** |
| 光标大小与缩放联动 | `cursorSize` 滑块；`Keep cursor size constant`（`cursorZoomScaling` 0–100% 连续比例）：100% 时光标在屏幕上恒定大小、不随画面缩放放大，0% 时完全跟着被放大的视频一起变大 | `size`（默认 35）。导出时光标屏幕尺寸固定为 `side = (8 + size*0.7) * (H/1080)`（`cursor.rs` 注释与实现），即**只相当于原版的“恒定屏幕大小（100%）”单档策略**，画面放大时光标本身不放大、位置随缩放视口映射，没有 `cursorZoomScaling` 中间比例可调 |
| 点击特效样式 | **7 种风格化选项**：`none`（关）、`ripple`（圆点扩散成细环淡出）、`ink`（墨点飞溅成液滴）、`water-ripple`（水波纹扩散并**真实弯曲折射背景画面**，有 `distortion` 参数）、`spotlight`（柔和光晕闪烁）、`burst`（放射短线迸发）、`echo`（双柔和圆环扩散） | 数字 `kind` 0–6 共 **7 种绘制模式**：0 无、1 圆点、2 圆环、3 三层错相涟漪、4 聚光灯光晕+细环、5 8 条放射线、6 双环。全部是 CPU 画在独立光标轨道上的纯叠加图形，**不具备 `water-ripple` 的画面折射扭曲能力** |
| 点击特效参数 | 颜色（`effectColor`）、大小（`effectSize`）、不透明度、持续时间、扭曲度（`distortion`）；**左 / 中 / 右键各自独立的 per-button 特效配置**（`perButtonClickEffects`，不开高级模式时右键/中键也有独立默认行为） | 全局统一一套 `effectColor`、`effectSize`（默认 30）、`effectOpacity`（默认 90，后端绘制时再乘 `0.85`）、`effectDuration`（默认 35 → 映射时长 `0.15 + d/100*1.85` 秒）；不按鼠标键位区分 |
| 点击缩放（Scale on click / 光标回弹） | `clickBounce`（开关）+ `clickBounceStrength`（缩放强度）+ `clickBounceDuration`（`Bounce Speed`），作用对象是**光标自身大小的缩放** | `clickZoom` / `clickPlay` 开关 + `clickZoomStrength`（默认 30 → 最大收缩 `strength/100 * 0.45`，即最多缩到 0.55 倍）+ `bounceSpeed`（默认 35 → 时长 `0.18 + (1-b/100)*0.35` 秒），包络 `(1-u)^2 * cos(dt*26)` 余弦衰减（`cursor.rs:512–526`），作用于光标精灵的 `CursorPose.scale`（**也是缩放光标本身，不是画面 zoom**，特此更正旧文档可能的误读） |
| 闲置隐藏（Idle Hide） | `cursorIdleHide` 开关 + **4 个独立参数**：Fade delay（淡出没延迟）、Idle detection（判定闲置时长）、Fade duration（淡出时长）、Movement tolerance（移动容差阈值） | `idleHide` 布尔开关；后端固定：位置变化阈值 `0.004`，静止超过 **3.0 秒**后用 **0.3 秒**淡出；轨迹首尾有效窗口为 `first.t - 0.3` 到 `last.t + 0.5`；移动或点击立即恢复显示 |
| 光标开关与降级容错 | `showCursor`、`loopCursor`（循环片段时光标回放）；导出若光标图片加载失败不会让整个导出崩溃，而是按 `exportStatus.cursorOmitted`（全部省略）或 `cursorSubstituted`（部分替换）给出明确警告提示 | 发布/光标面板 `showCursor` 控制绘制（但若 `showCursor=false` 且点击特效开着，轨道仍会生成用于画点击图形，`cursor.rs:903`）；无轨迹 sidecar 时静默不画光标，导出过程也不向用户提示“本片段没有鼠标轨迹” |
| 导出实现成本 | 在统一场景渲染管线中按帧绘制光标与特效，支持 GPU 纹理/原生合成路径 | `render_cursor_track`（`cursor.rs:883–1115`）在 Rust CPU 端为**每一帧**分配并填充一张全分辨率（如 3840×2160）的 32-bit ARGB 像素缓冲，经管道以 `rawvideo` 喂给 FFmpeg 编码为 `qtrle`（QuickTime Animation RLE）`.mov` 临时透明视频，再用 `overlay=0:0:format=auto` 叠到主片上。绘制位置/插值精确可控、带 alpha，但**中间视频文件体积大、CPU 逐像素生成慢**，且前置阶段占用导出总进度条的 0%–8%（`main.rs:2373`），长片在进度条走到 8% 之前会长时间停留在准备阶段 |

### 5.3 场景、背景、壁纸、画幅、裁剪、留白、阴影与圆角

#### 5.3.1 背景与壁纸

| 维度 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 背景类型 | Image（图片壁纸）、Color（纯色）、Gradient（渐变）、Video（视频壁纸）/ Web（在线搜索）等 Tab（`settings.json` `background.image/color/gradient/video/web`） | 面板有图片、颜色、视频分类，但实现见下 |
| 内置壁纸与自定义渐变 | 内置壁纸库（`wallpapers.ts`、缩略图清单 `wallpaper-thumbnails.json`）+ **收藏夹（Saved / favoriteWallpaper）** + **自定义多色渐变编辑器**（可增删多个色标、调角度 `angle`、保存自定义渐变并命名/删除，`customGradients.ts`） | `sceneImages` 20 个固定 CSS 渐变预设（选择它们不会生成导出图片）；`sceneColors` 12 个纯色 + HSV/Hex 取色器 + 自定义渐变仅支持“输入一个 Hex 颜色，自动配一个 `shade(hex,-45)` 暗色生成 `135deg` 线性渐变”（双色固定公式，不支持多色标和自由角度） |
| 自定义图片上传 | 已核实 `src/lib/wallpaperUpload.ts`：`IMAGE_TYPES` 精确支持 `jpg/jpeg/jfif/png/apng/webp/avif/gif/svg/bmp/ico/heic/heif`（HEIC/HEIF 自动调用 `heic2any` 转 PNG），视频支持 `mp4/webm/mov/m4v/mkv/avi`；界面上传的文件扩展名白名单 `WALLPAPER_UPLOAD_ACCEPT` 与该表一致（另有早期 `uploadError` 文案只提 JPG，属旧文案未同步）。上传后作为真实壁纸持久化与导出 | 自定义上传图片会写入 `bgImage` 并作为 `background_image` 传给后端真实烧录（后端 `scale=increase,crop` 铺满画布，`-loop 1 -i` 静态图循环）；**但直接点击 20 个内置渐变/预设卡片不会写 `bgImage`** |
| 视频壁纸 | 真实视频壁纸导入（`import-wallpaper-video`），预览和导出均播放动态视频背景（`modernFrameBackgroundPlayback.ts`、`legacyFrameBackgroundMedia.ts`），支持背景模糊（`backgroundBlur`） | **C 级假视频背景**：`sceneVideos` 6 个“视频背景”预设的 `css` 字段**全部是静态 `linear-gradient`**；用户上传视频文件时（`EditorView.vue:664` 附近）也只是新建一个带静态渐变 `css` 的背景项——**预览中看不到动态视频，导出更不可能有视频背景** |
| 在线壁纸与版权署名 | Unsplash 搜索（`search-unsplash-wallpapers`、建议搜索词、限流/空结果/未配置专属文案、收藏保存本地副本 `save-unsplash-wallpaper-copy`、Unsplash 摄影师与来源署名及一键复制 credit）；另有 Wikimedia Commons 壁纸（`commonsWallpapers.ts`、`CommonsWallpaperCredit.tsx`）和获取当前桌面壁纸（`get-desktop-wallpaper`）。Unsplash 搜索要求登录且 Beta 提示不保证不间断服务 | 无 |
| 壁纸玻璃质感（Glass） | `WallpaperGlassFilter.tsx` / `WallpaperGlassGrid.tsx` / `glassRim.ts` 提供壁纸毛玻璃/玻璃拟态效果选项 | 无（只有一个语义错位的 `blur` 参数，见下） |
| 背景模糊（Blur） | `effects.backgroundBlur` 模糊的是**壁纸或视频背景**（使背景虚化、突出前景录屏内容），在预览和导出中均对背景图层生效（`backgroundBlur.ts`） | **C 级逻辑错误**：`main.rs:2303–2309` 只在**纯色 `color` 底板**分支上跑 `boxblur`（纯色图模糊后还是同一块纯色，视觉上零效果）；当存在 `background_image` 图片背景时走 `if let Some(idx)` 第一分支，**`blur` 参数完全被忽略** |

#### 5.3.2 画幅、裁剪、留白、阴影、圆角

| 维度 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 输出画幅比例 | `src/utils/aspectRatioUtils.ts` 精确枚举：`native`（原始）、`16:9`（Widescreen）、`9:16`（Vertical/Tall 竖屏）、`1:1`（Square，社媒方形贴）、`4:3`（Classic）、`4:5`（Portrait，Instagram Feed 竖图比例）、`16:10`（Desktop）、`10:16`，外加自定义 `W:H` 比例（支持 `1:20` 到 `20:1`，`crop.ratioHint`）；`calculateMp4ExportDimensions` 把目标尺寸规范为偶数并在边界内拟合比例 | 新建项目对话框的 `ratio` 不影响导出；导出尺寸固定三档走 16:9（HD 1280×720、FHD 1920×1080、QHD 2560×1440、4K 3840×2160），`original` 取第一段素材像素宽高，`custom` 手填宽高。竖屏输出只能靠手填自定义宽高，内层画面 `force_original_aspect_ratio=decrease` 加黑/透明边垫进画布 |
| 视频画面裁剪（Crop） | 专门 Crop Editor：拖动四边（top/bottom/left/right）与四角（`cropn`…`cropnw` 八个手柄）裁剪画面，可锁定比例/自由比例/输入精确像素宽高，预览所见即所得；`cropRegion` 参与缩放坐标空间（`focusSpace: 'viewport'`）与遮罩对齐 | **C 级错误绑定**：前端 `sceneBackdropStyle` 的 `crop` 是用 CSS `clipPath: inset(...)` 裁剪 **`.scene-backdrop` 背景层**（`EditorView.vue:1379`），而不是裁剪 `.scene-screen` 录屏画面层；后端导出滤镜链里**没有任何 `crop` 处理 `crop` 参数**（只用于把背景图铺满画布）。用户调“裁剪”控件看到的效果在导出里完全不存在 |
| 四边留白（Padding） | 支持 **Linked (Uniform)** 统一留白与 **Unlinked (Asymmetrical)** 不对称留白切换，可独立输入 Top / Right / Bottom / Left 四边数值（`paddingLinked` / `paddingUnlinked`） | UI 有 `sideMargins` 四边参数与 `scenePadding*6` 滑块，但传给后端的只有一个统一值 `padding`（`editor.js:382`），四边独立留白丢失；后端把 `pad_x = padding` 并强制按 `pad_y = pad_x * h / w` 等比换算上下边，保证内框仍是原比例（这点数学上自洽，但不支持上下左右不同留白） |
| 阴影（Shadow） | `showShadow`、`shadowIntensity`（默认 `0.5`）连续强度可调，按背景板尺寸与圆角渲染真实阴影轮廓（`shadowProfile.ts`、`videoShadowRaster.ts`、`modernFrameShadows.ts`） | `sceneShadow > 0` 转成布尔 `shadow`；后端固定 `colorchannelmixer=aa=0.45, gblur=sigma=14` 模糊，固定偏移 `+10, +14` 像素（`main.rs:2312–2322`）。前端虽传了 `shadow_depth`（值为 14），但 `ExportSettings.shadow_depth` 字段（`main.rs:2057`）**在函数体内从未被读取**，调深度滑块不改变阴影扩散半径 |
| 圆角（Corner radius / Roundness） | 支持圆角滑块，预览和导出的帧合成/遮罩均按圆角半径裁切（`borderRadius` / `roundness`） | **真实有效**：后端 `corner_radius > 0` 时用 `color` + `geq` 计算四个圆角的欧氏距离生成 alpha 蒙版，再 `alphamerge` 合并前景 alpha（`main.rs:2265–2281`），最后叠到底板上。前端把 `sceneRadius*2` 作为像素半径传入（注：半径按输出像素固定，随分辨率放大不会自动同比放大） |

### 5.4 标注（Annotation）与隐私遮挡 / Redact

| 维度 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 标注工具类型 | 4 种：`text`（文本）、`image`（图片）、`figure`（界面标签叫 `annotations.arrow` 箭头）、`blur`（遮罩） | 模型与按钮有 `text` / `arrow` / `blur` / `image` 4 种；工具栏可点击添加默认文字、默认箭头、默认遮挡 |
| 标注 UI 可达性 | 左侧/工具面板 `AnnotationSettingsPanel.tsx` 完整可用：选类型、改文本内容、字体样式、字号、粗体/斜体/下划线、左中右对齐、文字颜色、背景色（可选 None）、图片上传与替换、箭头方向/线宽/颜色、模糊强度/像素大小/遮罩样式/圆角；提示“将播放头移到标注重叠区间选中该项”及 Tab 循环选择 | **B 级严重断链——标注检查器永远打不开**：`showInspector` 计算属性（`EditorView.vue:303–306`）只认 `caption`、`zoom` 或 `selectedClipInfo`（要求 `selectedClipId` 非空），而 `selectOverlay` 选中标注时会先把 `selectedClipId` 置 `null`；同时 `watch(leftTab)`（308 行）切到 `annotation` 会直接把 `inspectorVisible` 设为 `false`。因此模板 1528–1554 行那一整块写好的标注属性面板（文字、颜色、字号、透明度、位置 X/Y、宽高、时长、图片上传 `<input>`）**从界面永远无法显示**。用户只能插入默认样式项，不能改字、换色、选图、调模糊强度或精确改时间位置 |
| 文字标注样式 | 字体样式丰富：内置字体目录（`dm-sans`、`inter`、`open-runde`、`tiktok-sans`）+ `Classic / Editor / Strong / Typewriter / Deco / Simple / Modern / Clean` 8 种预设 `fontStyles` + Google/自定义字体 URL 导入（`AddCustomFontDialog.tsx`，带名称/URL 校验、超时/加载失败提示，`customFonts.ts`）；支持 Bold、Italic、Underline、左中右对齐、字色、背景色与背景透明清除 | `drawAnnotation` 写死 `700 ...px "Microsoft YaHei", Arial`、黑色粗描边（`lineWidth = fontSize*0.16`）+ 填充 `ann.color`（默认 `#ffd54a` 黄色），居中显示；不支持斜体/下划线/背景框/字重切换，检查器不可达导致文字内容也只能保持默认值 |
| 箭头标注 | **8 个方向**：`up, down, left, right, up-right, up-left, down-right, down-left`（i18n 八种方向标签齐全）；`strokeWidth` 线宽像素可调、`arrowColor` 颜色可调 | **4 个方向**：`left / up / down / default(right)`（斜向角度参数无分支，传斜向值也会落到水平向右 `default`）；线宽写死 `8`、箭头头部尺寸写死 `20`、长度取 `Math.max(w, 90)`（`overlays.js:231–257`） |
| 图片标注 | 支持 JPG、PNG、GIF、WebP 上传，导入后可在预览里拖动/缩放位置；导出正常渲染 | ① 上传图片的 `<input>` 位于不可达的标注检查器内 → UI 无法给标注选图；② `renderPreview` 调用 `drawAnnotation(..., null)` 把图片元素写死传 `null`（`overlays.js:266`）→ **图片标注在预览里永远不显示**；③ 但导出函数 `prepareOverlays`（285–302 行）却专门预加载了 `ann.imagePath` 到 `imgCache` 并把 `imageEl` 传进 `drawAnnotation` → **若项目数据里本来就有 `imagePath`（例如手工改 localStorage 或导入 JSON），导出的成片里会出现图片，而编辑器预览里看不见**。这是比“两边都不显示”更危险的反向不一致 |
| 模糊/遮挡标注（防泄密核心） | 真实像素处理：`BlurMode` 支持 `blur`（高斯模糊，`blurStrength` 可调）与 `pixelate`（马赛克，`pixelSize` 可调），另有纯色审查遮挡选项（`annotations.solidColor` “Solid Color (Censorship)”）与 `borderRadius` 圆角；由渲染器和导出器在帧像素层面执行（`videoBlurFilters.ts`、`sourceRedaction.ts`） | **C 级 / 高隐私风险降级实现**：`drawAnnotation` 对 `blur` 类型只画一个固定颜色 `rgba(120,130,145,0.72)` 的圆角矩形加一圈 35% 透明白描边（`overlays.js:205–212`，代码注释自承“降级实现：半透明遮罩…精确模糊需 backend boxblur 区域合成”）。它**完全忽略 `blurStrength` 和 `maskStyle`**，不做任何像素模糊或像素化，也不传后端 `blur_region`（`OverlayItem.blur_region` 字段存在但前端不传、`run_export_inner` 也不用）。因为是 `0.72` 透明度色块直接叠在原画面上，**底下文字和数字轮廓仍有约 28% 亮度透出，导出成片同样如此，绝对不能当作安全打码使用** |
| 遮罩跟踪与裁剪对齐 | 数据模型含 `maskTrack` / `maskGroup`（`annotations/tracking.ts`、`MaskPicker.tsx`），支持跟踪运动目标（如移动的人脸），并提供取消跟踪 IPC `cancel-mask-tracking`；裁剪画面时遮罩相对源内容保持对齐（README 108 行明确说明），新露出区域需重新扫描 | 无运动跟踪，遮罩只是固定画布坐标 `(ann.x, ann.y, ann.w, ann.h)` 的矩形，且叠加在最终缩放画面之上、以全输出画布像素定位（`overlay=0:0`），画面平移缩放时遮罩不会跟随画面内目标移动 |
| Redact 自动敏感信息检测 | **macOS 平台专属功能**（`VisionMasks.swift` + Apple Vision）：本机扫描**邮箱地址、电话号码、人脸、文字**（`scan-mask-regions` IPC、`AutoMask.tsx`、`detection.ts`）；界面明确声明“Accuracy is not 100%”要求导出前人工全片复查；扫描/审阅结果可一键接受或逐个清除（`maskPicker.clear`、`deleteMask`、`clearAllMasks`）。**许可门槛**：README 明确在 macOS 上审阅与添加 Redact 遮罩需 **Desktop license 或 Cloud 订阅**（Rust 无对应商业门控也没有该功能）。注意：Windows/Linux 上仍可使用普通手动 blur 标注工具，但本机自动扫描 Redact 是 macOS 特有 | 无（既无 OCR/视觉检测，也无自动打码建议） |
| 叠加动画与关键帧运动 | ① 常规预设动画：标注/文字有 `annotationMotion.ts` 数据模型和渲染实现，`AutoCaptionAnimation` / 叠加动画支持 `none / fade / rise / pop`；② 参数级 `AnnotationMotion` 关键帧：2–64 个关键帧（首个 `atMs=0`，严格递增），每帧可设 `dx/dy`（±200%）、`scale`（0.01–8）、`rotation`（±1440°）、`opacity`（0–1），缓动 `linear / smooth / easeOut`；可锚定 `overlay`（相对叠加框）或 **`cursor`（跟随录制鼠标轨迹移动）**，触发方式 `start`（进入区间触发）或 `press`（每次点击重播，播放间隙隐藏，支持 `offsetMs` 与 `playbackRate`）。**边界核实**：当前普通标注设置面板 `AnnotationSettingsPanel.tsx` 中未发现编辑这组 motion 关键帧的可视化表单，参数 motion 主要由工程 JSON 和 MCP `edit_effect` 工具（`effects.mjs`）写入；另外 MCP `edit_effect` 还支持用 `ellipse / rectangle / polygon / line` 四种图元（最多 32 层）组合绘制自定义动态矢量图形（motion 关键帧随时间插值，导出光栅化为图层） | 模型无 `motion` 字段；预览绘制有固定动效：所有标注固定 0.2s 线性淡入淡出（`overlays.js:200`）；导出时每个标注只在 `(start+end)/2` 渲染**一张静态 PNG**，然后 `overlay=...:enable='between(t,start,end)'` 硬切显示隐藏——**0.2s 淡入淡出在中点采样时 alpha=1，导出成片从头到尾完全不透明硬切，预览里的淡入淡出 100% 丢失** |

### 5.5 字幕、语音识别与字幕文件导入导出

| 维度 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 本地语音识别（ASR）自动生成字幕 | **核心差异化能力**。支持 3 种本地模型方案（`settings.captions.modelLanguages` 与 `generate.ts` / `parakeet.ts`）：① **Whisper base**（多语，标称 99 种语言）；② **Whisper small**（多语 99 种，英文文案显示下载 small 模型）；③ **Parakeet v3**（下载 **670 MB**，支持 **25 种欧洲语言**，明确提示**不支持中文、日语、韩语**，提供词级时间戳 `TDT` 解码）。也可使用**自定义 Whisper 可执行文件**与**自定义模型路径**（`captions.useCustomModel`、`open-whisper-executable-picker`、`open-whisper-model-picker`；构建时打包 `whisper-cli` runtime，`generate.ts` 在 Windows/macOS/PATH 查找二进制）。所有转写**在本机运行不上传录音**（`captions.localProcessing`） | **完全未实现**（无 whisper/parakeet/sherpa 等任何依赖或命令），只能手动逐条打字或导入字幕文件 |
| 转写音频来源与语言 | 从主音轨 + 伴侣音轨（麦克风 sidecar、系统音频 sidecar、链接的摄像头录音）抽取 16kHz PCM 并按时间对齐合并（`mergeCaptionSources.ts`、`audioCandidates.ts`），带静音区间检测辅助切句（`silence.ts`）。语言可选 `Auto Detect` 或 `en/es/fr/de/it/pt/zh/ja/ko` 等（`captionLanguage*`），模型自身支持多语（99 种） | 无 ASR，不涉及语言识别 |
| 词级时间戳与样式模板 | 支持 `wordTiming` 词级时间戳；`AutoCaptionStyle` 有多种预设风格（源码联合类型含 `classic, tiktok, ... beatSync, punch` 等，界面文案显示 `Classic` 及“See more styles”），支持 `inactiveTextColor` 非当前词颜色（卡拉 OK / 逐词高亮效果） | 无词级高亮，一条字幕整体同时显示 |
| 字幕轨道与时间线编辑 | 独立字幕轨道与 `captionTracks.ts`；`timelineQuickAdd`（鼠标悬停时间轴字幕轨出现“幽灵块”，单击快速添加）；单条字幕可编辑文本、开始时间 `start`、结束时间 `end`、**Split 拆分单条字幕**、**Merge 合并相邻字幕**、删除（`captions.editor.*`）；对比度检查辅助（`captionContrast.ts`） | 固定一条“字幕” lane；支持新增字幕、在下方/后面插入（`addCaptionAfter`）、删除、改文本、数字输入入点与时长；**字幕块不能拖拽移动或拉伸**；无字幕 split/merge 按钮（只能手动改两条时间） |
| 字幕样式参数与绘制落实 | 样式项：`fontFamily`（含自定义字体加载 `useCaptionFont.ts`）、`fontSize`、`maxRows`（行数）、`bottomOffset`、`horizontalPosition`（水平位置）、`verticalPosition`（垂直位置）、`maxWidth`（最大宽度）、`boxRadius`（背景框圆角）、`backgroundOpacity`、`textColor`、动画 `none / fade / rise / pop`。参数在 Pixi/Canvas 渲染器和导出渲染器中完整使用 | 检查器 UI 显示并可写入 `cap.style` 的参数有：字体下拉 5 项（`font`）、字号（8–120）、文字颜色、对齐方式 3 项（`align`）、行数 1–6（`lines`）、位置 X/Y（`posX/posY` 0–100）、背景色/背景不透明度、动画 `none/fade/rise/pop`、`bottom` 等。**但 `drawCaption` 实际绘制时**（`overlays.js:131–187`）：<br>• 字体写死 `600 ...px "Microsoft YaHei", Arial, sans-serif` → **忽略 `style.font`**<br>• 对齐写死 `ctx.textAlign='center'`、水平中心写死 `cx = W/2` → **忽略 `style.align`、`posX`**<br>• 垂直位置只用 `H - H*(s.bottom ?? 0.12)` → **忽略 `posY`**<br>• 折行按字符贪心累加（英文单词会在单词中间按字母折断），**忽略 `style.lines` 最大行数限制**<br>• 背景圆角框宽度固定写死为整行最大宽 `maxW`（默认 86% 画幅宽，`roundRect(cx - maxW/2, ..., maxW, ...)`）→ **哪怕只有 2 个字，底色条也是 86% 屏幕宽的长条**，而不是紧贴文字宽度 |
| 字幕动画（预览 vs 导出） | `fade` / `rise` / `pop` 在预览与导出逐帧渲染器中均按当前帧时间真实计算透明度与位移/缩放，成片保留动画 | 预览中 `drawCaption` 确实实现了 fade（0.35s alpha）、rise（上移 + 0.3s alpha）、pop（0.85→1 缩放 + alpha）；**但导出 `prepareOverlays` 只在 `(start+end)/2` 画一张 PNG**（`overlays.js:301`），中点时刻 alpha=1、位移=0、缩放=1，因此**导出成片里四种动画全部变成静态画面** |
| SRT / VTT 导出 | 发布/导出菜单有专门的 **“Export captions file / 导出字幕文件”** 选项（`export.captionSidecar.title`），勾选后把字幕保存为**视频同目录、同名的 `.srt` 和 `.vtt` sidecar 文件**（`electron/ipc/register/exportCaptionSidecars.ts` 用 `serializeSrt` / `serializeVtt` 原生 `fs.writeFile` 写入），无需浏览器下载目录 | 支持导出 SRT / VTT，但实现方式是前端拼文本生成 `Blob` 后创建 `<a download>` 触发点击下载（走 WebView2 浏览器下载行为/默认下载目录，文件名与时间戳依赖浏览器处理），不是原生保存对话框，也没有“随成片自动放到视频旁”的选项 |
| SRT / VTT / TXT 导入 | **未发现面向用户的外部字幕文件导入界面**；内置 `parseSrtCues` 只用于读取 Whisper CLI 生成的 `.srt` 转写结果 | **支持**：前端解析 SRT / VTT / TXT 文本（兼容 `HH:MM:SS` 或 `MM:SS` 时间戳，小数分隔符支持逗号 `,` 或点 `.`）批量生成字幕条目，是 Rust 版少数比原版界面多出的实用入口 |
| 多语言字幕轨与翻译 | `.recordly` v3 工程支持 `alternate captions`（备选语言字幕轨）和 `language metadata`；MCP 提供 `switch_caption_track`（在 `original` 与各语言标签间切换）与 `translate_captions`（把原字幕 cue ID 发给外部 AI Agent 翻译，再按 cue ID 回填为新语言轨） | 只存在单一 `captions` 数组，无多语言轨或翻译接口 |

---

## 6. 导出、编码与预览一致性对照

### 6.1 导出格式与参数矩阵

| 参数项 | GitHub 原版 | 本地 RustRecordly | 状态说明 |
| --- | --- | --- | --- |
| 视频封装格式 | 主发布面板提供 **MP4 Video** 与 **GIF Animation** 两种格式（`ExportFormat = "mp4" \| "gif"`） | 同样提供 MP4 与 GIF | 格式种类表面相同，编码与参数深度不同 |
| 音频单独导出 | 主界面以视频为主；MCP `export_audio` 可导出混音 **WAV 或 M4A**，可按 `trackId` 或 `trackIndex` 单独导出某条音轨，也可从已完成 MP4 的 `exportId` 提取音频 | 不支持纯音频导出 | — |
| MP4 分辨率档位 | 设置项标签显示 `low = FHD`、`medium = QHD`、`high = 4K`、`original = Original`（`ExportQuality` 类型另有 `hd/source/custom` 兼容值），基于画幅比例与源尺寸拟合计算偶数宽高 | HD `1280×720`、FHD `1920×1080`（默认）、QHD `2560×1440`（需展开“高级”）、`4K 3840×2160`（需展开“高级”）、原始尺寸（取第一段素材宽高）、自定义宽高 | 双方都有多档分辨率，Rust 固定 16:9 预设 |
| MP4 自定义分辨率限制 | 宽高**绑定画布宽高比联动**，必须填 **2 到 8192 之间的偶数**，非法输入给出专属错误提示（`export.customResolutionHint` / `invalidCustomResolution`） | 前端只 `Math.max(2, ...)` 取整，不强制偶数、上限也不限 8192；后端 `w/h` 只做 `max(320)/max(240)`，前景内部用 `even()` 取偶，但最终底板用用户传入的奇数 `w×h` 生成且输出 `yuv420p` —— 奇数宽高或超 8192 尺寸可能导致编码失败或比例异常 | Rust 输入校验不严 |
| MP4 帧率 | `24 / 30 / 60`（`MP4_FRAME_RATES`） | UI 提供 `24 / 30 / 60`，后端 `fps.clamp(1, 120)` | 基本一致 |
| 编码档位（Encoding Mode） | **真实生效**：`ExportEncodingMode = "fast" \| "balanced" \| "quality"`，在 `exportTuning.ts` 中实际改变编码延迟偏好、比特率预算与质量参数（多处根据 `encodingMode === 'quality'` 调整参数） | UI 有“快速 / 均衡 / 画质”按钮，只修改前端 `encoder` ref 用于摘要文字展示；`startExport` 传给后端的 `settings` **不包含 `encoder`**，`ExportSettings` 结构体也没有该字段；后端**写死 `libx264 -preset veryfast -crf 20`** | Rust **C 级无效 UI** |
| 码率 / CRF / 编码器选择 | `ExportConfig` 含 `bitrate`、`codec`、`backendPreference`（`auto/webcodecs/breeze`）等，由导出引擎按画质、分辨率和编码档位计算 | 无码率选项、无 CRF 选项、无编码器选项，永远 `libx264 veryfast crf20`（录制页 CRF 18/23/28 只影响录出来的源素材，不影响导出重编码质量） | Rust 不可调 |
| GPU / 硬件加速导出 | **完整多路径体系**：macOS Metal 原生导出（`MetalVideoExport.swift`、`nativeMetalExport`）；Windows 原生 GPU 导出模块（D3D11 / Media Foundation / NVENC，`windowsGpuSummary` 详细记录 `nvencOutputBytes`、GPU 解码表面、GPU 光标/缩放/Webcam overlay 合成等指标）；NVIDIA CUDA 合成器（`nvidia-cuda-compositor` crate/二进制、`experimentalNvidiaCudaExport` 设置项，CUDA 失败时提示 `exportStatus.nvidiaCudaFallback` 并自动换路）；WebCodecs 编码（`backendPreference: 'webcodecs'`）与 FFmpeg 编码兜底 | **完全没有**。录制阶段用 `d3d11va` 只是为了 `ddagrab` 抓屏兼容但立刻 `hwdownload` 回内存；导出阶段是纯 CPU 滤镜（`scale lanczos`、`zoompan`、`geq`、`gblur`）+ CPU x264 编码 | 原版大幅领先 |
| 多路由自动回退与健康记忆 | 明确枚举回退原因 `ExportFallback`（`webgl-renderer`、`rawvideo-native`、`webcodecs-encoder`、`software-video-decode`、`cpu-frame-capture`）与候选路线 `native-stream`、`native-static-layout`（静态布局可走更快专用通道，`nativeStaticLayoutSkipReason` 解释为何跳过）、`webcodecs`、`media-source`、`renderer`；`exportRouteProbes.ts` / `exportRouteHealth.ts` 探测可用性并在失败后记住下次直接走稳定路线（大量 `*.fallback.test.ts`、`*.recovery.test.ts` 测试覆盖）。当前 HEAD 最新合并 PR 正是 `#1499 fix/export-memory-1427`（导出内存修复） | 只有一条路线：拼一条超长 `filter_complex` 交给单个 `ffmpeg.exe` 子进程执行；失败返回 FFmpeg stderr 最后 1600 字符错误文本，不会换后端或降规格重试 | 原版工程鲁棒性高出一个世代 |
| 导出文件大小预估 | 有专门的 `ExportFileSizeEstimate.tsx` 与 `exportSizeEstimate.ts` 模块（含防抖探针 `shouldDebounceMp4SupportProbe` 和 GIF 估算缓存 `gifEstimateCache.ts`），在导出按钮旁显示预计文件大小或“Calculating…” | 无预估功能 | Rust `—` |
| 导出进度显示 | 细粒度阶段模型 `phase: preparing / extracting / finalizing / saving`，显示百分比、当前/总帧数、实时渲染速度（`renderFps`）、预计剩余时间（`estimatedTimeRemaining`）与所用编码器名称（`encoderName`）；GIF 还有 `renderProgress` 与 `audioProgress` 阶段区分 | 用 FFmpeg `-progress pipe:1` 输出解析 `out_time_us`/`out_time_ms`（兼容 `out_time=` 字符串），除以 `total` 算出百分比经事件 `export-progress` 推给前端；有光标轨道时映射为 `8%–100%`，光标预渲染阶段映射 `0%–8%`。无剩余时间、无实时 FPS、无当前阶段文字 | Rust 基础进度可用，细粒度不足 |
| 取消导出 | 完整取消 IPC：`native-video-export-cancel`、`native-static-layout-export-cancel`、`cancel-gif-optimization`、导出流取消等，前端导出面板可中止任务并清理临时资源（`modernVideoExporter.cancellation.test.ts`） | **不支持取消**。后端 `export_video` 是阻塞等待子进程结束的命令（`main.rs:2445–2493` 直到 `child.wait()` 才返回），前端无取消按钮，`EditorView.vue:938–939` 明确在导出进行中忽略用户重复点击导出 | Rust 一旦导出 4K 长片只能干等或强杀整个应用 |
| 临时文件与失败清理 | 分享用临时 MP4 在控制器卸载时清理（`docs/cloud-sharing.md`）；导出会话资源（`modernExportResources.ts`）有生命周期与超时守护（`finalizationTimeout.ts`、`mediaDeadline.ts`） | 光标轨道用 `CleanupOnDrop` 在函数返回时删除临时 `.mov`（`main.rs:2356`，即使中途 `return Err` 也会触发 drop 清理，这点做得好）；但**字幕/标注的中间 PNG** 用固定名 `${kind}_${i}_${id}` 写入缓存目录长期保留（下次同项覆盖，不随导出清理），且最终输出直接 `-y` 写目标文件，失败时可能在目标路径留下半截 MP4 | 各有细节，Rust 清理不彻底 |

### 6.2 GIF 导出专项对比

| GIF 选项 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 专用帧率选项 | 独立 4 档：`15 FPS (Balanced)`、`20 FPS (Smooth)`、`25 FPS (Very smooth)`、`30 FPS (Maximum)`（`GIF_FRAME_RATES`） | 没有 GIF 专用帧率列表，直接沿用 MP4 的 `fps` 值（24 / 30 / 60），60fps GIF 体积会非常大 |
| 尺寸档位 | 专用尺寸预设：`Medium (720p)`（最大高 720）、`Large (1080p)`（最大高 1080）、`Original`（原尺寸不限），同时显示输出像素尺寸 `width × height` | 沿用 MP4 分辨率按钮（HD 720p / FHD 1080p / QHD 1440p / 4K 2160p），导 4K GIF 代价极高 |
| 循环开关 | `loopAnimation` 开关可选循环播放或播放一次（`gifConfig.loop`） | 固定 `-loop 0` 无限循环，无开关 |
| 调色板与抖动 | 由 `gifExporter.ts` / `streamingGifEncoder.ts` 与 `optimize-gif` 管线处理，兼顾帧差与流式渲染 | 单条 FFmpeg filter_complex 内 `split` → `palettegen=max_colors=256` → `paletteuse=dither=bayer`（Bayer 有序抖动，静态色块干净但渐变画面可能有规则网纹；`max_colors=256` 固定） |
| 一键体积优化 | 专门 **“Optimize size / 优化体积”** 复选框与后处理 IPC `optimize-gif`（可随时取消）：文案明确目标是通过减少颜色数和分辨率实现**约 90% 体积缩减**（实际幅度因内容而异）；完成后显示具体节省百分比（`Saved {{size}} ({{percent}}% smaller)`），若原片已很小或没压下来也如实提示 `0% smaller` 或 `Target not reached`，优化失败自动保留原 GIF（`optimizeSizeFailed`） | 无任何二次压缩或减色减尺寸优化选项 |

### 6.3 导出音频处理与轨道对齐

- **原版**：有专门的离线音频处理栈（`offlineAudioProcessor.ts`、`audioTimelineProcessor.ts`、`audioRoutingEngine.ts`、`audioEncoder.ts`、`audioMediaProcessor.ts`），处理变速后的时间拉伸、静音、音量、源分离音轨（系统声/麦克风独立调节）、外部音频区域、音量归一化（`normalize`，`audioTypes.ts` 定义固定归一化增益常量 `SOURCE_AUDIO_NORMALIZE_GAIN = 1.35`）以及 fade 生成的独立 WAV；渲染完成后按音轨计划经 FFmpeg mux 回视频（`modernNativeAudioMux.ts`、`legacyVideoAudioPlan.ts`）。导出若某路音轨读取失败也有源音轨回退策略（`sourceAudioFallback.ts`）。
- **Rust**：后端逐段 `probe_has_audio` 检测是否有音轨；无音轨或勾选静音的片段用 `anullsrc=r=48000:cl=stereo:d=<dur>` 生成等长静音轨参与 `concat`（**保证后续有声音片段不会提前错位**，这是正确的设计）；有声音片段用 `atempo` 自动串联分解（`>2` 拆成多个 `atempo=2.0`，`<0.5` 拆成多个 `atempo=0.5`，余数单独一项）保证极端变速（如 8 倍速 = 3 个 `atempo=2`）仍在合法参数域内，再做 `volume` 和统一 48kHz 立体声 `aformat`。局限在于：只有单轨内嵌音频、无混音轨/背景乐轨、无淡入淡出、无响度归一化，且 `atempo` 在极端大变速下会损失音质。
- **尾部 `-shortest` 截断风险**：Rust 导出命令末尾无条件加 `-shortest`（`main.rs:2439`）。虽然代码对背景图片用 `trim=duration=total`、静音轨也用 `total` 控制时长，但 `atempo` 变速链输出的实际音频长度存在帧采样级舍入误差，`-shortest` 会在最短流结束时立刻停止编码，**理论上可能把片尾最后几毫秒到几十毫秒的音频或末帧视频切掉**（原版在现代导出器中使用明确的时长与轨道计划收尾，避免简单依赖 `-shortest`）。

### 6.4 预览 vs 导出一致性总核对表（用户最容易踩坑的地方）

| 视觉 / 听觉项 | 编辑器预览 | 导出成片 | 一致性结论 |
| --- | --- | --- | --- |
| 片段顺序与源裁剪（trimStart/trimEnd） | 单 `<video>` 顺序切换源路径与 `currentTime` 播放 | 每段 `-ss <trimStart> -t <源跨度> -i` 后 `setpts/(speed)` 并 `concat` | 基本一致（切片极短时可能有帧取整差异） |
| 片段变速 | `<video>` 播放倍率或时间映射 | `setpts/(speed)` + 音频多级 `atempo` | 时长一致（变速精度受帧率限制） |
| 片段音量 / 静音 | **预览不生效**（`<video>` 无 `:volume` / `:muted` 绑定） | `volume` / 补静音轨生效 | **不一致（C）** |
| 基础画面缩放 zoompan 公式 | CSS `transform: translate + scale`，smoothstep 权重（按 fps=30 计算过渡） | `zoompan` 滤镜 smoothstep 权重（按目标 fps 计算过渡），先经 `normalize_zooms` | 非重叠区间宏观构图接近；**帧率非 30、区间重叠、边缘亚像素插值时不完全一致** |
| 光标位置与热点 | 前端光标 canvas 按轨迹插值 + 热点绘制 | 后端 `cursor.rs` 读取同一 sidecar 按同一插值映射绘制，映射了各片段 `trim_start`/`speed`/`timeline_offset`（`cursor.rs:919`） | 时间映射逻辑同源；抗锯齿与圆角像素有细微渲染差 |
| 光标大小 | 前端按预览画布高度比例绘制 | 固定按输出高 `H/1080` 缩放屏幕像素尺寸 | 宏观一致（均不随画面放大而放大），但预览画布比例有下述问题 |
| 字幕 / 标注预览画布比例 | **字幕/标注用 `previewCanvas` 写死 `width="1280" height="720"`**（`EditorView.vue:1395`），而光标 canvas 按源视频宽高比算高度 | 字幕/标注 PNG 按真实输出 `W×H` 绘制并叠满画布 | **非 16:9 素材或自定义非 16:9 输出时，预览里字幕/标注的位置比例和画面缩放层对不齐**（C） |
| 字幕样式（字体/对齐/X 位置/最大行数） | `drawCaption` 忽略这些字段，固定微软雅黑居中、固定 86% 宽底框 | 导出调用**同一个** `drawCaption` 函数 | 两者**同样不符合检查器里的设置值**（UI 设置无效），但预览和导出的字体大小比例可能因上述画布分辨率不同而略有观感差异 |
| 字幕动画（fade/rise/pop） | 有效 | 中点静态 PNG，**无动画** | **不一致（C）** |
| 标注淡入淡出（0.2s） | 有效 | 中点静态 PNG，**固定全不透明硬切** | **不一致（C）** |
| 标注图片 | `imageEl` 传 `null` → **永不显示** | 预加载 `imagePath` 传入 → **若存在 `imagePath` 会显示** | **反向不一致（预览没有、成片有）** |
| 标注模糊遮挡 | 半透明灰块（固定位置在缩放后画面上的 `x,y,w,h`） | 同一张半透明灰块 PNG 按固定屏幕坐标叠加（不随视频缩放而移动） | 两边都是“假遮挡”，都不能防泄密；且标注相对被摄目标的位置关系在缩放变化时漂移 |
| 场景预设渐变 / 预设壁纸 | CSS `linear-gradient` 实时显示在背景层 | 前端 `exportBackground` 只接受 `#RRGGBB` 六位纯色，**所有渐变一律回退成默认浅蓝 `#dbe7ff`**；预设壁纸不会作为图片传给后端 | **严重不一致（C）** |
| 自定义上传的图片背景 | CSS 背景显示上传图片 | `background_image` 传给后端 `-loop 1 -i` + `scale/crop` 铺满 | 基本一致 |
| 背景模糊 `blur` | CSS backdrop/背景滤镜视觉（有壁纸时能看到虚化） | 纯色底板 `boxblur`（无效视觉效果）；有图片背景时**完全忽略** | **不一致（C）** |
| 四边独立留白 `sideMargins` | 预览按四边样式布局 | 只传一个 `padding` 值并按宽高比换算 `pad_y` | **不一致（C）** |
| 裁剪 `crop` 控件 | 裁的是背景层 `.scene-backdrop`（连背景一起裁小，不是裁录屏） | 完全不处理该 `crop` 参数 | **预览本身裁错对象，且导出完全无效果（C）** |
| 阴影 / 圆角 | CSS `box-shadow` / `border-radius` | 后端 `gblur sigma=14` 固定偏移阴影 + `geq` alpha 圆角蒙版 | 开关与圆角基本对应；阴影深度/颜色/强度参数不同步（固定参数） |

---

## 7. 素材库、首页、设置与系统集成对照

### 7.1 首页与运行环境检测

- **GitHub 原版**：首页（Launch / Dashboard）是真实数据驱动的项目与录像库，包含 Onboarding 引导与权限检查页（`permissions.*` 区分 `Allowed / Not requested / Restricted / Not allowed / Required / Unavailable`，可点击跳转系统设置或触发麦克风/摄像头授权请求）、录制前权限审查（`reviewSigninAndRecordingPermissions`）、公告轮播（带未读/链接打开失败处理）与更新提示卡片（后台下载进度、重启提示）。
- **本地 RustRecordly**：
  - **C 级硬编码假“环境检测”**：`HomeView.vue:16–21` 的 `envItems` 数组写死四项且全部 `ok: true`：
    - `FFmpeg v7.0.2 · h264_nvenc 可用` —— 实际随包的是 **FFmpeg 8.1.2**，而且实测编码器里**根本没有 `h264_nvenc`**；
    - `FFprobe v7.0.2 · 已就绪` —— 随包只打包了单个 `ffmpeg.exe`（`tauri.conf.json` 资源仅映射 `ffmpeg.exe`），代码解析媒体信息也是跑 `ffmpeg -i` 而非 ffprobe；
    - `屏幕采集权限 Windows Graphics Capture` —— 实际用的是 `ddagrab`；
    - `麦克风 ×1 · 系统回环可用` —— 实际不枚举麦克风数量且**不支持系统回环**。
  - “重新检测”按钮（`HomeView.vue:143`）**没有绑定 `@click`**，点击无反应。
  - 真正真实的检测在别处：主标题栏/App 启动时调用的 `ffmpeg_status`（检查版本、目录写权限）以及 `diagnose_recording`（真实试录 1–10 秒视频验证整条链路并清理产物），这两项在设置/诊断相关入口是可用且诚实的。

### 7.2 素材库（Clips Library）与文件管理

| 功能 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 素材浏览与搜索 | Clips 抽屉/库面板列出录制视频（缩略图、`Recordings: {{count}}`），搜索文件名（`searchVideos`），支持一键添加（`+` 或拖拽到时间轴）与关闭（`Clips`） | `AssetLibrary.vue` 扫描后端 `list_recordings`（只扫 `videos_dir` 顶层 `mp4/mkv/webm` 文件）映射成素材卡片；支持关键词搜索、按类型 chip 筛选（但除 video 外其他类型计数恒为 0 禁用） |
| 素材集（Collection / 合集） | 以库内列表与项目为单位组织（无 Rust 这种本地合集概念） | 支持本地合集 `localStorage` 键 `rl_collections`（存视频 path 数组）：新建合集、重命名、删除自定义合集（被删合集中的路径自动归回默认集）。**B/C 级断链 bug**：`LibraryView.vue` 点击上方素材集卡片只设置外层组件自己的 `activeCollection` 用于改标题（`LibraryView.vue:75, 98–100`），下方嵌入的 `<AssetLibrary>` 组件**内部自己维护同名 ref（默认 null）且不接收外层传入的筛选 prop**——所以**点素材集卡片只改标题，下面列表根本不过滤** |
| 文件大小与容量统计 | 有真实文件与项目管理 | 后端 `list_recordings` 未返回文件字节大小，前端 `buildAsset` 把 `size` 写死为 `'—'`，导致 `LibraryView` 页面顶部统计的“总占用空间”**永远是 `0.0 MB`** |
| 缺失文件重定位（Relink） | 项目库与 `relinkRecording.ts` / `projectMediaPaths.ts` 支持源视频移动后重定位媒体路径；MCP 也会检查媒体路径有效性 | `assets.js` 在 `buildAsset` 时把 `missing` 状态**永远写死为 `'ready'`**。逻辑死循环在于：素材列表来源是“当前 `videos_dir` 里存在的文件”，如果磁盘文件已被外部移走或删掉，它压根不会出现在列表里，永远不会变成 `missing` 状态 → `relinkAsset`（仅 `status==='missing'` 时执行）**永不可达** |
| 引用计数 `refCount` | 以工程模型引用片段真实计算/清理 | 只在内存中增删维护：`duplicateClip` 不增加 `refCount`，`restoreTimeline` 恢复时间轴时不重算，刷新后归零；不能作为可靠的文件占用依据 |
| 重命名录像 | 支持项目重命名（`renameLibraryProject.ts`，带冲突保护） | 后端 `rename_recording` **完整实现**（清洗 Windows 非法文件名字符、重命名文件、同步迁移 `.cursor.json` sidecar 和缩略图），但前端没有任何按钮调用它（属于 8 个零调用命令之一），用户在库里无法重命名录像 |
| 删除录像 / 项目 | **移入系统回收站（Trash）**（`trashProjects.ts`、`moveSelectedVideosToTrash`），支持批量全选、二次确认与“已移到 Trash”反馈及恢复失败提示（说明具备恢复路径） | **直接物理删除文件**（`delete_recording` 永久 `fs::remove_file` 删除视频本体，连带删除缩略图 `.png` 和 `.cursor.json` sidecar），后端有严格安全校验（路径必须位于 `videos_dir` 内且扩展名为 mp4/mkv/webm），前端有二次确认弹窗并支持多选批量删除。从 `project.js` 删除 `rec:<id>` 派生项目也会直接物理删除对应录像文件（删除前有提示文案） |
| 缩略图与媒体信息探测 | 专业视频帧缩略图（`projectThumbnail.ts` / `generate-wallpaper-thumbnail` 等）与元数据读取 | 后端 `probe_video` 靠 `ffmpeg -i` stderr 文本解析 `Duration:`、`Video:`、`Audio:`（非 JSON，部分编码器特殊输出格式可能解析不到）；缩略图用 `ffmpeg` 截取 `scale=360:-2` PNG 存到缓存 `rec_<stem>.png` 并按文件名缓存（先 seek 0.5s 失败退第 0 帧）。**隐患**：用户在外部用别的工具覆盖了同名 MP4 文件，缩略图不会自动刷新，仍显示旧画面 |
| 库内打开位置与选择文件 | “在文件夹中显示”（`actions.showInFolder`、`openRecordingsFolder`） | 后端有 `reveal_path`（在资源管理器中定位文件）命令，但前端未调用（`NO_FRONTEND_INVOKE`）；“打开视频所在文件夹”用 `open_storage_folder` 打开整个目录 |

### 7.3 设置页与本地偏好真实性核对

| 设置项 | 原版行为 | Rust 版行为与结论 |
| --- | --- | --- |
| 主题外观 | `light / dark / system` 三项，真实切换全局主题（`theme.appearance`） | `light / dark / midnight / system` 四项，调用真实 `theme` store，**有效**（比原版多一个午夜深色预设） |
| 界面语言 | 14 种语言下拉，立即切换全部界面文案并持久化；保存失败明确提示“本次会话已生效但未能保存” | 下拉选项有简体中文 / English / 日本語，只写入 `localStorage['recordly:lang']`；全工程没有 `vue-i18n` 或语言字典，所有模板文字仍写死中文。**C 级完全无效** |
| 启动行为 | 应用启动进入 Dashboard / Onboarding 等有明确逻辑 | 下拉可选“打开首页 / 新建项目 / 恢复上次项目”，只写 `recordly:startup`；`App.vue` 的 `readInitialView`（34–39 行）只看 URL hash 或 `recordly:last-view`，**从不读取 `recordly:startup`**。**C 级完全无效** |
| 常规开关组：`autosave`、`crashRecovery`、`countdown`、`hardwareAccel`、`mic` | 各项设置在 `settings.json` / `appPreferences` 中对应真实存储与业务逻辑 | 5 个开关统一持久化到 `localStorage` 的 `recordly:toggles` JSON，但业务代码几乎不读：① `autosave` 无定时保存；② `crashRecovery` 无崩溃恢复扫描；③ `countdown` 不改录制倒计时时长（录制页用自己的 `countdownSeconds` 状态）；④ `hardwareAccel` 无硬件编码/解码切换逻辑（后端固定 `d3d11va` + `libx264`）；⑤ 音频页的 `toggles.mic` 与录制真正用的 `tray.js` 的 `micOn` 是**两个互不相通的 ref**，在设置里关掉麦克风不影响录制页开关和实际录音 |
| 录像与项目目录更改 | `Change folder` 真正修改新录像/新工程保存目录并持久化，明确提示“只影响未来文件，已有文件不移动”（`folderScope` / `folderSaved`） | **C 级假更改**：`SettingsView` 调用的 `choose_storage_folder`（若直接调用该命令）后端只弹出目录选择器然后把用户选择的路径**丢弃**（`main.rs:1370–1377`，注释明确写“仅展示选择器供确认”），存储目录不变；`open_storage_folder(kind)`（1352–1367）只要不是 `kind === 'projects'` 就一律打开 `videos_dir`，所以设置页“打开缓存目录”按钮传 `kind:'cache'` **实际打开的是视频目录** |
| 隐私权限管理 | 独立的 Permissions 面板：检查屏幕录制、辅助功能（Accessibility）、麦克风、摄像头四项系统权限状态，支持重新检查、请求权限、打开系统设置面板；Windows/Linux 显示由系统/Portal 管理的说明 | 无系统权限状态检测面板（Windows 桌面录屏一般无需 macOS 那种 TCC 权限，但麦克风隐私权限在 Windows 也可能被系统隐私开关拦截，Rust 只能等 FFmpeg 失败后报错） |
| 诊断与帮助 | 应用内反馈系统（登录后提交情绪评分 Loving/Neutral/Frowning、主题、描述、最多 5 个附件且总计 ≤50MB 并自动附诊断日志，限每日额度与上传过期重试；也可邮件联系或 GitHub 提 issue）；`KeyboardShortcutsHelp` 与 `TutorialHelp`（图文演示红区 Trim 原理）；MCP `doctor` CLI 检查 FFmpeg、目录、连接与窗口 | 有真实 `ffmpeg_status` 与 `diagnose_recording` 录制自测命令（技术向、很实用）；无应用内工单反馈渠道（无联网服务），无图文剪辑教程引导 |

### 7.4 快捷键公示与实际行为不符

- **设置页声称 `Ctrl+Shift+M` 暂停/继续录制**（`SettingsView.vue:284` 附近）—— 全文检索源码，**没有任何地方处理 `Ctrl+Shift+M`**。
- **托盘模式实际按键逻辑**：`App.vue:134–136` 写的是 `if (trayMode.value && key === 'm') addMark()` —— **既没有判断 Ctrl 或 Shift，也没有防止非托盘/其他输入框误触的完整组合逻辑**（只要处于 `trayMode` 且按下普通字母 `m`，就会触发一次 `addMark`），而 `addMark` 又只是往录制页那个不落盘的 `marks` 数组里塞标记（见 §3.1）。也就是说设置页写的“Ctrl+Shift+M 暂停/继续”既不触发暂停，按下裸 `m` 反而加一个无效标记。
- 原版快捷键则集中在 `src/lib/shortcuts.ts` 与 `useTimelineKeyboardShortcuts.ts` 管理，界面快捷键提示通过 `{{shortcut}}` 动态插值当前用户绑定（例如 `splitClip` 提示、`trimStart`/`trimEnd` 快捷键插值），因此**原版界面显示的快捷键提示会随用户自定义自动更新，Rust 是写死文字所以会出现文不对题**。

---

## 8. 云分享、账号商业体系、AI Agent / MCP、更新与多语言

### 8.1 云分享、在线协作与账号

| 模块 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 分享链接生成 | **真实导出 + 上传闭环**（`docs/cloud-sharing.md`）：发布菜单一次进度条覆盖“导出当前编辑为临时 MP4 → 上传到 Recordly Share → 返回观看页”。协议为：① `POST /api/upload` 创建记录与 shareCode；② 小于 50MB 的文件直接 `PUT /api/upload-data/:shareCode`，大于 50MB 走可重试的 **25MB 分片 multipart 上传**（代码 `electron/ipc/cloudShareMultipart.ts`、`growingShareUpload.ts`）；③ `POST /api/metadata/:shareCode` 发布标题（Title）和作者说明（Notes）；④ 返回 `/s/:shareCode` 链接。生成后可一键复制、打开分享页，并在库中查看/管理 | **C 级纯伪造链接**：`EditorView.vue:959–961` 的 `createShareLink` 只做一行字符串拼接 `'https://record.ly/s/' + Math.random().toString(36).slice(2, 8)`（6 位随机字符），**不上传任何文件、不发起任何网络请求、不写入数据库**。这个链接打开后对应云端根本不存在用户刚导出的视频，用户若直接把它发给客户会造成严重误导。分享按钮本身在导出成功后才出现，但链接是假的 |
| 观看页与评论互动 | 服务端（仓库内 `services/recordly-share/worker`，基于 Cloudflare Worker + R2 视频存储 + D1 元数据，源码开源）提供：Range 流式在线播放（观看者**无需下载**）、**带时间点的时间戳评论**（在指定视频时间点留言）、reactions 表情反馈、字幕展示、**密码保护**、**链接有效期（expiry）**、私有视频库。评论权限严格：公开链接任何人可看，但发评论必须登录 Recordly 账号（服务端从 session 推导真实作者身份，不信任客户端传的名字），单条评论 **2,000 字符上限**，有账号级和 IP 级速率限制，用户可编辑/删除自己的评论 | 无（`record.ly` 域名属于原版官方，不是 Rust 部署的服务） |
| 云服务部署要求与自托管边界 | 客户端通过环境变量 `VITE_CLOUD_SHARE_ENDPOINT` 配置上传端点；本地 dev 未配置时回退 `http://localhost:8787/api/upload`；**正式打包（packaged）构建若未显式配置端点，云分享直接禁用并显示 `cloud.sharingUnavailable` / `cloud.unavailable`**（不会假装可用）。拉取公开配置用 `npm run env:pull`（官方变量指向 `https://videos.recordly.dev/api/upload`）。官方托管云服务的**部署与订阅运营代码在私有仓库维护**，但单所有者自托管 Worker 在仓库内开源（设 `OWNER_USER_ID` 绑定 Supabase 用户，其他同 Supabase 项目账号不能管理你的库） | 无服务端组件，无自托管分享能力 |
| 分享额度与配额控制 | 客户端分享前检查云端配额：i18n 明确有“最多 5 个云端录像，请先删除”（`cloud.recordingLimit`）和“云存储空间已满”（`cloud.storageFull`）提示，并支持刷新套餐校验（`cloud.refreshPlan`）；Cloud Plus 订阅可扩展额度 | 无 |
| 账号与认证 | Supabase Auth：邮箱+密码、邮箱验证码/魔术链接（Email code / magic link）、忘记密码重置邮件、改邮箱需当前与新邮箱双重确认、设置密码（至少 12 字符）、显示名修改、Google 与 X 第三方登录（未启用时显示明确提示不假装支持）、登录方式关联查看、所有设备退出登录（本地项目仍保留在电脑上）。桌面端令牌与已保存登录凭据通过系统安全存储（macOS Keychain C 模块 `SavedSignInKeychain.c`、Electron `safeStorage`）和深链回调（`authFlowRelay.ts`、`appLinkRelay.ts`）保护 | 无账号系统、无登录页 |
| 桌面许可证与订阅计费 | **双轨商业授权**（源码 `electron/desktopLicense.ts` 已审阅）：① **Desktop license**：使用 **Ed25519 公钥签名收据（receipt）**本地离线验签；为防多进程并发篡改/回滚，在本地磁盘 `locks / transactions / receipts` 三个目录各维护一份 SQLite 决策副本，采用**至少写两份、多数派一致确认**的 quorum 提交协议（代码注释明确解释了三副本锁交集算法）；绑定安装 ID 哈希与设备指纹，支持许可证从另一台设备**转移（transfer）**、查看设备占用列表，以及 `updatesBefore` 版本更新权益截止时间。② **Cloud Plus 订阅**：通过计费 IPC `cloud-billing` / `cloud-billing-cancel` 与 Stripe Billing Portal 管理订阅（账单门户不可用时明确解释并给邮件支持渠道），窗口重获焦点时自动刷新套餐状态。功能门控典型例子：macOS Redact 审阅并添加遮罩需有效 Desktop license 或 Cloud 订阅 | 无任何许可证、付费或订阅代码；软件当前免费无限制 |

### 8.2 AI Agent / MCP 自动化与脚本演示（原版重大新模块，旧差异文档完全未覆盖）

原版随应用构建并捆绑了本地 MCP（Model Context Protocol）服务与命令行客户端（`services/recordly-mcp/`），并在 Electron 主进程内通过本地 socket 服务器（`electron/editorAgent.ts`）与编辑器渲染进程桥接。这不是简单“命令行调用 FFmpeg”，而是让 Claude / Codex / 其他 MCP 客户端像真人一样操作 Recordly 工程、看画面、做剪辑、转写字幕和渲染成片。

**安全与权限模型（代码核实，设计严谨）**：
- 权限预设：`View only`（只读工程/实时状态/字幕/媒体，含帧图片查看）、`View, edit and export`（增改工程、导出渲染）、`Record only`（控制桌面录制器，**麦克风、系统声音、摄像头默认关闭**，每次请求必须显式请求权限）、`Full access`（额外允许把已关闭项目移入系统回收站、脚本录制浏览器演示、发起云分享请求——**云分享上传前永远还要用户在 Recordly 界面人工批准一次**）。
- 每个连接有独立 token（哈希存入注册表，支持按客户端断开/吊销），每次 socket 请求都校验 token 权限 scope、请求类型白名单（`inspect, edit, export, status, cancel, open, close_background, trash, doctor, demo, capture, preview`）以及项目库根目录路径一致性（`realpath(library)`）。插入本地媒体的请求会检查文件必须是普通文件、硬链接数 `nlink === 1`（防硬链接逃逸）、位于指定媒体目录且扩展名为 `mp4|mov|webm|mp3|m4a|wav`。
- 本地 MCP **免费且不要求 Recordly 账号**（README 明确说明）；远程云托管库 MCP 标记为保留给 Cloud 且**尚未推出（not yet available）**。

**能力清单（对比 Rust 全为无）**：
1. **后台隐藏剪辑与工程生命周期**：`open_project` 支持 `background: true`（在不可见后台窗口打开工程而不抢占用户前台焦点），完成后 `close_background` 关闭；`save_checkpoint` / `list_checkpoints` / `restore_checkpoint` 创建命名恢复点与回滚，`undo_edit`/`redo_edit` 单步撤销重做。
2. **审查模式（Review Workflow）**：`begin_review` 建立基线 → Agent 执行修改（自动保存编辑）→ `review_changes` 查看差异 → `accept_changes` 接受或 `reject_changes` 拒绝或 `rewind_conversation` 回到基线；跨重启崩溃时有 `.pending` 未确认快照隔离保护（不会误当正式快照恢复）。`batch_edit` 一次最多提交 32 个有序操作（支持 `dryRun` 预演）并合并成**一步撤销**；`replace_interval` 精确替换指定时间区间内容。
3. **全套剪辑工具**：`edit_timeline`（分割、修剪、静音、删除、文字、图片、自动缩放）、`edit_clips`（插入视频 `insert_video`、复制、重排、合并、变速、重拍 `retake`）、`edit_zoom`（手动缩放参数）、`edit_visuals`（裁剪、箭头、模糊、redaction、webcam 布局）、`edit_audio`（音轨、音量与生成 WAV 的淡入淡出）、`edit_effect`（分层几何图元绘制与 `anchor: cursor / trigger: press` 关键帧动效）。
4. **字幕工作流**：`transcribe`（调用已安装本地模型）、`read_captions`、`edit_captions`、`export_captions`（SRT / WebVTT），`suggest_cuts`（根据语音间隙和可选实测静音建议剪切冗余空白），以及 AI 翻译字幕轨流程（`translate_captions` + `switch_caption_track`）。
5. **渲染导出与“看懂画面”的质检工具**：`export_mp4`（长边上限 3840px、帧率上限 60fps，支持 `wait:false` 异步任务 + `jobId` 查询 `export_status` 和 `cancel_export`）、`export_gif`、`export_audio`；视觉检查 `get_frames`（抽帧）、`get_contact_sheet`（多帧缩略图拼板）、`compare_edits`（对比两版本画面）、`preview_frames` / `preview_contact_sheet` / `compare_preview`（**不编码完整视频直接预览当前时间轴渲染帧**）、`inspect_audio` 与 `check_video`（**自动标记疑似黑帧或画面长时间静止段**，提醒人工复核）。
6. **远程录制控制**：`list_capture_sources` 列采集源、`start_native_recording` 开始（可选麦克风/系统声/摄像头，支持区域归一化坐标）、轮询 `native_recording_status`、`pause_recording` / `resume_recording` / `stop_native_recording` 与 `wait_for_recording`（阻塞等待视频及音轨/摄像头 sidecar 写完并返回文件名）。
7. **脚本演示自动录制 `record_demo`**：在一个隔离的隐藏 1280×720 浏览器页面中，按用户给定的 JSON 步骤脚本（`click`、`type`、`select`、`drag` 等）自动操作网页（例如 README 示例是自动打开网页搜索、排序、拖拽滑块），最长 3 分钟；安全上限制只能访问经批准的公开 HTTPS 页面、同源导航、只读网络请求、每次全新浏览器存储且禁止认证凭据；把真实指针移动采样和鼠标按下/释放时刻写入录制数据，录完自动进入工程并跑原生自动缩放，产出高质量产品演示视频。
8. **设置页连接管理 UI**：编辑器与 Dashboard 有 “Connect agents / Manage agents” 面板，可搜索目标 AI 客户端、选择权限预设或细调开关，一键生成 JSON / TOML / 命令行配置并复制，带 “Test server” 测试 MCP 握手与列出工具列表。

**本地 RustRecordly**：没有任何 MCP、CLI 自动化协议、外部脚本接口或 AI Agent 接入层。唯一的自动化入口是环境变量 `RECORDLY_SELFTEST=1`（配合 `RECORDLY_SELFTEST_DELAY`）在启动时跑一次内置录制自检，这是给开发者排障用的，不具备通用编辑/工程控制能力。

### 8.3 自动更新、版本切换与分发渠道

| 维度 | GitHub 原版 | 本地 RustRecordly |
| --- | --- | --- |
| 应用内更新 | 基于 `electron-updater`，有完整 IPC：`check-for-app-updates`、`download-available-update`、`install-downloaded-update`、`defer-downloaded-update`（延后重启，先保存工作）、`skip-update-version`（跳过某版本） | 无（`Cargo.toml` 未引入 `tauri-plugin-updater`），只能重新下载/手动打包 NSIS 安装包覆盖安装 |
| 更新渠道 | 稳定正式版与 **Experimental 实验构建**开关（`set-experimental-updates-enabled`，开启接收预览版、关闭回到稳定兼容版本）、预发布版本标识（`prereleaseVersion`） | 无渠道概念 |
| 自动下载 | 可开关“Automatically download updates”在后台下载更新，下好后用户自选重启时间（`set-automatic-update-downloads-enabled`） | 无 |
| 指定版本安装包下载 | 设置里可直接列出历史兼容版本列表（`list-release-versions`），并直接下载某个指定版本的安装器（`download-release-version` → `downloadInstaller`），提供“Change version / 切换版本”能力（引导下载后打开安装包切换） | 无版本列表与版本回退工具 |
| 发行版安全与说明 | 正式发行构建校验（`is-official-release` 检查，区分官方发行包与非官方 dev build）；一键查看 Release notes（发行说明链接） | 无官方发行渠道与签名校验流程；`tauri.conf.json` 未配置 Windows 代码签名证书参数（默认无 Authenticode 签名，SmartScreen 可能拦截） |

### 8.4 国际化、无障碍与跨平台适配细节

- **多语言**：原版 `src/i18n/locales/` 精确包含 **14** 个语言目录：`de, en, es, fr, it, ja, ko, nl, pt-BR, ru, tr, vi, zh-CN, zh-TW`（旧差异文档写 13 种已过时）。英文包含 15 个 JSON 命名空间，合计 **2,132** 个叶子文案键：`billing` 184、`capture` 43、`common` 82、`dialogs` 56、`editing` 183、`editor` 264、`launch` 97、`native` 106、`notifications` 82、`onboarding` 83、`settings` 577、`shortcuts` 16、`support` 30、`timeline` 35、`ui` 294。仓库脚本包含 `i18n:check` 做键完整性校验；原生菜单、系统通知等本地系统文案也有 `native.json` 覆盖。Rust 版 0 个语言包、硬编码中文（虽只有少量按钮，但字体 `Microsoft YaHei` 也是面向中文 Windows 硬编码的）。
- **跨平台细节处理**：原版针对不同桌面环境处理了大量平台特例，例如 Linux Wayland 光标位置获取与 X11 钩子差异（`linuxWaylandPointer.test.ts` 400+ 行级专项测试）、Wayland 强制 Portal 选择（`captureSelection.ts` 在 Wayland 会话禁止程序自行绕过系统选源器）、Wayland 截图缺失提示（`is-wayland-screencast-missing`）、macOS Dock 隐藏与菜单栏驻留联动（`hideDockDependency`、`menuBarDescription`）、Windows 任务栏隐藏时保持系统托盘可达（`trayDescription`）。Rust 版只在 Windows 单平台跑通主链路，不做跨平台抽象是合理取舍，但代码里也没有为未来跨平台留后端 trait 接口（FFmpeg 参数直接硬编码 `d3d11va`/`ddagrab`/`dshow`）。
- **扩展系统**：再次强调两边现状——原版 v1.4.0 已禁用扩展安装与市场，面板仅作导航和旧工程兼容（`extensionsUnavailableDescription`），内置资源改为走内置 `wallpapers.ts` 和 `src/assets/cursors/`。Rust 没有扩展系统，与原版现行状态不冲突，但未来若想做扩展生态，原版已给出了“从动态扩展转向内置资产”的演进先例。

---

## 9. 许可证、商业分发合规与工程质量对比

### 9.1 许可证与商业条款

| 项目 | GitHub 原版 Recordly | 本地 RustRecordly | 风险/说明 |
| --- | --- | --- | --- |
| 源码许可证 | **AGPL-3.0**（根目录 `LICENSE.md` 为完整 GNU Affero General Public License Version 3 文本；GitHub API 识别 `AGPL-3.0`） | 仓库根目录**没有 `LICENSE` 或 `LICENSE.md` 文件**（`ls` 根目录仅有 `doc/`、`frontend/`、`prototype/`、`src-tauri/`、`tools/` 和 `.miora` 文件） | Rust 工程若对外分发或闭源商用，当前缺乏明确的开源/授权许可声明；同时其代码大量借鉴/复刻原版设计（UI 文案、文件名、概念），需自行评估与上游 AGPL 的版权关系 |
| 商业使用与下载条款 | README 第 150 行原文（已核实）：`Recordly is licensed under AGPL-3.0. You'll need to have a commercial license for the official app downloads, but you're free to use local dev builds however you see fit.`（AGPL-3.0 授权；官方应用下载需商业许可；本地 dev build 自由使用） | 无商业许可或条款说明 | 若把 Rust 版当原版平替分发给客户，不能宣传“沿用原版官方授权”，且自行克隆原版源码商用分发同样涉及 AGPL 与商标问题 |
| 云端与许可证服务端边界 | 客户端开源（含签名验签、Stripe 门户跳转逻辑），但官方云分享托管部署、订阅后台运营在**单独私有服务**中维护（`docs/cloud-sharing.md` 明确说明）；自托管 Worker 源码在仓库 `services/recordly-share` 下开源且保留 `THIRD_PARTY_NOTICES.md` 第三方声明 | 无云端 | 原版“100% 全栈开源可完全自建复刻官方商业云”并不准确：客户端与单所有者 Worker 开源，但官方托管运营体系私有 |
| FFmpeg 分发合规 | 有专门文档 `docs/ffmpeg-distribution.md` 与固定版本下载安装脚本 `scripts/install-pinned-ffmpeg.mjs`（`build:ffmpeg-source`），对 FFmpeg 来源与许可合规有显式设计 | 直接把 **GPL 许可（`--enable-gpl` 配置）静态编译**的 `tools/ffmpeg.exe` 打包进 NSIS 安装包分发，但仓库内未见对应 GPL 源码获取声明或许可证副本说明 | **合规风险点**：随闭源/无 LICENSE 的 Rust 应用分发 GPL 静态二进制，建议补充 FFmpeg 源码来源、GPLv3 许可证文本与构建脚本，或评估使用 LGPL 构建方案 |
| 品牌与命名 | 使用 `Recordly`、`recordly.dev`、`record.ly` 官方域名 | 应用 `productName` 虽为 `RustRecordly`，但窗口标题/界面大量直接显示 `Recordly`，包标识 `com.recordly.rust`，假分享链接使用官方域名 `record.ly/s/...` | 对外发布时容易让用户误以为是官方 Recordly 产品或官方域名链接；建议区分产品品牌与域名 |

### 9.2 测试、工程规范与代码可维护性

1. **原版测试与质量基础设施**：
   - 技术栈包含 Vitest（单元/集成测试）与 Playwright（浏览器/UI 测试），代码检查使用 Biome（`package.json` scripts），多语言完整性检查 `i18n:check`。
   - 测试文件体量与针对性（仅静态计数文件数，未在本次环境运行）：`src/`、`electron/`、`services/` 下共 **579** 个 `*.test.*` 文件，`tests/`（含 `ui/`、`studio/`）下有 **213** 个 `.ts` 测试/辅助文件。
   - 尤其值得注意的是**故障路径测试密度高**：导出器有 `modernVideoExporter.cancellation.test.ts`、`modernVideoExporter.fallback.test.ts`、`modernVideoExporter.pipeline.test.ts`、`runMp4Export.recovery.test.ts`、`finalizationTimeout.test.ts`、`exportRouteHealth.test.ts`、`gifOptimization.test.ts`；原生录制在 macOS 有 `ScreenCaptureKitRecorder.recovery.test.ts`、`audioDelivery.test.ts`、`resume.test.ts`；MCP 权限与隔离有 `authorization.test.mjs`、`permissions.test.mjs`、`managed.test.mjs`；项目文件有 `atomicSave` / `trashProjects.test.ts` 等专项。这说明原版大量工程投入在“出错时怎么不丢数据、不静默错片、能自动降级”上。
2. **本地 RustRecordly 测试与代码现状**：
   - `src-tauri/src` 下共有 **12** 个 Rust `#[test]` 单元测试（`main.rs` 7 个、`cursor.rs` 5 个，`bar.rs` 0 个）。覆盖 FFmpeg 可用性、`-vf` 参数顺序、zoompan 表达式语法、无麦录制、暂停恢复拼接、带缩放/光标导出像素断言，以及 `cursor.rs` 轨迹平滑/闲置隐藏等；部分测试注释和代码涉及 **Python ctypes 模拟真实鼠标移动点击与真实桌面录制**（因此本次报告刻意不运行 `cargo test`，避免在用户当前桌面环境抢占鼠标、弹出窗口或产生测试录像）。
   - 另有 `main.rs` 运行期自检模块（2723–3069 行）与环境变量 `RECORDLY_SELFTEST=1`（延迟 `RECORDLY_SELFTEST_DELAY` 秒）可在真实 Tauri 进程内脱离前端执行录制链路验证；`doc/README.md` 第 78–80 行也记录了 12 月 23 日一次历史真机测试（录 8s 暂停再录 4s 得到约 14.66s、1920×1080 H.264+AAC 615KB 成片）和 NSIS 静默安装后 `tools/ffmpeg.exe` 路径命中的记录——**这是文档记载的历史结果，本次报告未重新验证该二进制**。
   - 前端**没有任何单元测试框架配置**（`frontend/package.json` 无 Vitest 依赖与 test script）。所有 store（`editor.js` 402 行、`cursor.js` 732 行、`overlays.js` 317 行）与 `EditorView.vue`（2,046 行单文件）纯靠人工点击验证，这也是为什么会出现“检查器逻辑条件写错导致整块标注面板不可达”、“`rec:` 项目保存循环匹配不到”、“素材集筛选 ref 同名隔离”等本可被简单组件测试/纯函数测试捕获的逻辑 bug。
   - **未跟踪文件风险**：承载核心能力的 `src-tauri/src/bar.rs`、`src-tauri/src/cursor.rs`、`frontend/src/stores/cursor.js` 至今处于 Git **未跟踪（untracked）**状态。如果开发者执行 `git clean -fd` 或在另一台机器只拉 `main` 分支，代码会直接编译失败（`main.rs` 声明了 `mod bar; mod cursor;`）或丢失光标模块。这比功能缺失更优先——**先把核心文件纳入版本控制并提交**。

---

## 10. “代码存在但用户用不了 / 界面显示与实际不符”总清单

下面把散落在各章节中的“伪功能、半接通、死代码、硬编码假数据”汇总为一张可逐项排期修复的审计台账（这是本次细粒度审计最核心的产出之一）：

### 10.1 B 类：代码写了，但 UI 入口不可达或参数被写死

| 编号 | 功能项 | 代码位置与已实现的证据 | 卡在哪里 | 用户表现 |
| --- | --- | --- | --- | --- |
| B-01 | 区域录制 | 后端 `start_recording` 支持 `region_enabled`/`region`，会把区域映射到所在显示器 offset 和 `video_size` 传给 `ddagrab`（`main.rs:1450–1476`） | `tray.js:127` 硬编码 `regionEnabled: false, region: null`；`RecordView.vue` 区域按钮 `disabled` 标“即将支持” | 永远只能录整块屏幕 |
| B-02 | 指定显示器录制（副屏/多屏） | 后端支持 `display` 参数与 `output_idx`，有 `list_displays` 命令 | `tray.js` 不传 `display`，`list_displays` 前端零 `invoke` | 默认只能录主显示器 |
| B-03 | `.recordly` 磁盘工程导出/导入 | `EditorView.vue` 中 `exportProjectFile`（858–876）、`importProjectFile`（877–898）函数完整调用了 `pick_project_save/save_project_file` 与 `pick_project_file/read_project_file` | 模板中**没有任何按钮调用这两个函数**；`OpenView.vue` 也只读 localStorage 和录像列表 | 用户无法把工程存成 `.recordly` 文件或从文件恢复 |
| B-04 | 标注属性编辑与图片选图 | 模板 1528–1554 行有完整标注检查器（含图片上传 `<input>`），模型与绘制函数支持文字/箭头/模糊/图片 | `showInspector`（303–306）条件不含 annotation，`selectOverlay` 把 `selectedClipId` 置 `null`，`watch(leftTab)`（308）又强制隐藏检查器 | 标注面板永远打不开：不能改文字、颜色、位置、尺寸、时长，更不能给图片标注选图 |
| B-05 | 移动片段顺序 | `editor.js` 实现了 `moveClip` / `doMove` | 模板没有按钮、拖拽或菜单调用 | 片段加进来后顺序只能靠删除重排 |
| B-06 | 录像重命名 | 后端 `rename_recording` 完整实现（文件名清洗 + 同步迁移 `.cursor.json` 和缩略图） | 前端零 `invoke` | 素材库只能删不能改名 |
| B-07 | 缺失素材重新定位 | 前端有 `relinkAsset` 逻辑 | `assets.js` 构造素材时把 `status` 写死 `'ready'`，磁盘消失的文件又不会进列表 | “缺失待定位” UI 永不出现 |
| B-08 | 音频/摄像头设备枚举 | 后端 `list_audio_devices` 通过 `dshow` 枚举并返回 `microphones` 和 `cameras`（重试 3 次） | 前端零 `invoke` | 录制只能用后端自动挑的第一个 dshow 音频设备 |
| B-09 | 素材集筛选下方列表 | `LibraryView.vue` 有素材集列表和 `activeCollection` | 点卡片只改外层 `activeCollection`（改标题），内嵌 `<AssetLibrary>` 用自己的同名内部 ref 且不接收筛选 prop | 点哪个合集下方文件列表都不变 |
| B-10 | 在文件夹中定位文件 / 打开 AVI/MOV | 后端注册了 `reveal_path` 和 `pick_video`（`pick_video` 过滤器甚至包含 avi/mov） | 两命令前端零 `invoke` | 只能通过导入对话框选 mp4/mkv/webm；不能右键在资源管理器定位单个文件 |
| B-11 | 原生悬浮条 ↔ WebView 悬浮条残留代码 | `RecorderBarApp.vue`、`FloatingRecorder.vue`、`main.js` 的 `#/recorder-bar` 分支、`App.vue` 的 `emitTo('recorder-bar', ...)` / `listen('recorder-bar:command')` 仍在代码库中 | 实际 `show_recorder_bar` 只启动 `bar.rs` 原生 Win32 窗口，从不创建 `recorder-bar` WebView 窗口 | 维护者容易改错地方（改了 `FloatingRecorder.vue` 的按钮以为悬浮条会更新，实际毫无变化） |

### 10.2 C 类：UI 能点、参数也存了，但实际无效、降级错误或产出假结果

| 编号 | 功能项 | 前端展示 / 用户预期 | 实际代码行为 | 后果与风险 |
| --- | --- | --- | --- | --- |
| C-01 | 录制页帧率按钮 | 点击 30 / 60 / 120 切换并高亮当前帧率 | 数组是字符串 `'30'`，赋给 `fps` 后：① 默认 `fps === '30'` 严格比较失败导致不高亮；② 启动录制把字符串传给 `u32` 参数 | **点过帧率按钮后启动录制极可能因参数反序列化失败直接报错** |
| C-02 | 导出编码“快速/均衡/画质” | 三档编码模式选择 | `encoder` 未传入 `export_video` settings，后端固定 `libx264 veryfast crf20` | 三档输出码率和画质完全一样，只是按钮高亮变了 |
| C-03 | 视频背景（6 个预设 + 上传视频） | 选视频背景得到动态背景 | 6 个预设 `css` 全是静态渐变；上传视频也只创建静态渐变项（`EditorView.vue:664`） | 预览和导出全是静态背景，上传的视频文件根本没被用作背景播放 |
| C-04 | 预设渐变 / 壁纸导出 | 预览选好看的渐变背景，导出应有同样背景 | `exportBackground` 只认 `#RRGGBB` 纯色，非 Hex 一律回退 `#dbe7ff`；预设项不写 `background_image` | 导出背景变成统一浅蓝色，与预览完全不同 |
| C-05 | 背景模糊 `sceneBlur` | 期望虚化壁纸背景 | 后端只模糊 `color` 纯色（视觉无变化），有 `background_image` 时忽略 `blur` | 滑块完全无效 |
| C-06 | 裁剪 `crop` 控件 | 期望裁掉录屏画面上下左右多余部分 | 预览 `clipPath` 作用在背景层 `.scene-backdrop`；导出代码不处理该参数 | 预览裁错对象，导出完全不裁 |
| C-07 | 四边独立留白 / 阴影深度 | 期望上下左右独立留白、调整阴影深度 | 只传单一 `padding`；`shadow_depth` 传了但后端 `main.rs` 从未读取 | 独立留白和阴影深度调节无效（阴影固定 sigma=14、偏移+10/+14） |
| C-08 | 模糊遮挡标注（Blur / Mask） | 给密码、姓名、邮箱打码 | 画 `rgba(120,130,145,0.72)` 半透明灰块（固定白边框），不模糊也不像素化底层像素，导出同样只是叠这张 PNG | **高隐私风险：打码区域细节仍可辨认，不能用于任何敏感信息脱敏** |
| C-09 | 标注图片预览 / 标注淡入淡出 | 预览看到图片标注与柔和出入场 | 预览传 `imageEl=null` 不画图片；所有标注预览有 0.2s 淡入淡出但导出中点静态 PNG | 图片“预览无、导出可能有”；动画在成片里全部变成硬切静态 |
| C-10 | 字幕高级样式（字体、对齐、X/Y、行数） | 检查器选字体、对齐、行列数、X/Y 位置 | `drawCaption` 写死微软雅黑、水平居中 `cx=W/2`、按 `bottom` 定位、背景框固定 86% 屏宽、忽略 `lines` | 用户在右侧改半天参数，字幕画面几乎不变（仅字号、文字色、底色、透明度、动画预览会变） |
| C-11 | 片段音量与静音预览 | 调低音量或静音后在预览里试听确认 | 预览 `<video>` 标签未绑定 `:volume` / `:muted` | 预览声音始终原样播放，只能导出后才能听到效果 |
| C-12 | `Ctrl+S` 保存录制派生项目 | 保存当前剪辑进度 | `saveCurrentTimeline` 只在 `customProjects` 找 `currentProject.id`，找不到 `rec:<assetId>` 却仍清掉 `timelineDirty` | **最危险的静默丢稿：提示已保存，刷新后时间轴和字幕修改全部丢失** |
| C-13 | 自动保存 `autosave` / 崩溃恢复 `crashRecovery` 等开关 | 设置页开关持久化保存 | 只写 localStorage `recordly:toggles`，业务代码不读取（连带 `countdown`、`hardwareAccel`、设置页 `mic` 开关均空转；`cameraPipEnabled` 同理） | 用户以为开了保护，实际没保护 |
| C-14 | 语言切换与启动行为下拉 | 切换英文/日文界面、开机后进入新建项目 | 分别只写 `recordly:lang`、`recordly:startup`；无 i18n 库，`readInitialView` 也不读 startup | 重启后界面和启动行为都不变 |
| C-15 | 快捷键 `Ctrl+Shift+M` 与录制标记 | 按 Ctrl+Shift+M 暂停/继续；点录制标记后期用于缩放 | 无 Ctrl+Shift+M 代码；`trayMode` 下裸按 `m` 调 `addMark` 只写内存 `marks` | 快捷键提示错误；标记不进入 `.cursor.json` 也不产生缩放段 |
| C-16 | 鼠标轨迹追踪开关 | 关闭后录制不带光标轨迹 | `mouseTrackOn` 未传给后端，后端永远采样；只要 sidecar 存在、导出 `showCursor` 开着就画光标 | 开关不控制实际录制轨迹 |
| C-17 | 分享链接 `createShareLink` | 生成链接发给别人在线观看 | 只生成 `'https://record.ly/s/' + 6位随机字符串`，零网络上传 | **100% 无效死链，且冒用原版官方域名** |
| C-18 | 首页“环境检测”卡片 | 显示本机真实环境状态与一键重测 | 写死 FFmpeg 7.0.2、nvenc 可用、ffprobe 就绪、WGC、系统回环可用；重测按钮无 `@click` | 误导用户对硬件编码和系统回环支持情况做判断 |
| C-19 | 存储目录选择 / 缓存目录打开 | 改存储位置、打开缓存目录 | `choose_storage_folder` 丢弃返回值；`open_storage_folder('cache')` 因为 `kind != 'projects'` 打开 `videos_dir` | 存储位置改不了；点“缓存目录”打开的是录像目录 |
| C-20 | 轨道“可见/静音/锁定”按钮 | 锁定缩放轨或隐藏摄像头轨 | 三个按钮均未绑定 `@click` | 纯装饰图标，点了没反应 |

---

## 11. 数据格式、录制产物与跨软件互操作性

### 11.1 `.recordly` 工程文件兼容性：扩展名相同，内容互不相通

| 维度 | 上游 `.recordly`（v2 / v3） | Rust `.recordly`（`format: 'recordly-rust'`） |
| --- | --- | --- |
| 标识与版本字段 | 版本化工程 schema（v2 / v3，v3 增加 alternate captions、语言元数据、精确片段端点、overlay motion 字段），以 `projectId`、路径与库根目录管理 | 顶层写死 `format: 'recordly-rust', version: 1`，导入时强校验 `format` 字符串不等即抛错 |
| 时间单位 | 毫秒整数（`startMs`、`endMs`、`sourceStartMs`、`timeOffsetMs`，见 MCP README “Times are milliseconds”） | **秒（浮点数）**：`start`、`end`、`trimStart`、`trimEnd`、`duration` |
| 片段结构 | `ClipRegion`（`sourceStartMs`、`speed`、连续紧凑打包后的 timeline `startMs/endMs`）+ 独立的 `TrimRegion`（红区删除）、`SpeedRegion`、`ZoomRegion`、`AudioRegion`、`AnnotationRegion`、`CaptionCue` | 顺序 `clips` 数组（每个元素自带 `path, duration, width, height, trimStart, trimEnd, speed, muted, volume`）+ 独立前端数组 `captions` / `annotations` / `zooms`（内部字段名 `focusX/focusY/amount` 而非上游 `focus/depth`） |
| 光标 / Webcam / 场景 | `CursorVisualSettings`、`WebcamOverlaySettings`（含 sourcePath、shape、cropRegion 等）、`wallpaper` / `backgroundBlur` / `padding` 对象 | 保存/导入函数只处理 timeline/overlays/zooms/publish 的部分字段（连 `sceneImages`/`cursorCfg` 都不全存） |
| 媒体文件存放 | 工程 JSON 与媒体分离（`.recordly` 存引用与剪辑信息；工程放 Projects 目录、素材放 Recordly-Media / recordings 目录），路径失效走 relink | 录像复制/保存在 `%LOCALAPPDATA%\com.recordly.rust\videos\`，`import_video` 会再复制一份进该目录；工程 JSON 里直接存本机绝对 `path` |
| 跨软件打开结果 | 上游编辑器遇到 `format: 'recordly-rust'` 不会识别为合法上游工程 | Rust 导入函数遇到上游工程（无 `format === 'recordly-rust'`）直接抛错拒绝 |

**结论**：两者 `.recordly` **没有任何直接互操作能力**。如果用户希望迁移，必须写专门的转换器把上游的毫秒字段、`ClipRegion` 源坐标系、`ZoomRegion.focus/depth`、`AnnotationRegion` 类型名（`figure` vs `arrow`）和秒单位做双向映射，工作量不小。

### 11.2 录制视频与附属媒体产物互通性

- **Rust 录出的 MP4 → 导入原版编辑器**：Rust 录制输出标准 H.264 (`libx264`) + AAC MP4（`yuv420p` + `+faststart`），上游编辑器作为普通视频文件**可以导入剪辑**。但 `.cursor.json` sidecar 是 Rust 私有格式（`CursorMeta { version:1, width, height, points, clicks }`），**原版不认识它**——导入原版后只能作为“普通无轨迹视频”使用（无原版光标平滑重绘、无系统光标形状切换；若只有系统捕获光标内嵌则另论，而 Rust `draw_mouse=0` 源片里本来就没有光标！这意味着 **Rust 录的视频一旦脱离自己的 `.cursor.json` 拿到别的软件里播放或导入原版，画面里将完全没有鼠标指针**）。
  - 这一点非常关键，单列强调：**Rust 版录出的 MP4 裸文件本身不含光标画面**（依赖后期导出叠加），直接把 `%LOCALAPPDATA%\com.recordly.rust\videos\` 里的原始 MP4 发给别人或用别的播放器看，**看不到鼠标移动和点击**，除非先用 RustRecordly 导出一次合成光标轨道。原版原生录制器通常根据模式也分离/内嵌光标，但至少提供原生轨道叠加与系统光标捕获保护说明。
- **原版原生录制产物 → 导入 Rust 编辑器**：原版原生录制往往拆成主视频 + 麦克风 sidecar + 系统音频 sidecar + 摄像头 sidecar + 会话元数据。Rust `import_video` 只能挑单个 `.mp4/.mkv/.webm` 文件复制进来，**分轨音频只能带进主容器里的那一轨（麦克风/系统声分轨信息丢失），摄像头 sidecar 无法关联叠加**，`.recordly` 工程文件也无法读取。

---

## 12. 旧版差异文档（旧 `05`）与历史说法勘误表

下表逐条纠正旧 `doc/05-与GitHub原版功能差异分析.md`（2026-12-18 版，审计期间已被外部删除，但其 Git HEAD 版本及引用结论仍可能影响团队认知）和早期 README 中的过时/错误说法：

| 旧说法 / 历史文档表述 | 当前源码核实结果 | 处理建议 |
| --- | --- | --- |
| 对比路径为 `E:\develop\recordly-windows` 与 `E:\develop\rust-recordly`（基准日期 2026-12-18） | Rust 工程实际位于 `D:\Devleop\code\pythonCode\RustRecordly`（HEAD `217514f` + 大量未提交改动）；上游审计基线为 `webadderallorg/Recordly` `58d2c41`（2026-12-24） | 所有差异以本文 §0 基线重算 |
| “暂停 / 继续录制未实现”（或列为待补） | **已实现**：分段 MP4（`-part<n>.mp4`）+ `SessionClock` 排除暂停时长 + `concat`（先流复制后重编码兜底）+ 原生悬浮条与 Tauri 命令双层入口；`doc/README.md` 也有历史安装版实测记录 | 从“未实现”改为“已实现（分段拼接方案）”，补充长暂停拼接时间基与 100ms 回拨的技术限制说明 |
| 旧 `05` 第 3 节写“字幕/标注/缩放未烧录”，同文第 5 节又写“已补齐字幕/缩放烧录” | 自相矛盾。真相分三层：① **缩放与光标/点击特效确实真实烧录**（`zoompan` + `qtrle` 透明轨道 overlay）；② **字幕/标注也会叠进成片**，但是每项**只取中点静态 PNG** 按时间 `enable='between(t,...)'` 叠加，动画全丢；③ 标注的图片预览与导出行为相反、模糊遮挡只是半透明灰块 | 不再用简单的“支持/不支持”二分法，改用本文 §6.4 的一致性矩阵描述 |
| “编码质量 UI 预留/未生效”笼统带过 | 必须区分录制与导出：**录制页**画质档位真实控制 CRF 18/23/28；**导出页**“快速/均衡/画质”三档确实无效（固定 `libx264 veryfast crf20`） | 分开陈述，避免误改后端 |
| “悬浮条是独立 WebView 窗口（`recorder-bar`）”或围绕 `FloatingRecorder.vue` 分析悬浮条 | 当前实际运行的是 `bar.rs` 原生 Win32 GDI 悬浮条（4 按钮，`WDA_EXCLUDEFROMCAPTURE`），`RecorderBarApp.vue`/`FloatingRecorder.vue` 是旧方案未清理的死代码 | 以 `bar.rs` 为准描述悬浮条能力，清理或标注旧 WebView 残留 |
| 未覆盖 `.cursor.json`、8 款光标皮肤、点击回弹、点击聚类自动缩放 | 当前工作区新增 `cursor.rs`（1312 行）与 `stores/cursor.js`（732 行，均尚未 `git add`）已实现上述能力 | 补充进本文 §5.1 / §5.2，同时注明“依赖 sidecar，旧录像无轨迹”和“自动缩放会覆盖手动缩放” |
| 光标点击缩放（`click_zoom`）若被理解为画面缩放 | 后端 `CursorPose.scale` 缩放的是**光标精灵自身大小**，画面缩放仅由 `zooms` 控制 | 本文已明确更正 |
| 未提及扩展市场已被禁用 | 原版自 v1.4.0 起已禁用扩展安装与 Marketplace（`EXTENSIONS.md`） | 不再把“扩展生态”列为原版现行优势 |
| 原版语言数为 13 种 | 当前为 **14** 个语言目录（`locales/` 实测），英文 15 个 namespace 共 **2,132** 个叶子键 | 已更新 |
| 原版导出“基于 WebCodecs/FFmpeg”笼统描述，未覆盖原生 GPU 路由与回退 | 当前原版已有 macOS Metal、Windows GPU 导出、NVIDIA CUDA compositor、原生静态布局导出、WebCodecs 与现代多路由回退/健康度记忆机制，且正在专门修导出内存问题（HEAD PR #1499） | 以本文 §6.1 架构描述为准 |
| 原版缺少或不强调 AI Agent、Redact、预览代理、字幕多语言轨、桌面许可证 | 这些均已是当前源码中的重型模块（`services/recordly-mcp`、`VisionMasks.swift`、`tracking.ts`、`preview-proxy`、`desktopLicense.ts`） | 已新增 §8.2、§5.4、§5 与 §8.1 专节详述 |

---

## 13. 面向完整目标的分优先级改进路线图

以下阶段是交付顺序，不是功能取舍：P0～P3 均属于已确认目标。云分享永久排除；本地 MCP 则属于必做能力，但应在工程保存、权限和渲染语义可靠后接入，避免自动化放大丢稿与误操作风险。

### P0 — 止血：修复数据丢失、隐私泄露、参数报错与欺诈性 UI（建议最先做，工作量小、收益极大）

1. **修帧率字符串 bug**：
   - `RecordView.vue:171` 改为 `v-for="f in [30, 60, 120]"`（数字字面量数组），或 `@click="fps = Number(f)"`，确保 `fps` 始终是 Number。
   - 同时后端 `start_recording` 入参反序列化加防御性兼容（或在 `api.js` 统一 `Number(fps)`）并给出清晰报错。
2. **把未跟踪核心文件纳入 Git**（防止误删）：`git add src-tauri/src/bar.rs src-tauri/src/cursor.rs frontend/src/stores/cursor.js`（以及 `ConfirmDialog.vue`、`ScrubInput.vue` 等真实依赖的新组件）并提交一个工作基线 commit。
3. **修复 `rec:` 项目假保存与自动保存**：
   - 修改 `project.js` `saveCurrentTimeline`：当 `currentProject.id` 不在 `customProjects` 时，**自动创建一条持久化项目记录**（保留 `sourceAssetId` 关联，同时将项目 ID 固化为真实 `p-...` 并迁移 `currentProject.id`），或建立独立的按项目 ID 索引的 `savedTimelines` localStorage 表，让 `openProject` 优先读取它。
   - `saveCurrentTimeline` 持久化范围补齐 `captions`、`annotations`、`zooms`、`cursorCfg`、`scene` 与完整 `publish` 设置；只有真正写入成功才允许清 `timelineDirty`。
   - 让 `SettingsView` 的 `autosave` 开关真正驱动防抖/定时自动保存；未实现前隐藏该开关，禁止“假保护”。
4. **移除或明确禁用虚假结果展示**：
   - 删除或禁用 `createShareLink` 的假链接生成，UI 改成明确文案“本产品不提供云分享，请导出 MP4 后手动分发”，**绝不能再用 `record.ly` 官方域名拼随机串**。
   - `HomeView.vue` `envItems` 改为真实调用 `ffmpeg_status`（显示真实 8.1.2 版本）、`list_audio_devices`（显示真实麦克风数量）并注明 `ddagrab`（DXGI 桌面复制）与“不支持系统回环/无 NVENC 编码”；给“重新检测”绑上真实刷新函数。
   - 修正 `choose_storage_folder` 让它持久化自定义存储目录（并让 `list_recordings`/`import_video` 使用它），或隐藏该按钮；修 `open_storage_folder` 对 `'cache'` 真正打开 `cache_dir()`。
5. **修隐私遮挡与标注面板不可达**：
   - 先修 `EditorView.vue` `showInspector` 与 `leftTab` watcher：允许 `selectedOverlay` 为 annotation 类型时显示检查器；在标注工具栏或检查器把图片上传接通，把标注列表/时间条加进时间轴或左侧面板（否则没法选中删除多个标注）。
   - **真模糊实现**：最低成本方案是在后端 `run_export_inner` 中对 `type='blur'` 标注不使用 PNG 叠加，而是生成对应的 FFmpeg 区域模糊滤镜（裁剪原画面 `[main]crop=w:h:x:y,boxblur=...` 或 `pixelize` 后再 `overlay=x:y:enable=...` 回主画面），预览端用 Canvas `ctx.filter = 'blur(...)'` 配合离屏绘制该区域底层画面或 CSS `backdrop-filter: blur(...)`（注意在 `<video>` 上方真正模糊像素）。在修好之前，UI 上必须把该工具改名为“半透明提示框（非安全打码）”并加红字警告。
6. **导出参数断链接通与取消能力**：
   - `encoder` 真正映射到 x264 preset / CRF（例如快速 `veryfast crf 23`、均衡 `medium crf 20`、画质 `slow crf 17`），并把 `quality` 概念与录制 CRF 区分清楚。
   - 预设背景导出：对渐变预设用 FFmpeg `gradients` 滤镜或前端离屏 Canvas 导出一张 1920×1080 背景 PNG 作为 `background_image`（最省事且保证预览与导出像素级一致！）——**同理，把用户选的所有静态场景背景统一先渲染成一张 PNG 传给后端，能一次性解决渐变、壁纸、多色自定义渐变不一致问题**；`blur` 改为对 `background_image` 的 `boxblur/gblur` 生效（纯色无 blur 滑块）。
   - 修奇数分辨率：`startExport` 和 `run_export_inner` 统一把输出 `width`/`height` 向下取偶。
   - 导出取消：后端 `AppState` 保存当前导出 `Child` 句柄（或 PID），新增 `cancel_export` Tauri 命令执行优雅终止/强杀并清理临时 `.mov` 与不完整输出文件；前端导出进度条加“取消”按钮。
   - `prepareOverlays` 失败时不要只 `console.warn` 静默继续导出（会丢字幕），应返回错误让用户选择重试或确认不带字幕导出。
7. **清理快捷键与文案误导**：改设置页 `Ctrl+Shift+M` 文案为真实快捷键（或补实现）；修 `App.vue` 裸按 `m` 判断和录制页标记持久化；把“Windows Graphics Capture”文案改成真实的 `DDAGrab (DXGI Desktop Duplication)`。

### P1 — 追平单机剪辑核心体验（让已有代码真正好用）

1. **接通区域录制与显示器选择**：`tray.js` 接收并传递真实 `regionEnabled`、`region`、`display`；开发一个半透明全屏选框 overlay 窗口用于框选区域；在录制页放显示器下拉（调用 `list_displays`）。
2. **接通 `.recordly` 文件入口与真原子保存**：在编辑器菜单和 `OpenView` 加“导出/导入工程文件”按钮调用已有的 `exportProjectFile` / `importProjectFile`；后端保存改为先写同目录唯一临时文件再覆盖重命名（Windows 下使用 `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` 或 Rust `tempfile::NamedTempFile::persist` 覆盖语义），避免先删后改名窗口期。最终应对齐上游 `.recordly` v2/v3 的读取、迁移与兼容导出，并覆盖毫秒/秒时间单位、片段源坐标、缩放焦点和各图层字段映射；完成兼容前必须在 UI 明确提示当前限制，不能用仅修改扩展名代替真实兼容。
3. **时间轴交互补课**：
   - 给 `zoom` 和 `caption` 块加拖拽移动与左右拉伸手柄（拖动中实时改 `start/end` 并限制 `end > start`）；把 `moveClip` 接到片段拖拽排序上；加 8px 屏幕边界吸附。
   - 轨道左侧“可见/静音/锁定”三个按钮要么接真实状态逻辑，要么先删掉不画；片段右键菜单（静音、复制、分割、删除、前移/后移）。
   - 扩大 `editor.js` 撤销栈快照范围到 `{ clips, captions, annotations, zooms }`，覆盖字幕/标注/缩放的增删改。
   - 把中段区间删除（红区 Trim 或简单的“删除播放头选中片段并合拢”引导）、按区间变速（基于 `splitClipAt` 三段分割的自动化封装）和片段合并（合并相邻同源连续片段）做出来——**基于现有顺序 `clips` 数组模型，这三项不需要推翻后端 `concat` 架构就能实现**，投入产出比很高。
4. **预览=导出对齐（核心准则：让预览和导出共用同一份渲染输入）**：
   - 字幕：修 `drawCaption` 读取 `style.font`、`style.align`、`style.maxWidth`、`posX`（映射到 `bottom` 或统一垂直锚点）、`lines` 行数限制；背景框宽度改为 `max(measureText(line))` + 左右内边距（不再固定 86% 宽）；`previewCanvas` 尺寸改为按当前导出目标宽高比动态设置（不要写死 1280×720）。
   - 预览 `<video>` 绑定当前片段的 `:muted="currentClip.muted"` 与 `:volume="currentClip.volume"`（监听片段切换同步更新）。
   - **动态字幕/标注导出方案**：复用现成的光标 `qtrle` ARGB 透明轨道管线——在 Rust 或前端 OffscreenCanvas 中按帧（或按动画区间每帧、静态区间复用帧）生成字幕/标注透明轨道，替代“每项中点一张静态 PNG”。更轻量的折中方案是：动画区间的字幕按 fps 切分成小片段序列或导出 WebM alpha，但直接扩展 `qtrle` 多图层轨道只需改 `cursor.rs` 类似的帧循环绘制逻辑，技术风险最低。
   - 缩放：统一预览与导出的重叠处理策略（建议后端不要在 `normalize_zooms` 静默推后用户重叠区间，或在前端添加缩放时就禁止重叠/自动挤开并明示，保持单一事实源）；预览 `zoomStateAt` 的 fps 参数传入当前发布面板选择的 fps 而非写死 30；修正自动缩放“重新生成覆盖全部手动缩放”的行为（改为只添加非重叠建议段或提供“合并/替换”二选一确认）。
5. **接通已有闲置后端命令**：把 `rename_recording` 接到素材卡片重命名按钮；把 `list_audio_devices` 接到录制页麦克风下拉框（`tray.js` 传 `micDevice`）；把 `reveal_path` 接到素材右键“在文件夹中显示”；把 `pick_video` 的扩展名支持同步到 `import_video`（若 FFmpeg 能解码 mov/avi 就允许导入）；清理或路由好 WebView 悬浮条残留代码避免误维护；清理 `find_ffmpeg` 里的 `E:\develop\...` 硬编码路径。
6. **修素材库逻辑**：把 `activeCollection` 作为 prop 传给 `<AssetLibrary>` 真正过滤列表；后端 `list_recordings` 返回文件字节大小用于计算真实总占用空间；导入外部录像时提供“引用原文件还是复制进库”的选项，并为外部引用文件实现真实 `missing` 状态与重定位。

### P2 — 平台与高级本地能力（全部属于已确认的最终范围）

1. **跨平台领域模型与系统适配层**：把采集会话、光标遥测、设备枚举、媒体 sidecar、工程、时间轴和导出任务定义为跨平台共享模型；将 Windows 专用的 `ddagrab`、Win32、路径和进程操作移入平台适配实现。macOS 接入 ScreenCaptureKit / Vision / Metal 等系统能力，Linux 同时覆盖 X11 与 Wayland Portal，不能用同一套 Windows 参数假装支持。
2. **系统声音与麦克风独立音轨**：Windows 使用 WASAPI Loopback，macOS/Linux 使用各自原生或系统门户能力采集系统声音；麦克风与系统声保存为独立 sidecar，预览和导出按 `Source Mic` / `Source System` 独立调音、静音、归一化和混合。
3. **窗口、区域与多显示器采集**：Windows 增加 WGC 窗口采集，macOS 使用 ScreenCaptureKit 窗口源，Linux 按 X11 / Wayland 能力选择窗口或由 Portal 引导用户选源；区域坐标、DPI、多显示器和后台窗口限制必须在 UI 与工程中保持明确语义。
4. **摄像头采集与后期叠加**：三平台提供可用摄像头枚举、权限状态和独立录制轨；编辑器支持位置、自定义坐标、裁剪、形状、镜像、圆角与阴影，预览和导出共用同一 Webcam 图层模型。
5. **硬件加速与多路由导出**：按平台提供真实可用的 GPU 合成/编码路径，并保留 FFmpeg 软件兜底；建立路由健康度、失败原因、自动降级和取消清理机制。硬件不可用时显示实际路由，禁止再展示固定“NVENC 可用”等假状态。
6. **本地 ASR 与完整字幕轨**：接入 Whisper base/small 与 Parakeet v3，提供模型下载、删除、进度、语言、自定义运行时/模型路径和离线推理；补齐词级时间戳、多语言字幕轨、逐词样式、字幕拆分合并和同名 SRT/VTT sidecar。
7. **缩放与光标物理模型升级**：引入弹簧阻尼、独立出入时长、五种缓动、连续运镜、运动模糊、Auto/Manual 焦点和运镜预设；记录并应用系统光标形状，支持光标缩放联动、闲置隐藏细参和左/中/右键独立特效。
8. **国际化、快捷键与自动更新**：提供原版基线的 14 种语言及键完整性检查；快捷键由统一注册表驱动并支持自定义；三平台接入签名更新、稳定/实验通道、自动下载、延迟安装、跳过版本与指定版本安装。更新和模型下载不得成为核心离线创作的前置条件。
9. **本地 MCP / CLI 与脚本演示**：提供本地 stdio MCP 和 CLI，覆盖工程生命周期、后台编辑、检查点、审阅/回滚、时间轴/字幕/音频/效果编辑、录制控制、异步导出与取消、抽帧/拼图/画面检查及脚本演示录制。所有连接使用独立令牌和细粒度权限，媒体路径与请求类型必须校验；云分享工具不实现。
10. **隐私脱敏与平台差异**：三平台都提供真实模糊、像素化和纯色遮挡；macOS 对齐 Vision 自动检测与跟踪。Windows/Linux 若扩展 OCR 或人脸检测，应作为单独增强能力验收，不把原版 macOS 专属能力伪称为三平台现成能力。
11. **许可证、品牌与分发合规**：明确自身许可证，区分“功能对齐”与“复制上游代码/资产”；补充 FFmpeg 对应许可、源码获取说明和构建脚本，处理上游 AGPL 与品牌边界，不使用官方 `record.ly` 域名生成任何链接。

### P3 — 全平台验收与持续对齐

1. **平台功能矩阵**：每个功能标记 Windows / macOS / Linux 的原版行为、当前实现、目标状态和平台限制；发布前不存在“UI 可点但无效果”或伪造检测数据。
2. **端到端与黄金帧**：三平台分别跑通录制 → 保存/重开 → 编辑 → 预览 → 导出；相同工程和时间点使用 golden-frame、时长及音轨断言验证预览与导出一致性。
3. **工程兼容与故障注入**：使用上游 v2/v3 真实夹具验证导入、迁移和导出；在保存、崩溃恢复、自动保存和导出取消过程中验证旧工程不丢、临时文件可清理、dirty 状态不假清除。
4. **本地 AI 与自动化安全**：ASR 推理断网可运行；MCP 的只读、编辑导出、录制和完整权限分别通过允许/拒绝测试，路径逃逸、无效令牌和云分享请求必须失败。
5. **发布与边界**：三平台安装包和更新包通过签名、通道与指定版本安装测试；无账号、云分享、评论、订阅和许可证门控入口，核心创作链路断网可用。原版后续变化通过新的固定 commit 差异审计纳入，避免使用移动目标验收。

---

## 14. 附录：证据索引、统计口径与未验证边界

### 14.1 Rust 版关键源码证据索引（基于 2026-12-25 06:59 工作区快照）

行号对应当前未提交工作区快照，后续编辑会漂移；建议以“文件 + 函数/符号名”二次定位。

| 模块 | 文件路径（相对 `D:\Devleop\code\pythonCode\RustRecordly`） | 关键位置 / 符号 |
| --- | --- | --- |
| Tauri 窗口与打包配置 | `src-tauri/tauri.conf.json` | `version: 0.2.0`、主窗口 1280×820 / 最小 1024×680、`decorations: false`、NSIS targets、`tools/ffmpeg.exe` 资源映射、`assetProtocol.scope` C–F 盘、`csp: null` |
| 权限声明 | `src-tauri/capabilities/default.json` | 声明窗口 `["main", "recorder-bar"]`（配置里只有 `main`） |
| 数据目录与 FFmpeg 路径 | `src-tauri/src/main.rs` | `DATA_DIR` 在 setup 设为 `app_local_data_dir()`（`%LOCALAPPDATA%\com.recordly.rust`）；`find_ffmpeg`（79–104）含 `E:\develop\recordly-windows\...` 残留 |
| 录制 FFmpeg 参数 | `src-tauri/src/main.rs` | `ffmpeg_args`（205–273）：`d3d11va` + `ddagrab draw_mouse=0` + dshow 麦克风 + `hwdownload,format=bgra` + `libx264 veryfast crf 18/23/28` + AAC 128k + `+faststart`（不加 `-shortest`） |
| 启动重试与优雅停止 | `src-tauri/src/main.rs` | 启动阶梯与重试（275–483）、`stop`（485–530，写 `q` 等 10s 后 `taskkill`）、`concat_segments`（593–634）、`RecordingSession`（637–773） |
| 项目与录像命令 | `src-tauri/src/main.rs` | 媒体探测/缩略图/导入/删除（912–1377）、`rename_recording`（无前端调用）、`save_project_file` 等（1197–1247）、`open_storage_folder`（1352–1367）、`choose_storage_folder`（1370–1377） |
| 录制启动与状态 | `src-tauri/src/main.rs` | `start_recording`（1436–1590，fps/region/display/countdown/mic）、`RecordingState` 轮询与 `stopping` 保护（1907–1985） |
| 诊断与自测 | `src-tauri/src/main.rs` | `ffmpeg_status`、`diagnose_recording`（1650–1831）；自测模块与环境变量（2723–3069）；`#[test]` 共 7 个 |
| 导出管线 | `src-tauri/src/main.rs` | `Clip` / `OverlayItem` / `ExportSettings`（2030–2112）、`run_export_inner`（2114–2493）：补静音与多级 `atempo`（2209–2245）、`geq` 圆角（2265–2284）、`zoompan`（2286–2295）、纯色 boxblur 与固定阴影（2297–2327）、静态 PNG `overlay`（2329–2338）、`qtrle` 光标轨道（2340–2398）、GIF `palettegen`（2404–2419）、MP4 硬编码 `libx264 veryfast crf20`（2419–2435）、`-shortest`（2439） |
| 悬浮条与托盘 | `src-tauri/src/main.rs`（2495–2721）与 `src-tauri/src/bar.rs`（953 行，未跟踪） | `show_recorder_bar`（2531 附近，调 `bar::show`）、`hide_bar_and_show_main`、`CloseRequested` 拦截、Tauri 托盘菜单；`bar.rs` 原生 Win32 GDI 400×80 条、`WDA_EXCLUDEFROMCAPTURE`、4 按钮 Layout、`RECORDLY_BAR_DEMO` |
| 光标与缩放导出内核 | `src-tauri/src/cursor.rs`（1312 行，未跟踪） | `SessionClock`（74–134）、`zoompan_filter`（369–390）、`normalize_zooms`（343–366）、`sample_pos` 与 `click_zoom` 包络（480–533）、`CursorRenderConfig` 默认值（537–580）、`draw_click_effect_progress`（704 起）、`render_cursor_track`（883–1115） |
| 编辑器片段与导出状态 | `frontend/src/stores/editor.js`（402 行） | 撤销快照（41–46，仅 clips）、`addAssetClip`（100–133）、`trimClip`/`changeSpeed`/`changeVolume`/`splitClipAt`/`moveClip`/`duplicateClip`、`serializeTimeline`（289）、`RESOLUTIONS` 与 `startExport`（308–402，不含 `encoder`、不含四边独立留白） |
| 字幕/标注绘制与叠加 | `frontend/src/stores/overlays.js`（317 行） | `drawCaption`（131–187，忽略 font/align/posX/lines，背景框固定 `maxW`）、`drawAnnotation`（199–229，blur 半透明灰块）、`drawArrow`（231–257，4 向固定线宽 8）、`renderPreview`（260–268，图片传 null）、`prepareOverlays`（275–308，中点静态 PNG）、`zoomItemsForExport`（310–317） |
| 光标配置与自动缩放 | `frontend/src/stores/cursor.js`（732 行，未跟踪） | `DEFAULT_CFG`、8 款 Canvas 光标精灵、点击聚类自动缩放（498–590）、预览 `zoomStateAt(...,30)` 与光标预览（603 附近）、`cursorItemsForExport`（708–732） |
| 编辑器页面与模板绑定 | `frontend/src/views/EditorView.vue`（2046 行） | `showInspector` 与 `watch(leftTab)`（303–308）、场景预设与上传视频（~630–670）、移动片段无调用、轨道三按钮无 `@click`（1618–1620）、视频 trim 手柄（1637–1639）、预览 `<video>`（1384–1386，无音量绑定）、固定 1280×720 `previewCanvas`（1395）、标注检查器模板（1528–1554）、假分享 `createShareLink`（959–961）、`exportProjectFile`/`importProjectFile`（858–898，模板无按钮）、导出不可取消（938–939） |
| 录制与状态控制 | `frontend/src/stores/tray.js`、`frontend/src/views/RecordView.vue`、`frontend/src/App.vue` | `tray.js` `fps`（34）与硬编码录制参数（117–151）；`RecordView.vue` 帧率字符串 bug（171）、`mouseTrackOn`、`marks`、禁用的窗口/系统声/摄像头按钮与 WGC 文案；`App.vue` `m` 键标记（134–136）、`readInitialView`（34–39） |
| 项目与素材库状态 | `frontend/src/stores/project.js`、`assets.js`、`LibraryView.vue`、`components/AssetLibrary.vue`、`HomeView.vue`、`SettingsView.vue` | `saveCurrentTimeline`（`project.js:88–100` 只查 `customProjects`）、`openProject` 空时间轴回退（116–122）；`assets.js` `size:'—'` 与 `status:'ready'` 写死；素材集 ref 隔离；`HomeView.vue` 假 `envItems`（16–21，重测按钮 143 无 click）；`SettingsView.vue` 假 toggles、`Ctrl+Shift+M` 文案（284） |

### 14.2 上游关键源码证据索引（相对 `.cache/Recordly-upstream`）

| 领域 | 文件 / 目录 |
| --- | --- |
| 总览、许可与扩展状态 | `README.md`（80–150 行功能与 AGPL 说明）、`README.zh-CN.md`、`LICENSE.md`、`EXTENSIONS.md`（5 行禁用说明）、`THIRD_PARTY_NOTICES.md` |
| 构建与原生模块清单 | `package.json`（version `2.0.0`、`build:platform-native-helpers` 系列脚本、electron/react/pixi/mediabunny 等版本）、`docs/ffmpeg-distribution.md`、`docs/microsoft-store.md` |
| 原生采集与平台 | `electron/native/ScreenCaptureKitRecorder.swift`、`ScreenCaptureKitWindowList.swift`、`SystemCursorAssets.swift`、`MetalVideoExport.swift`、`VisionMasks.swift`、`electron/native/wgc-capture/`、`windows-capture/`、`nvidia-cuda-compositor/`、`cursor-monitor/`、`portal-cursor/`、`electron/ipc/capturePickerSources.ts`、`captureSelection.ts`、`electron/main.ts`（`createTray` 842–876 行） |
| 录制控制、光标与权限 IPC | `electron/preload.ts`（155 个字面量 `invoke` channel）、`electron/ipc/cursor/`（`monitor.ts`、`bounds.ts`、`interaction.ts` 等）、`src/lib/hudCaptureProtection.ts` |
| 时间轴与片段模型 | `docs/timeline-sequence.md`（连续序列、8px 吸附规范）、`src/components/video-editor/types.ts`（`ClipRegion`/`ZoomRegion`/`SpeedRegion`/`TrimRegion`/`AudioRegion`/`AnnotationType`/`WebcamOverlaySettings`/`CursorVisualSettings`/`AutoCaptionSettings`）、`clipSequence.ts`、`clipMerge.ts`、`audio/audioTypes.ts`（`SOURCE_AUDIO_NORMALIZE_GAIN`） |
| 历史、工程文件与库 | `editorHistory.ts`、`editorHistoryPersistence.ts`、`projectPersistence.ts`、`electron/ipc/project/`（`manager.ts`、`atomicSave.ts`、`portableProject.ts`、`relinkRecording.ts`、`renameLibraryProject.ts`、`trashProjects.ts`、`libraryDeletion.ts`） |
| 标注、跟踪与 Redact | `AnnotationSettingsPanel.tsx`、`annotationTools.ts`、`annotations/tracking.ts`、`MaskPicker.tsx`、`AutoMask.tsx`、`annotationMotion.ts`、`hooks/agentEffects.ts`、`src/lib/exporter/sourceRedaction.ts`、`videoBlurFilters.ts`、`src/components/video-editor/AddCustomFontDialog.tsx`、`src/lib/customFonts.ts` |
| 字幕与 ASR | `electron/ipc/captions/generate.ts`、`parakeet.ts`、`parser.ts`（`parseSrtCues`）、`output.ts`、`segment.ts`、`silence.ts`、`audioCandidates.ts`、`src/components/video-editor/captionTracks.ts`、`captionPresets.ts`、`captionFonts.ts`、`electron/ipc/register/exportCaptionSidecars.ts` |
| 光标资产与交互设置 | `settings.json`（`effects.*` 11 个光标样式 key、7 种点击特效、`perButton`、idleHide 4 参数、`cursorZoomScaling`）、`src/assets/cursors/`、`src/components/video-editor/videoPlayback/cursorPosition.ts`、`cursorIdleVisibility.ts`、`src/components/video-editor/perButtonClickEffects.ts`、`hooks/useCursorTelemetry.ts` |
| 背景与壁纸 | `src/lib/wallpapers.ts`、`wallpaperUpload.ts`（精确图片/视频扩展名表与 HEIC 转码）、`unsplashWallpapers.ts`、`commonsWallpapers.ts`、`desktopWallpaper.ts`、`customGradients.ts`、`WallpaperGlassFilter.tsx`、`WallpaperGlassGrid.tsx` |
| 画幅与导出 | `src/utils/aspectRatioUtils.ts`、`exportDimensions.ts`、`src/lib/exporter/types.ts`（`ExportFormat`/`ExportQuality`/`ExportEncodingMode`/`GifFrameRate`/`GIF_SIZE_PRESETS`）、`exportTuning.ts`、`gifExporterConfig.ts`、`gifOptimization.ts`、`modernVideoExporter.ts`、`exportRouteHealth.ts`、`MetalVideoExport.swift` |
| 云分享与商业授权 | `docs/cloud-sharing.md`、`electron/ipc/cloudShareMultipart.ts`、`growingShareUpload.ts`、`electron/authFlowRelay.ts`、`appLinkRelay.ts`、`electron/desktopLicense.ts`（Ed25519 验签与三副本 SQLite quorum）、`src/types/desktopLicense.ts`、`services/recordly-share/worker/` |
| Agent / MCP 与更新 | `services/recordly-mcp/README.md`、`effects.mjs`、`authorization.mjs`、`server.mjs`、`cli.mjs`、`electron/editorAgent.ts`（kind 白名单与路径/链接数检查）、`src/components/video-editor/hooks/agentEffects.ts`、`src/lib/shortcuts.ts`、`ShortcutsConfigDialog.tsx`、`src/i18n/locales/`（14 语言） |

### 14.3 统计口径与本次未验证事项

1. **IPC 统计口径**：
   - 上游：对 `electron/preload.ts` 正则匹配 `ipcRenderer.invoke('字面量')` 得到 **155** 个去重 channel 名；对 `electron/` 下 `.ts` 正则匹配 `ipcMain.handle('字面量')` 得到 **185** 个字面量（不含动态拼接 channel 和 `ipcMain.on`）。所以这两个数字用于说明模块数量级，不能直接相减当作“功能数量差”。
   - Rust：解析 `main.rs` 的 `tauri::generate_handler![...]` 列表得到 **35** 个注册命令；在 `frontend/src/` 全部 `.vue/.js/.ts` 文件中搜索字面量 `invoke('命令名'`，确认 **27** 个被调用、**8** 个零调用（完整名单见 §1.2）。即使某命令通过变量或字符串拼接间接调用，这 8 个命令在代码全局字符串检索中也没有对应的命令名出现。
2. **测试与运行时验证边界**：
   - 本次运行过的真实二进制只有只读命令 `tools/ffmpeg.exe -version`、`-encoders`、`-filters`（无写入、无录屏副作用）。
   - **未运行** `cargo build` / `cargo test` / NSIS 安装包构建；未运行 `diagnose_recording` 或 `RECORDLY_SELFTEST`；未做 GUI 点击遍历（因此“标注检查器不可达”、“区域按钮 disabled”、“模板无按钮”等结论是依据 Vue 绑定逻辑与 Rust 代码静态推导，但证据链完整闭合）。
   - **未构建或启动上游 Electron 应用**：原版功能结论基于 commit `58d2c41` 的源码、IPC 注册与 i18n 文案交叉印证；对需要官方云端账号、Stripe 付费、Desktop license 收据签名、Unsplash 凭据的服务端线上行为，只确认客户端源码与文档描述的协议与门控逻辑，不保证当前线上配额数字或价格未变（例如“5 个云端录像上限”是 i18n 文案中的提示，自托管实例可以自定义）。
   - 平台特定功能明确区分了 macOS 专属（Vision Redact 自动检测、Metal 导出、原生窗口后台录制等）与跨平台能力（手动模糊标注、本地 MCP 录制控制等），避免把 README 宣传误当成三平台全量一致。

