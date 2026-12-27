# Bug: Windows 项目保存替换失败会丢失旧文件

> Status: FIXED
> Mode: default
> Severity: blocker（潜在数据丢失）
> Author: TRAE
> Last updated: 2026-12-27

## Symptom

`save_project_file` 写入临时文件后先删除旧项目，再执行 `rename`；Windows 替换失败时目标已不存在。

## Expected

临时文件与目标同目录；替换失败返回 `Err` 且旧内容不变，替换成功时目标完整更新为新内容。

## Reproduction

- 测试：`src-tauri/src/file_store.rs` 的 `failed_replacement_preserves_existing_file`。
- 通过替换闭包注入 I/O 错误，断言临时文件与目标同目录、返回错误、旧内容仍为“旧项目”。
- 初始 RED 命令：`cargo test file_store::tests::failed_replacement_preserves_existing_file -- --exact`。
- 初始 RED 结果：连续 3/3 失败，均为 `left: None`、`right: Some("旧项目")`，证明旧文件被预删。

## Hypotheses & diagnosis

| # | Hypothesis | Verdict | Evidence |
|---|---|---|---|
| H1 | 替换前 `remove_file` 使失败路径丢失旧文件 | confirmed（root cause） | 旧实现与故障注入 RED 完全对应 |
| H2 | 临时文件跨卷导致替换失败 | eliminated | `with_extension` 保留目标父目录，测试显式断言两者父目录相同 |

## Root cause

旧保存顺序为“写临时文件 → 删除目标 → rename”。删除与改名之间不再具有原子性，任何 rename 错误都会留下目标缺失状态。

## Fix

- `src-tauri/src/file_store.rs`：同目录写入 `recordly.tmp`；Windows 使用 `MoveFileExW` 的 `REPLACE_EXISTING | WRITE_THROUGH`，非 Windows 使用 `rename` 原子覆盖；不再预删旧文件，系统调用失败直接返回 `Err`。
- `src-tauri/src/library.rs`：`save_project_file` 调用上述保存模块，保留原扩展名及父目录处理。
- `src-tauri/src/main.rs`：注册 `file_store` 模块。

## Verification

- V-1 初始 RED：上述 cargo 命令连续 3 次失败，旧文件读取均为 `None`。
- V-2 GREEN：`rustc --edition=2021 --test src/file_store.rs -o target/file_store_tests.exe` 后运行该二进制，2/2 通过；覆盖故障注入保留旧文件和真实 Windows API 替换成功。
- V-3 反向 RED：仅在 `file_store.rs` 临时恢复预删三行，运行 `target/file_store_tests.exe tests::failed_replacement_preserves_existing_file --exact`，同一断言失败；随后删除这三行并复跑，2/2 通过。未使用会卷入并发改动的 `git stash`。
- V-4 格式：`rustfmt --edition 2021 --check src/file_store.rs` 通过；`git diff --check -- <本任务文件>` 通过。
- V-5 行数：`library.rs` 475 行、`main.rs` 32 行、`file_store.rs` 100 行，均未超过 500 行。
- V-6 项目检查受阻：`cargo test file_store::tests::` 与 `cargo check` 分别被其他并发改动的缺失模块及 `bar/window/messages.rs`、`bar/view.rs` 编译错误阻断；这些文件不属于本任务，未修改。因此未声称完整 crate 编译通过。

## Regression test

- `failed_replacement_preserves_existing_file`：替换失败后旧项目保持完整，并验证临时文件同目录。
- `successful_save_replaces_existing_file`：已有项目可通过实际平台替换 API 更新为新内容。

## Pattern analysis

搜索 `recordly.tmp|remove_file\(&out\)|rename\(&tmp`：生产代码仅命中新模块的同目录临时文件；另两处 `tests.rs` 命中是录制测试输出清理，不含“预删后改名”的项目保存链路，无其他同类生产命中。
