# 2026-12-16 全仓审计（第 153 轮）

审计基点：`2be6342`（第 150–152 轮完成后的 HEAD，工作区干净）。审计方法：通读现役文档与项目规则，核对运行配置 `boxsend.json` 和 `bsend stats` 输出，扫描全仓代码与脚本，并 fresh 重跑 Rust 全量测试、格式检查、Clippy、Python 测试、Ruff、脚本编译、`py_compile` 和 Markdown 检查。本报告只记录发现，修复放到后续轮次。

## 1. 现状描述

- 分支 `master`，最新提交 `2be6342`，工作区干净，无未跟踪文件。
- Rust 5 个 crate 共 71 个 `.rs` 文件约 78,817 行：`bsend` 核心库 45 个源文件约 62,851 行，`bsend-cli` 3 个文件约 4,387 行，`bsend-gui` 15 个文件约 4,084 行，另有 4 个集成测试文件约 6,301 行（`coverage_e2e.rs` 5,170 行）。
- Python 维护脚本和测试共 33 个 `.py` 文件约 7,164 行；`pytest scripts/tests -q` 115 passed + 14 subtests passed，`ruff check scripts` 通过，全部脚本 `py_compile` 通过。
- Rust 全量门禁：`cargo test --workspace --no-fail-fast` 1074 条通过（核心 922、`coverage_e2e` 60、`fixture_secrets` 1、`other_version` 2、`skip_keywords` 2、CLI 46、`cli_smoke` 19、GUI 22），0 失败；`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 退出码 0。
- 文档门禁：`markdownlint AGENTS.md CHANGELOG.md README.md doc/*.md` 退出码 0；`git diff --check` 通过。全仓 `git grep` 未发现 `TODO` / `FIXME` / `todo!(` / `unimplemented!(`。
- 运行配置 `%LOCALAPPDATA%\BoxSend\boxsend.json`：148 个配置站，自动发种白名单 44 个，`reseedRules` 实际 44 条（其中 42 条配了 `titleMaxLen`），`reseedPausedSites` 35 个，`pausedSites` 8 个，`skipKeywords` 16 个。`bsend stats --json` 为 48 个站、285 条。
- 最近三轮（150–152）只动测试、`set-cell-note.py` 和文档；`REVIEW-2026-12-16-r2/r3/r4.md` 三轴均无未关闭项。

## 2. 问题清单（七维度）

| 编号 | 维度 | 位置 | 问题描述 | 严重度 | 影响范围 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | 文档一致性 | `doc/OPERATIONS.md` 第 479 行 `assist.reseedRules` 行 | 文档写“42 条”，实际运行配置 `reseedRules` 有 44 个站点；42 是其中配置了 `titleMaxLen` 的站点数。读文档会误判规则覆盖范围 | 低 | 配置核对和后续排障 | 未修 |
| A2 | 代码写法 / 工程规范 | `scripts/set-cell-note.py` 第 129 行、`scripts/set-cell-status.py` 第 116 行 | 两个高频手改覆盖记录脚本用 `write_text` 直接覆盖现有 `coverage.json`，不是先写同目录临时文件再 `os.replace`；写入中途异常或磁盘满会把 23 MB 索引截成半截文件。其他迁移脚本（`migrate-coverage-status-names.py`、`reclassify-old-drafts.py`）已经用临时文件 + 替换 | 中 | 手工修 `coverage.json` 时可能把整份索引写坏 | 未修 |
| A3 | 代码写法 | `scripts/set-cell-note.py` 第 124 行、`scripts/set-cell-status.py` 第 89 行、`scripts/reclassify-old-drafts.py` 第 37 行 | 三份脚本备份名只用秒级时间戳 `coverage.json.bak-YYYYMMDD-HHMMSS`；同一秒内连续执行两次会覆盖上一份写的备份，丢了第二个前置状态 | 低 | 连续批量修格时备份证据不全 | 未修 |
| A4 | 测试覆盖率（既有缺口 B1） | `doc/TESTING.md` §6 | 已知覆盖缺口仍在：`coverage_e2e` 其他业务分支、脚本参数组合/坏输入端到端、`bsend-cli` 真实站点网络命令、`bsend-gui` 真实窗口渲染/按钮、`kimi.rs` 空会话新建标签页真实浏览器回放 | 中 | 尚未达到“测试、功能、覆盖率零缺口”收敛标准 | 未关闭，后续测试分支逐项补 |
| B1 | 架构/代码写法（观察） | `rust/crates/bsend/src/reseed/tests.rs`（9,069 行）、`rust/crates/bsend-cli/src/commands.rs`（3,622 行） | 两个文件体量偏大，属于既有维护性观察，不影响本轮正确性 | 低 | 后续改动定位成本偏高 | 观察，不阻断 |

其余维度结论：

- **文档缺漏**：未发现关键接口或使用方式缺少文档；新增的 `set-cell-note.py` 区间修改行为已在 `doc/OPERATIONS.md` 有说明，补充原子写说明即可随 A2 一并补齐。
- **架构优化点**：核心 / CLI / GUI 分层、站点适配拆分、统一写锁和近期改动均在既有边界内，未发现新增高价值架构问题。
- **测试严谨性**：本轮新增的批量 tracker 状态测试、`set-cell-status` / `set-cell-note` 黑盒测试都断言具体 hash、请求次数、原文件字节不变、无残留锁和目标格之外的格子不变，不是“跑通即通过”；未发现新问题。

## 3. 改进建议

- **A1**：改 `doc/OPERATIONS.md` 的 `assist.reseedRules` 行为“44 条（其中 42 个站配了 `titleMaxLen`）”，验证：用 Python 读取 `boxsend.json` 得到 44 和 42，与文档一致；跑 `markdownlint`。
  - `affected_files`：`doc/OPERATIONS.md`
- **A2 + A3**：在 `scripts/coverage_lock.py` 加共享的 `atomic_write_text` 和 `unique_backup_path` helper，让 `set-cell-note.py`、`set-cell-status.py` 改用原子写和唯一备份名，`reclassify-old-drafts.py` 同步改用 helper；补脚本测试验证写回后无 `.tmp` 残留、两次同秒调用备份不互相覆盖。验证：`pytest scripts/tests -q`、`ruff check scripts`。
  - `affected_files`：`scripts/coverage_lock.py`、`scripts/set-cell-note.py`、`scripts/set-cell-status.py`、`scripts/reclassify-old-drafts.py`、`scripts/tests/test_set_cell_note.py`、`scripts/tests/test_set_cell_status.py`、`scripts/tests/test_coverage_lock.py`
- **A4**：按 `doc/TESTING.md` §6 拆成可执行测试点，优先补不依赖真实站点/窗口的 `coverage_e2e` 其他业务分支、脚本参数组合/坏输入、`kimi.rs` 空会话新建标签页假服务端回放；真实站点网络命令和 GUI 真实窗口无法本地自动覆盖时如实记入验证边界，再按用户意见处理。
  - `affected_files`：`rust/crates/bsend/tests/coverage_e2e.rs`、`rust/crates/bsend/src/kimi.rs`（仅测试模块）、`scripts/tests/`、`doc/TESTING.md`
- **B1**：不安排改动，继续作为维护性观察记录。

## 4. 优先级与并行性

1. **P1（串行，代码质量分支）**：A2 + A3 共享写锁 helper、原子写和唯一备份名。
2. **P1（可与 P1 并行，文档分支）**：A1 更新 `doc/OPERATIONS.md` 的规则数量。
3. **P1（后续测试分支，建议串行）**：A4 逐项补覆盖缺口，每补一项就从 `doc/TESTING.md` §6 删除对应缺口并跑对应测试。
4. **观察项**：B1 不改动。

本轮报告只审计，未修改代码。A1–A4 未关闭，项目仍处于 `running`，未达到最终收敛交付标准。