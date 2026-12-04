# BoxSend 审计报告（2026-12-04 r9）

审计对象：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`
审计基线：`master` / `62c9036`
审计范围：文档基线一致性复核，重点核对 `AGENTS.md`、`doc/ROADMAP.md`、`README.md`、`CHANGELOG.md`、`doc/TESTING.md` 和 `doc/archive/` 里的测试数、覆盖率与候选用词。

## 1. 现状描述

- 仓库 68 个 `.rs` 文件、约 63,210 行 Rust；48 个 `.md`、约 5,863 行文档。
- 现役质量基线：Rust 全 workspace **894 条**、Python **83 条**；CI 行覆盖 **27,318 / 33,997 = 80.35%**；fmt、clippy、markdownlint 和两个 workflow 全绿。
- 现役文档：`AGENTS.md:12` 写“当前 894 条”，`doc/ROADMAP.md:10` 写“Rust 全 workspace 894 条（核心库 763）”，`README.md:22` 写“Rust 全量测试 894 条”，`doc/TESTING.md:88` 写“共 894 条全绿”。
- 历史存档：`doc/archive/AUDIT-REPORT-2026-11-27.md`、`AUDIT-REPORT-2026-11-27-r2.md`、`CHANGELOG-DETAIL-2026-12-04.md` 里仍有 2026-11-27 的 527 条和 GUI 13 条记录；`doc/archive/README.md` 的索引行直接写“527 条测试”“533 条测试”。

## 2. 七维结论

| 维度 | 结论 |
| --- | --- |
| 文档一致性 | **发现 1 个中等级问题**：现役文档数字正确，但历史存档的旧测试数没有统一标“当时”，索引行也直接列旧数字；用全仓关键词检索时会把历史值误当成现役值。 |
| 文档缺漏 | 未发现。测试分层、覆盖率门槛、候选状态、真实候选证据路径都有现役文档。 |
| 架构优化点 | 未发现。候选状态、审计桶、CLI/GUI 分层与当前代码一致，不需要拆分。 |
| 代码写法 | 未发现。r7 的 SPA 修复已复验，r8 后没有代码改动。 |
| 测试覆盖率 | 总行覆盖 80.35%，高于 80% 的 golden 目标。`imagebed.rs` 51.9%、`reseed/tags.rs` 55.5%、`reseed/post.rs` 57.0%、`bsend-cli/src/main.rs` 27.6% 是已知低覆盖残余，不阻塞本轮文档收口。 |
| 测试严谨性 | 未发现“跑通即通过”。SPA 18 条、CLI 冒烟 14 条、GUI 22 条都有明确输入和断言；r7 三条缺陷都是先失败后修复。 |
| 工程规范 | 工作区干净，提交按功能/测试/文档分开；没有未跟踪产物进仓库。 |

## 3. 问题清单

### D1（中）历史存档的旧测试数会被误读成现役值

- 位置：`doc/archive/AUDIT-REPORT-2026-11-27.md:59`、`:119`；`doc/archive/AUDIT-REPORT-2026-11-27-r2.md:54`；`doc/archive/CHANGELOG-DETAIL-2026-12-04.md:170`；`doc/archive/README.md:8-9`。
- 问题描述：这些行分别写旧的 527 条当前口径、GUI 纯状态测试 13 条、527 条测试、533 条测试。它们本身是历史快照，但措辞没有“当时”，索引也没有指向现役 `TESTING.md`，全仓检索时无法区分现役值和历史值。
- 影响范围：自动检查、接手人和审计 Agent 可能把 527 / 13 当成今天的基线，进而误判 `AGENTS.md` 和 `doc/ROADMAP.md` 没同步；不影响运行代码。

## 4. 改进建议

- 具体做法：把历史行改成“当时 527 条”“13 条状态测试（当时）”；索引行改成“当时测试基线（已过时）”并指向 `../TESTING.md`；在 `AGENTS.md`、`README.md`、`doc/ROADMAP.md`、`doc/TESTING.md` 的现役基线上补“2026-12-04 r9 核对”日期。
- 修改涉及的文件：`doc/archive/AUDIT-REPORT-2026-11-27.md`、`doc/archive/AUDIT-REPORT-2026-11-27-r2.md`、`doc/archive/CHANGELOG-DETAIL-2026-12-04.md`、`doc/archive/README.md`、`AGENTS.md`、`README.md`、`doc/ROADMAP.md`、`doc/TESTING.md`。
- 验证方式：`rg -n '旧口径关键词' doc/archive` 返回 0；`rg -n '894 条' AGENTS.md README.md doc/ROADMAP.md doc/TESTING.md` 四处都能命中；markdownlint 零错误；提交后工作区干净。

## 5. 优先级与并行性

| 项 | 优先级 | 并行性 | affected_files |
| --- | --- | --- | --- |
| D1 历史测试数标注 | 中 | 可并行（与代码测试无关） | `doc/archive/AUDIT-REPORT-2026-11-27.md`、`doc/archive/AUDIT-REPORT-2026-11-27-r2.md`、`doc/archive/CHANGELOG-DETAIL-2026-12-04.md`、`doc/archive/README.md`、`AGENTS.md`、`README.md`、`doc/ROADMAP.md`、`doc/TESTING.md` |

结论：现役代码、测试和覆盖率没有新问题；本轮只修文档历史口径，让全仓检索不再把 2026-11-27 的快照当成今天的基线。
