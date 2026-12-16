# 2026-12-16 全仓审计（第 158 轮，r4）

审计基点：`0c88698`（第 154–157 轮完成后的 HEAD，工作区干净）。方法：对照 `AUDIT-REPORT-2026-12-16-r3.md` 逐项复核，检查第 154–157 轮改动、现行文档与运行配置，并 fresh 重跑本次能跑的门禁。本次只审计，不修改代码。

## 1. 现状描述

- 分支 `master`，HEAD `0c88698`，工作区干净；最近提交：`f560fdc`（原子写与唯一备份）、`8313e68`（发种统计坏日期）、`652ee43`（种子下载测试）、`0c88698`（简介图片替换测试）。
- Python 维护脚本和测试：`pytest scripts/tests -q` 为 136 passed + 14 subtests passed；`ruff check scripts` 通过；全部脚本 `py_compile` 通过；新增测试文件 `test_site_post_stats.py`、`test_download_site_torrent.py`、`test_swap_descr_images.py` 在 Git 索引中为 `100755`。
- Rust 门禁：提交推送前钩子的全量 `cargo test --workspace` 通过（922 核心 + 60 coverage_e2e + 1 fixture_secrets + 2 other_version + 2 skip_keywords + 46 CLI + 19 cli_smoke + 22 GUI = 1074）；本次 `cargo fmt --manifest-path rust/Cargo.toml --all -- --check` 退出码 0，`cargo clippy --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings` 退出码 0。
- 文档门禁：`markdownlint AGENTS.md CHANGELOG.md README.md doc/*.md` 退出码 0；排除历史归档与 CHANGELOG 的 `TODO|FIXME|todo!\(|unimplemented!\(` 扫描无命中。
- 运行配置 `%LOCALAPPDATA%\BoxSend\boxsend.json`：`sourceSites` 148，`assist.autoReseedSites` 44，`assist.reseedRules` 44（其中 42 条有非空 `titleMaxLen`），`assist.reseedPausedSites` 35，`assist.pausedSites` 8，`assist.skipKeywords` 16，与 `doc/OPERATIONS.md` 一致。

## 2. 问题清单（七维度）

| 编号 | 维度 | 位置 | 问题描述 | 严重度 | 影响范围 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | 文档一致性 | `doc/OPERATIONS.md` | r3 指出的 `assist.reseedRules` 42/44 不一致 | 低 | 配置核对 | 已关闭：已改为 44 条（其中 42 条配 `titleMaxLen`），本次配置核对一致 |
| A2 | 代码写法 / 工程规范 | `scripts/set-cell-note.py`、`scripts/set-cell-status.py`、`scripts/coverage_lock.py` | r3 指出的直接覆盖 23 MB `coverage.json` 风险 | 中 | 手改覆盖记录 | 已关闭：改用共享 `atomic_write_text` 临时文件 + `fsync` + `os.replace`，失败清理临时文件；测试覆盖替换失败原文件不变、无残留 |
| A3 | 代码写法 | `coverage_lock.py`、`set-cell-note.py`、`set-cell-status.py`、`reclassify-old-drafts.py`、`migrate-coverage-status-names.py` | r3 指出的同秒备份重名覆盖 | 低 | 连续批量修格备份证据 | 已关闭：统一 `backup_file` 重名追加 `-1`/`-2`，`copy2` 失败清理半成品；真实子进程测试同秒两次备份都保留 |
| A4 | 测试覆盖率（既有缺口） | `doc/TESTING.md` §6 | 已知覆盖缺口仍在：`coverage_e2e` 其他业务分支、脚本参数组合/坏输入/原子写端到端、`bsend-cli` 真实站点网络命令、`bsend-gui` 真实窗口渲染/按钮、`kimi.rs` 空会话新建标签页真实浏览器回放 | 中 | 尚未达到全部已标缺口关闭 | 部分关闭：已补 `site-post-stats.py`、`download-site-torrent.py`、`swap-descr-images.py` 行为测试并修复发种统计坏日期崩溃/无时区时间依赖本地时区；其余脚本及上述四类外部验证边界仍未关闭 |
| B1 | 架构/代码写法（观察） | `rust/crates/bsend/src/reseed/tests.rs`、`rust/crates/bsend-cli/src/commands.rs` | 两个文件体量偏大 | 低 | 定位成本 | 观察，不阻断 |

其余维度结论：

- **文档缺漏**：未发现关键接口或使用方式缺少文档；新增测试行为已同步到 `doc/TESTING.md` §6、`README.md`、`doc/ROADMAP.md` 和 `CHANGELOG.md`。
- **架构优化点**：第 154–157 轮只收敛脚本助手和测试，未改变核心/CLI/GUI 分层，未发现新增高价值架构问题。
- **代码写法**：`site-post-stats.py` 的坏日期/无时区时间问题已在第 155 轮修复并测试；其余本轮改动未发现新缺陷。
- **测试严谨性**：新增测试均用真实子进程或真实文件字节/JSON 断言，失败路径同时检查退出码和未写盘，不是“跑通即通过”；未发现新问题。
- **工程规范**：新增脚本测试均带 shebang 并设置 Git 可执行位；临时文件清理与原生 CRLF 工作区换行未引入污染。

## 3. 改进建议

- **A4 剩余部分（P1，测试分支）**：继续按 `doc/TESTING.md` §6 补本地可测的脚本纯函数/坏输入路径（如 `clean-live-descr.py`、`fix-bbcode-descr.py`、`site-post-stats.py` 已补部分），每补一项同步 §6。对真实站点网络命令、GUI 真实窗口、真实浏览器回放三类本地无法稳定自动化的边界，需在 `doc/TESTING.md` 明确标为验证边界，并取得用户确认是否接受为 waived；未确认前不写成已关闭。
  - `affected_files`：`scripts/tests/`、`doc/TESTING.md`
- **B1**：不安排改动，继续作为观察记录。
- 本轮未发现新的文档一致性、架构、代码写法、测试严谨性、工程规范阻断项。

## 4. 优先级与并行性

1. **P1，测试分支（串行于文档同步）**：继续补脚本本地行为测试并更新 §6。
2. **P1，用户确认项**：真实站点网络、真实 GUI 窗口、真实浏览器标签页三类验证边界是否接受 waived；未确认前仍按缺口记录。
3. **观察项**：B1 不改动。

当前状态：A1–A3 关闭；A4 仍有未关闭缺口，项目仍为 `running`，未达到最终收敛交付标准。