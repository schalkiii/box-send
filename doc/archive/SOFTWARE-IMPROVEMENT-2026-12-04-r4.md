# 软件改进报告（2026-12-04 r4）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。按 `software-improvement` 一次只走一个分支的要求，本轮只走**测试分支**，对象是 r4 审计发现的 `bsend audit` 候选统计和旧行纠正。

## 1. 测试基线

- 改动前：Rust 882 条，Python 83 条。
- 改动后：Rust **885 条**全绿；核心库 758、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 10、GUI 22。
- 门禁：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过，仅有第三方 `proc-macro-error2 v2.0.1` future-incompat 提示；Python `unittest discover` 83 条通过。
- 本机 `cargo llvm-cov` 仍不可用，原因见 r4 审计 A4；覆盖率交给 CI。

## 2. 覆盖率缺口与补充用例

### 缺口 1：候选结果没有独立审计桶

`audit_bucket` 没有 `candidate_pending` 分支，候选行会落到 `other`；这会让人误以为有一批“未知结果”，也让候选待审在周报里消失。

补充测试：

- `report::tests::audit_candidate_pending_has_own_bucket_not_other`
- 断言 `totals.candidate_pending == 1`、`totals.other == 0`、站点行 `candidate_pending == 1`、`records == 1`。

### 缺口 2：旧候选误判仍会被计成已发 / 待补挂

修复前的候选回包曾被记成 `posted_unresolved`，后来补的 `candidate_pending` 纠正行只被 `poststats` 识别，`audit` 仍会把旧行算进“站上已发未挂回”。

补充测试：

- `report::tests::audit_candidate_correction_suppresses_earlier_posted_rows`
- 数据：同一 `site + key` 的 `posted_unresolved`、`posted`、`candidate_pending`，再加另一条正常 `posted`。
- 断言：候选 1 条；正常 `posted` 仍为 1 条；旧 `posted_unresolved` 为 0；`records == 2`，被纠正的旧行不再计数。

### 缺口 3：CLI 层没有验证候选审计输出

只测纯函数不能证明 CLI 会打印“候选待审”，也不能证明旧行在真实二进制输出里消失。

补充测试：

- `cli_smoke::audit_shows_candidate_and_hides_corrected_unresolved`
- 用临时配置和临时 `auto-audit.jsonl` 跑真实 `bsend audit --days 7`。
- 断言 stdout 含“候选待审 1”和“站上已发未挂回 0”，不含“站上已发未挂回 1”。

## 3. 实现要点

- `poststats::row_identity` 改为 `pub(crate)`，`audit_daily` 复用同一套内容键口径，避免两份“同站点同内容”判断漂移。
- `audit_daily` 先解析并校验行，再收集 `candidate_pending` 的 `(site, identity)` 集合，最后计数；被纠正的 `posted` / `posted_verifying` / `pending_review` / `posted_unresolved` 行在计数前跳过，`records` 也不计入。
- CLI 的日小计和合计都增加“候选待审”；主表六列不变，避免破坏现有表格宽度。
- 文档同步：`doc/OPERATIONS.md` 的 `result` 列表、审计桶和纠正规则；`doc/ARCHITECTURE.md` 的冷却段；`doc/TESTING.md` 的候选 CLI/GUI 说明和 CLI 测试数量；`README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/ROADMAP.md` 的 885 基线。

## 4. 真实只读回放

命令：

```text
bsend --config C:\Users\Schal\AppData\Local\BoxSend\boxsend.json audit --days 7
```

结果：

- audiences 当日显示“候选待审 1”；
- “站上已发未挂回 0”；
- 合计“候选待审 1”“站上已发未挂回 4”，旧的候选误判已从统计里压掉；
- 另一条 rousi 的 `posted` 仍正常计数，说明纠正只作用于同一站点同一内容键。

## 5. 剩余测试缺口

- `CandidatePending` 被站点批准后的自动挂回仍没有真实样本；已有 `Seen::Clear` / `Approved` → `Settle` 的单元测试和真实 `followup --dry-run`（当前仍待审），但真实批准回放要等 audiences。
- 本机覆盖率工具不可用；CI 的 77% 行覆盖率门槛仍是唯一硬证据，本次 79.02%（26761 / 33866）。
- 真实站点网络命令仍没有 CLI 冒烟；本轮新增的只是本地临时审计文件 + 真实二进制。
