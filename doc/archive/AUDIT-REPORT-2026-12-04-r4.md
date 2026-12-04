# 项目审计报告（2026-12-04 复审 r4）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。对象是本轮“真实候选提交 + GUI/CLI 覆盖 + 候选安全加固”后的候选统计口径，不重新审计全仓历史结论。

## 一、现状描述

- 仓库仍是 Rust workspace（`bsend` 引擎、`bsend-cli`、`bsend-gui`），另有 Python 维护脚本和 Swift 原版。本轮工作区 31 项变更，集中在候选提交、候选回访、候选统计、CLI/GUI 文案和文档。
- 真实候选已提交到 audiences 候选区：内容键 `m:5ddeceab290355c3`，候选详情页 https://audiences.me/details.php?id=753959 ，候选列表 https://audiences.me/offers.php 。覆盖记录为 `candidate_pending`，不是正式发布，未挂 qB。
- 候选回访已用真实只读 `followup --sites audiences --dry-run` 验证：选出 1 条、打开 1 条详情页，结论仍是“等审核”；候选放行后的自动挂回目前只有单元测试和 dry-run，没有真实批准样本。
- 当前门禁：`cargo test --workspace` 885 条全绿（核心库 758、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 10、GUI 22）；Python 83 条全绿；`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过，仅有第三方 `proc-macro-error2 v2.0.1` future-incompat 提示。
- 本机仍不能跑 `cargo llvm-cov`：GNU 缺 `profiler_builtins`，MSVC 的 `link.exe` 解析到 `C:\Program Files\coreutils\bin\link.exe`，未安装 Visual Studio C++ 链接器。覆盖率以 CI 的 `cargo llvm-cov --workspace --exclude bsend-gui --fail-under-lines 77` 为准。

## 二、问题清单

| ID | 位置 | 问题描述 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- |
| A1 | `rust/crates/bsend/src/report.rs`、`rust/crates/bsend-cli/src/commands.rs` | `bsend audit` 的已知结果表没有 `candidate_pending`，候选行被归进“其他”；audiences 修复前的旧 `posted_unresolved` 仍会显示成“站上已发未挂回”，人工会按错误结论去补挂。 | 中 | 运维周报和待跟进判断出现假阳性；候选和正式发种混在一起。 |
| A2 | `doc/TESTING.md`、`doc/SITES.md`、`README.md` 等 | `doc/TESTING.md` 的 CLI 测试数量仍写“CLI 单测 31 + `cli_smoke` 6 条”；`doc/SITES.md` 的 audiences 新增行少一列；`AGENTS.md`、`CHANGELOG.md`、`README.md`、`doc/ROADMAP.md`、`doc/TESTING.md` 末尾有多余空行，markdownlint 报 MD012。 | 低 | 后续 Agent 会按旧基线判断测试是否退化；表格缺列会让人读错“详情页 / hash”。 |
| A3 | `rust/crates/bsend/src/review.rs`、`rust/crates/bsend/src/reseed/post.rs` | `CandidatePending` 放行后走 `Settle` 并 `pull_with_data` 的路径只有单元测试和真实 dry-run，没有真实“候选被批准”样本。 | 中 | 站点真批准时，自动挂回可能暴露未覆盖的分支；不影响当前候选待审。 |
| A4 | 本机 Rust 工具链 | `cargo llvm-cov` 在本机不可用，GNU/MSVC 两条路都缺少可用的覆盖率运行时或链接器。 | 低 | 本地无法给出覆盖率数字；只能依赖 CI。 |
| A5 | `rust/crates/bsend-gui` | GUI 没有“发起候选提交”按钮，只能展示候选状态和结果。 | 低 | 这是已明确的责任边界，不是缺陷；真实候选提交统一走 CLI `reseed --candidate --yes`。 |

七维结论：

1. 文档一致性：发现 A2，已修正。`README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md` 已统一到 885 条；`doc/ARCHITECTURE.md`、`doc/OPERATIONS.md` 已补候选审计口径；`doc/SITES.md` 的 audiences 行补回“详情页 / hash”列；末尾多余空行已清掉，markdownlint 通过。
2. 文档缺漏：`bsend audit` 的候选桶、旧行纠正规则、真实候选页结构和候选 dry-run 结论都已补进现役文档；本维度没有新的关键缺漏。
3. 架构优化点：候选状态继续走 `CoverageStatus`、`review.rs` 和 `reseed.rs` 的既有分层；审计纠正复用 `poststats::row_identity`，没有把站点判断塞进 CLI 或 GUI。本维度未发现新问题。
4. 代码写法：发现 A1，已修。`audit_daily` 先解析行、再建立候选纠正键、最后计数；CLI 只负责展示新增的 `candidate_pending` 字段，没有重复业务逻辑。未发现新的命名或重复代码问题。
5. 测试覆盖率：A1 补了 `audit_candidate_pending_has_own_bucket_not_other`、`audit_candidate_correction_suppresses_earlier_posted_rows` 和 CLI 冒烟 `audit_shows_candidate_and_hides_corrected_unresolved`；核心库从 756 增至 758，`cli_smoke` 从 9 增至 10，全 workspace 从 882 增至 885。覆盖率工具仍受 A4 限制。
6. 测试严谨性：新增测试直接断言候选不落“其他”、旧 `posted_unresolved` 被压掉、另一条正常 `posted` 仍保留；CLI 冒烟用临时 `auto-audit.jsonl` 跑真实二进制，断言 stdout 含“候选待审 1”且“站上已发未挂回 0”，不是只看函数返回值。
7. 工程规范：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 和 Python 83 条均通过；功能提交 `3e675ee` 已推送，Rust run [47270483940](https://github.com/schalkiii/box-send/actions/runs/47270483940) 和 scripts run [47270483836](https://github.com/schalkiii/box-send/actions/runs/47270483836) 全绿，CI 行覆盖率 79.02%。

## 三、改进建议

### A1 候选进入独立审计桶并压掉旧误判

- 具体做法：`AuditTotals` / `SiteAuditCounts` 增加 `candidate_pending`；`audit_bucket` 返回 `candidate_pending`；`audit_daily` 先收集同一 `site + key` 的候选纠正键，再跳过更早的 `posted` / `posted_verifying` / `pending_review` / `posted_unresolved` 行；CLI 在日小计和合计里输出“候选待审”。
- 涉及文件：`rust/crates/bsend/src/report.rs`、`rust/crates/bsend/src/poststats.rs`、`rust/crates/bsend-cli/src/commands.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs`、`doc/OPERATIONS.md`、`doc/ARCHITECTURE.md`。
- 验证方式：`cargo test -p bsend report::tests::audit`；`cargo test -p bsend-cli --test cli_smoke audit_shows_candidate_and_hides_corrected_unresolved`；用真实 `auto-audit.jsonl` 跑 `bsend audit --days 7`，确认 audiences 显示“候选待审 1”、不再显示旧的“站上已发未挂回”。

### A2 统一测试基线数字、表格列和文件末尾

- 具体做法：把 `doc/TESTING.md` 的 CLI 测试数量改为 32 + 10；`doc/SITES.md` 的 audiences 行把“候选待审”和“详情页 / hash”拆成两列；清掉 `AGENTS.md`、`CHANGELOG.md`、`README.md`、`doc/ROADMAP.md`、`doc/TESTING.md` 末尾的多余空行。
- 涉及文件：`doc/TESTING.md`、`doc/SITES.md`、`AGENTS.md`、`CHANGELOG.md`、`README.md`、`doc/ROADMAP.md`。
- 验证方式：全文搜索 `31 +`、`cli_smoke.rs 6`、`882`，确认现役文档只剩 885 / 32 / 10；`npx --yes markdownlint-cli@0.50.0 AGENTS.md CHANGELOG.md README.md "doc/*.md"` 零错误。

### A3 记录候选批准样本缺口

- 具体做法：不伪造批准样本；在 `doc/OPERATIONS.md` 和 `doc/ROADMAP.md` 保留“候选放行后自动挂回待真实批准验证”，等 audiences 审核通过后用 `bsend followup --sites audiences` 做一次真实回放。
- 涉及文件：`doc/OPERATIONS.md`、`doc/ROADMAP.md`。
- 验证方式：audiences 候选页从“候选种子”变为正常种子后，跑真实 `followup`，确认覆盖状态从 `candidate_pending` 变为 `seeding` / `reseeded`，并检查 qB 目标 tracker 和校验进度。

### A4 覆盖率交给 CI

- 具体做法：不在本机硬装 MSVC 链接器；提交后以 GitHub Actions 的覆盖率 job 为准，本地只跑 fmt / clippy / test / Python。
- 涉及文件：`.github/workflows/rust.yml`（只读确认，不改阈值）。
- 验证方式：CI `cargo llvm-cov --workspace --exclude bsend-gui --fail-under-lines 77` 通过；本次 26761 / 33866 = 79.02%。

### A5 保持 GUI 只展示候选

- 具体做法：不新增 GUI 候选提交按钮；如果以后要做，必须先让审阅门禁按候选模式出报告，再复用同一份字段提交，不能绕过 `G1 发布入口`。
- 涉及文件：`rust/crates/bsend-gui/src/jobs.rs`、`rust/crates/bsend-gui/src/main.rs`、`doc/ROADMAP.md`。
- 验证方式：GUI 测试继续断言“候选待审”chip 和结果文案；真实候选提交仍只从 CLI 入口发起。

## 四、优先级与并行性

| 优先级 | 建议 | 并行性 | affected_files |
| --- | --- | --- | --- |
| 1 | A1 候选审计桶与旧行纠正 | 已完成，串行验证 | `rust/crates/bsend/src/report.rs`、`rust/crates/bsend/src/poststats.rs`、`rust/crates/bsend-cli/src/commands.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs`、`doc/OPERATIONS.md`、`doc/ARCHITECTURE.md` |
| 2 | A2 测试基线数字、表格列和文件末尾 | 可并行 | `doc/TESTING.md`、`doc/SITES.md`、`AGENTS.md`、`CHANGELOG.md`、`README.md`、`doc/ROADMAP.md` |
| 2 | A3 候选批准样本缺口 | 需等站点审核，不能并行 | `doc/OPERATIONS.md`、`doc/ROADMAP.md` |
| 3 | A4 覆盖率交给 CI | 可并行 | `.github/workflows/rust.yml`（只读） |
| 3 | A5 GUI 责任边界 | 可并行 | `rust/crates/bsend-gui/src/jobs.rs`、`rust/crates/bsend-gui/src/main.rs`、`doc/ROADMAP.md` |

A1 已在本轮完成并验证；A2 与 A1 文档部分可并行；A3 受外部站点审核阻塞，不伪造样本。

## 五、审计结论

本轮真正的新问题是 A1：候选在 `bsend audit` 里被算成“其他”，旧的候选误判还继续显示成待补挂。已修成独立“候选待审”桶，并用同站点同内容键的候选纠正行压掉更早的正式发布误判；真实 `bsend audit --days 7` 已确认 audiences 显示“候选待审 1”、旧的“站上已发未挂回”归零。A2 已随文档收尾修正；A3、A4、A5 是已知边界或环境限制，已记录，不在本轮伪造结论。
