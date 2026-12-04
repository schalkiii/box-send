# 洁癖收尾报告（2026-12-04 r4）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。按完整路径处理，因为项目有远端 CI 和发布收尾要求；本轮没有执行任何删除。

## 影响

- 消除了 `bsend audit` 把候选待审算成“其他”、又把旧候选误判显示成“站上已发未挂回”的误导。
- 把测试基线、候选审计口径和真实候选现状统一到现役文档，避免下一轮按 882 / 旧统计判断。
- 没有动真实站点、qB、覆盖记录或 `auto-audit.jsonl`；真实只读审计和候选回访 dry-run 的结果已记录。

## 六个事实面

| 事实面 | 状态 | 证据 |
| --- | --- | --- |
| 代码 | `changed-and-verified` | `report.rs` 增加候选桶和纠正压制；`poststats.rs` 复用 `row_identity`；CLI 增加候选待审显示。`cargo test --workspace` 885 条、fmt、clippy 全过。 |
| 运行态 | `changed-and-verified` | 真实 `bsend audit --days 7` 显示 audiences“候选待审 1”“站上已发未挂回 0”；真实 `followup --sites audiences --dry-run` 仍为“等审核 1”，没有伪造批准。 |
| 文档 | `changed-and-verified` | `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md` 统一 885；`doc/ARCHITECTURE.md`、`doc/OPERATIONS.md` 补候选审计桶和旧行纠正；`doc/SITES.md` 的 audiences 行补回“详情页 / hash”列；markdownlint 通过。 |
| 规则 | `changed-and-verified` | `AGENTS.md` 只更新测试基线；候选状态、候选标记、`bsend audit` 待跟进规则与代码一致，没有新增死引用。 |
| 记忆 | `unchanged` | `.workbuddy/memory/README.md` 已有候选状态和 Kimi 大 HTML 经验；本轮没有新的跨任务非显然经验需要写入。 |
| 工作区 | `clean-and-pushed` | 功能提交 `3e675ee` 已推送到 `origin/master`；Rust run [47270483940](https://github.com/schalkiii/box-send/actions/runs/47270483940)、scripts run [47270483836](https://github.com/schalkiii/box-send/actions/runs/47270483836) 全绿；没有 worktree、临时库或未跟踪产物进入仓库。 |

## 改动 / 新建

- `rust/crates/bsend/src/report.rs` — `AuditTotals` / `SiteAuditCounts` 增加 `candidate_pending`；`audit_daily` 先收集候选纠正键再计数；新增 2 条单测。
- `rust/crates/bsend/src/poststats.rs` — `row_identity` 改为 `pub(crate)`，供审计报告复用。
- `rust/crates/bsend-cli/src/commands.rs` — 日小计和合计显示“候选待审”。
- `rust/crates/bsend-cli/tests/cli_smoke.rs` — 新增真实二进制 `audit` 候选输出冒烟。
- `doc/OPERATIONS.md`、`doc/ARCHITECTURE.md`、`doc/TESTING.md`、`README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/ROADMAP.md` — 同步候选审计口径和 885 基线。
- `doc/SITES.md` — audiences 行补回“详情页 / hash”列，避免表格缺列读错；末尾多余空行一并清掉。
- `doc/archive/AUDIT-REPORT-2026-12-04-r4.md`、`doc/archive/SOFTWARE-IMPROVEMENT-2026-12-04-r4.md` — 本轮审计与测试分支报告。

## 待你确认

- 已自动清场：无。本轮没有删除任何文件。
- 删除候选：无。`rust/target/` 下的构建缓存属于构建产物，不在本轮清理范围；`%TEMP%` 下的测试日志也不在项目仓库内。
- 无法裁决：无。

## 遗留

- `candidate_pending` 被站点批准后的真实自动挂回仍未验证，等 audiences 审核结果；不能用 mock 冒充。
- 本机 `cargo llvm-cov` 不可用，覆盖率只看 CI：本次行覆盖 26761 / 33866 = **79.02%**，通过 77% 门槛。
- 远端 HEAD `3e675ee`；Rust 四个 job（windows、覆盖率、ubuntu、MSRV 1.88）和 scripts 两个 job（markdown、syntax）都成功。真实候选审核通过后的自动挂回仍没有站点侧样本，这是外部等待项，不是代码未完成。
- `auto-audit.jsonl` 里旧的 `posted_unresolved` 原始行仍保留，这是追加日志；`bsend audit` 和 `bsend stats` 已用纠正行压掉，不删除原始证据。
