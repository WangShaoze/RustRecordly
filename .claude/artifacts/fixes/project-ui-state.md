# Bug: 项目保存与打开、删除 UI 状态不一致

> Status: FIXED
> Mode: default
> Severity: functional
> Author: Kimi
> Last updated: 2026-12-27

## Symptom

工程保存尚未完成就清除脏状态，保存失败也不向调用者返回失败；打开失败仍进入编辑器；录制工程删除统计误用 `rec:`，且文案只提示删除视频。

## Expected

保存等待后端完成，失败返回 `false` 并保留 `timelineDirty` 与 `currentProject.dirty`，成功才清除并返回 `true`；仅成功打开项目时导航；`proj:` 删除提示覆盖整个项目目录及全部素材。

## Reproduction

- 命令：在 `frontend/` 执行 `npm test`。
- 测试位置：`frontend/tests/project-ui-state.test.js`。
- 修复前连续 3 次均为 1 通过、6 失败，稳定复现保存状态、失败导航和删除统计问题。

## Hypotheses & diagnosis

| # | Hypothesis | Verdict | Evidence |
|---|---|---|---|
| H1 | 未等待 `invoke` 且无条件清除脏状态导致状态与磁盘结果脱节 | confirmed | 原实现仅给 Promise 添加 `catch`，随后同步清除两个 dirty 标志且无布尔返回值 |
| H2 | OpenView 忽略打开结果并错误识别物理项目 ID | confirmed | `open` 无条件 emit；`pendingPhysicalCount` 检查 `rec:`，而录制工程列表 ID 由 `proj:` 构造 |

## Root cause

保存、打开两处调用都没有把异步结果纳入后续状态迁移条件。删除确认则混用了录制素材与录制工程的 ID 前缀，导致危险操作的数量与文案均未对应真实删除范围。

## Fix

- `frontend/src/stores/project.js:248-272`：改为 `async`/`await`，统一捕获保存失败并返回布尔值，仅在成功后清除 dirty。
- `frontend/src/views/OpenView.vue`：按打开结果导航；改用 `proj:` 统计；单个及批量删除文案明确整个目录与全部素材。
- `frontend/src/views/HomeView.vue`：修复同类的打开失败后仍导航问题。
- `frontend/src/views/EditorView.vue`、`frontend/src/stores/tray.js`：仅删除指定未使用导入。
- `frontend/package.json`：加入使用现有 Node 运行时的 `npm test` 命令，无新增依赖。

## Verification

- V-1：修复前 `npm test` 连续 3 次 RED，每次 6 项预期行为失败。
- V-2：修复后及最终恢复后 `npm test` 均 GREEN；补充首页覆盖后最终 9/9 通过。
- V-3：临时仅 stash 4 个生产修复文件后测试重新变为 1 通过、6 失败；`git stash pop` 恢复后再次通过，证明测试能捕获原缺陷。
- V-4：最终 `npm run build` 通过，Vite 成功转换 121 个模块。
- V-5：指定文件 `git diff --check` 通过；真实鼠标测试在全量 Rust 验证中单独记录结果。

## Regression test

`frontend/tests/project-ui-state.test.js` 共 9 项：保存失败保留状态、保存成功等待并清状态、OpenView/首页打开失败不导航及成功导航、`proj:` 正计数、`rec:` 不计数、单个/批量删除目录与素材文案。

## Pattern analysis

| 搜索方式 | 命中数 | 是否本次同类隐患 |
|---|---|---|
| 在 `frontend/src` 搜索 `await openProject(` | 2 | 两处均已修复，并分别有成功/失败回归测试 |
| 在 `frontend/src` 搜索 `invoke('save_project_file'` | 2 | 否，EditorView 导出路径已 `await` 并在 `catch` 中处理；另一处为本次修复 |
