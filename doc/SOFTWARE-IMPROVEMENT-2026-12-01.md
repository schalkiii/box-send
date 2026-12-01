# 软件改进报告（2026-12-01，代码质量分支）

## 范围

本次只走 `software-improvement` 的**代码质量**分支：脚本可移植性、静态检查和 CI 门禁；不改 Rust 业务行为，不改站点规则。

## 基线

- `cargo test --workspace` 737 条全绿。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。
- `markdownlint-cli 0.50.0` 常驻文档零错误。
- Python 脚本 10 条行为测试通过。
- `ruff check scripts --statistics`：53 条告警，27 条可自动修复。

## 改动

### 1. 脚本去绝对路径，证据目录移出仓库

- `scripts/scan-site-messages.py`：用 `Path(__file__)` 推导仓库根，配置从 `%LOCALAPPDATA%\BoxSend` 读；输出改到 `%LOCALAPPDATA%\BoxSend\evidence\site-message-scan3-<日期>.json`，写前自动建目录。
- `scripts/browser-inbox-check.py`：去掉未使用的 `re`、`sys`；输出改到 `%LOCALAPPDATA%\BoxSend\evidence\browser-inbox-<日期>.json`；关闭会话的异常改用 `contextlib.suppress`。
- `scripts/clean-live-descr.py`：输出改到 `%LOCALAPPDATA%\BoxSend\evidence`。
- `scripts/live-smoke.ps1`：默认输出改到 `%LOCALAPPDATA%\BoxSend\evidence\live-smoke-<时间戳>`。
- `doc/gui-review/tools/sync-snap.ps1`：用 `$PSScriptRoot` 推导仓库根和 `guisnap` 目录，不再写死 `C:\Users\Schal\...`。
- `rust/crates/bsend-gui/src/main.rs`：只改注释里的示例路径，改成 `C:\Users\<name>\...`。

### 2. Ruff 告警清零

- `ruff check scripts --fix` 自动修复 22 条：未使用 import、import 排序、正则别名等。
- 手工处理剩余 17 条：
  - `UP031`：`%` 格式化改成 f-string；保留原来的字段宽度和对齐。
  - `PERF102`：只遍历字典值时用 `.values()`，只遍历键时直接迭代。
  - `PLW1510`：`subprocess.run` 显式写 `check=False`，保留原来的返回码判断。
  - `BLE001`：确实需要兜底的网络/批处理异常加 `# noqa: BLE001` 和原因，不改成会漏错的窄异常。
- 结果：`ruff check scripts` 零告警。

### 3. CI 接入

- `.github/workflows/scripts.yml` 的 `syntax` job 增加 `ruff==0.16.10`，跑 `ruff check scripts`；放在 `py_compile` 之后、行为测试之前。
- Linux CI 还会报 `EXE001`：16 个带 shebang 的脚本在 Git 里没有可执行位，本地 Windows 不复现。已把这 16 个文件在 Git 索引里改成 `100755`，不改内容。
- 以后新增脚本告警会直接让 `scripts` workflow 变红。

## 验证

- `ruff check scripts`：All checks passed。
- `python -m py_compile`：全部脚本通过。
- `python -m unittest discover -s scripts/tests -p 'test_*.py'`：10 条通过。
- `cargo test --workspace`：737 条通过（本轮只改注释，未改 Rust 行为）。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过。
- `markdownlint`：通过。

## 完成判据

- [x] 脚本不再写死本机绝对路径。
- [x] 证据输出不再写回仓库 `artifacts/`。
- [x] `ruff check scripts` 零告警并进 CI。
- [x] Python 行为测试和 Rust 全量测试通过。
- [x] 远端 CI 结果已核对：`940b8b9` 的 `scripts` workflow 成功（https://github.com/schalkiii/box-send/actions/runs/46590847534 ）；`2fe505a` 的 `rust` workflow 成功（https://github.com/schalkiii/box-send/actions/runs/46590704430 ）。`2fe505a` 的 `scripts` 曾因 Linux 侧 `EXE001` 失败，补 shebang 可执行位后已修复。
