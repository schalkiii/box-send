# 2026-12-16 全仓审计（第 149 轮）

审计基点：`d52009f` + 工作区 12-16 青蛙退审修复（5 个未提交文件）。审计方法：通读现役文档与项目规则，核对运行配置 `boxsend.json`，静态扫描代码与测试，复跑 Python 测试 / Ruff / Markdown 检查，并复核最近一周提交。本报告只记录可复核的问题；修复在后续轮次执行。

## 1. 现状描述

- 分支 `master`，最新提交 `d52009f`（`v0.2.2-68-gd52009f`）；工作区有 12-16 青蛙简介修复 5 个文件未提交。
- Rust workspace 3 个 crate：`bsend` 核心库 45 个源文件约 62,808 行，`bsend-cli` 3 个文件约 4,387 行，`bsend-gui` 15 个文件约 4,084 行；另有 4 个集成测试文件约 6,124 行（`coverage_e2e.rs` 4,993 行）。
- Python 维护脚本 37 个文件约 8,240 行；`pytest scripts/tests -q` 105 条通过，`ruff check scripts` 通过。
- 运行配置 `%LOCALAPPDATA%\BoxSend\boxsend.json`：148 个配置站，自动发种白名单 44 个，当前含 `agsvpt`、`gtk`，不含已移除的 `cspt`、`iloli`；`reseedRules` 中 34 个站配了 `titleMaxLen=200`，`cangbao`、`ptfans` 有规则但没配标题长度，8 个站没配规则。
- 现役文档 9 份 + `README.md` / `AGENTS.md`；`markdownlint AGENTS.md CHANGELOG.md README.md doc/*.md` 通过。仓库无 `TODO` / `FIXME` / `todo!` / `unimplemented!`。
- 上一轮遗留：`reseed/form.rs` 与 `reseed/tests.rs` 含青蛙简介顺序与 MediaInfo 清理改动，`AGENTS.md`、`CHANGELOG.md`、`doc/SITES.md` 同步未提交；`release bsend.exe` 已重编。

## 2. 问题清单（七维度）

| 编号 | 维度 | 位置 | 问题描述 | 严重度 | 影响范围 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | 文档一致性 | `doc/SITES.md` 第 9 行、2.5 标题与表 | 标题和白名单数仍写 46，表内仍是已移除的 `cspt`、`iloli`，没有现行 `agsvpt`、`gtk` | 中 | 读者按文档核对白名单会得到错误名单 | 已修：44 站标题与表，替换两行，脚本核对表行=配置白名单 |
| A2 | 文档一致性 | `doc/SITES.md` 2.4、`doc/OPERATIONS.md` 配置说明 | 一处写 AGSVPT 要配置声明必勾 `tags[4][]` + `52`，另一处和现行配置都没声明；方舟计划入选条件未摸清 | 中 | 后续开发可能照旧文给全站强行勾 52 导致退审 | 已修：统一为“当前配置不声明必勾，不自动勾 52” |
| A3 | 文档一致性 | `README.md` 文档表、`doc/OPERATIONS.md` `assist.autoReseedSites` | 仍写 46 站白名单 | 低 | 与配置、`README` 基线、`ROADMAP` 矛盾 | 已修：改为 44 站并写清 12-05 移除 `cspt` / `iloli` |
| A4 | 文档一致性 | `doc/OPERATIONS.md` 状态说明 | `candidate_pending` 写“不挂 qB”，但北洋园候选提交后会把候选种下回挂 qB 保持做种（测试与 `TESTING.md` 已写） | 中 | 运维按文档会误判候选挂 qB 是错误状态 | 已修：改为普通候选不挂，北洋园候选挂回但状态仍是 `candidate_pending` |
| A5 | 文档一致性 | `AGENTS.md` 规则、`doc/ARCHITECTURE.md` 5.5.2、`doc/SITES.md` 多处 audiences 行/说明、`doc/ROADMAP.md` 2.6/第 121 行 | 仍写 audiences 判重“固定走 Kimi WebBridge / 依赖真实浏览器”；代码 `e7a9d5e` 起是直连优先、浏览器只做兜底 | 中 | 排障时会被引向错误通道，忽略直连零结果两种版式 | 已修：全部同步为直连优先（系统 curl；reqwest 兜底）、挑战/登录/非结果页才走 Kimi；复审又抓到 SITES 三处表格与说明漏改，已一并改掉 |
| A6 | 文档一致性 | `doc/TESTING.md` 当前基线、`README.md` 基线、`AGENTS.md` 命令注释、`doc/ROADMAP.md` 基线；`doc/TESTING.md` 第 150 行 | 测试数仍写 1067 / 核心 916；第 150 行 CLI 单测写 32 与同文件基线 CLI 46 矛盾 | 低 | 基线数字不可信 | 已修：按本轮全量结果统一更新为 1073 / 核心 922，CLI 46 |
| A7 | 代码写法 | `rust/crates/bsend/src/lib.rs` `atomic_write` | Windows 并发写同一目标时，`std::fs::rename` 可能被短暂占用返回 os error 5 / 32 / 33；12-16 全量并行测试实际复现过一次 `os error 5`，失败即丢弃写入 | 高 | 多线程/多进程写状态、缓存、台账时偶发整次写入失败 | 已修：加 Windows 瞬时错误退避重试（5/10/20/40/80ms，最多 6 次），永久错误仍立即失败并清临时文件 |
| A8 | 代码写法 | `rust/crates/bsend/src/reseed/form.rs` `quote_qingwa_thanks` | 只认 `\n\n` 分段和首段含“感谢”；CRLF 换行或首段是“说明：…”时不会包 `[quote]`，仍可能被青蛙退审；`[quote=...]` 写法会被重复包 | 中 | 青蛙简介退审复现风险 | 已修：兼容 CRLF/`\n\n`、首段“感谢”或“说明”开头、`[quote]`/`[quote=...]` 判已引用；海报顺序保持不变 |
| A9 | 代码写法 | `rust/crates/bsend/src/sites/nexusphp.rs` `uses_kimi_search` 注释 | 注释仍写“是否必须走 Kimi WebBridge”，与实际“直连优先、浏览器兜底”不符 | 低 | 误导读代码的人 | 已修：注释同步 |
| A10 | 测试严谨性 | `reseed/tests.rs`、`lib.rs` 单测 | A7/A8 修复缺少对应回归：没有 CRLF/说明段落用例，也没有 Windows 错误码判定用例 | 中 | 同上两个缺陷可能回归 | 已修：新增 `qingwa_quotes_crlf_thanks_and_explanation_paragraphs`、`transient_rename_errors_cover_windows_sharing_codes` |
| A11 | 文档一致性 | `.workbuddy/memory/README.md` | 记忆写 `candidate_pending` 一律“不挂 qB”、只有 `lajidui` 才按 8 MiB 重建、肉丝 10571“等审核”（现状早已确认做种）；与现役文档和代码不一致 | 低 | 下次会话会带上过期口径 | 已修：同步候选状态、片数上限名单和肉丝现状口径 |
| B1 | 测试覆盖率（既有缺口） | `doc/TESTING.md` 第 6 节 | 已知缺口保留：真实站点网络命令、GUI 真实窗口渲染、`kimi.rs` 空会话新建标签页回放、`coverage_e2e` 其他业务分支、脚本组合/坏输入端到端、qB 4 万条批量路径逐条核对 status；本地 GNU 工具链不能跑 `llvm-cov`，覆盖率以 CI 最近 82.00% / 门槛 77% 为准 | 中 | 不影响本轮改动，但未达到“零缺口”收敛 | 未关闭：需后续测试分支逐项补，或由用户确认接受外部/环境限制 |
| B2 | 架构/代码写法（既有结构项） | `reseed/tests.rs` 9,069 行、`commands.rs` 3,622 行 | 两个文件偏大，测试与命令处理都集中；不影响正确性，属于维护性观察 | 低 | 改动时定位成本偏高 | 观察，不阻断；未有本轮新引入问题 |

其余维度结论：**文档缺漏**未发现关键使用方式缺文档（新行为已在 `ARCHITECTURE` / `OPERATIONS` / `SITES` / `CHANGELOG` 有落点）；**架构优化点**本次未发现新增高价值项（核心/CLI/GUI 分层、站点适配拆分、统一 `atomic_write` 均在位）；**工程规范**未发现新增问题（无未跟踪文件、脚本可执行位测试在位、无 TODO/FIXME、无调试残留）。

## 3. 改进建议

- **A6**：本轮全量测试后，把 `README.md`、`AGENTS.md`、`doc/TESTING.md`、`doc/ROADMAP.md` 的条数统一为实测值，并修正 `TESTING.md` 第 150 行 CLI 单测数；验证：`markdownlint` + 逐文件 grep 无旧数字。
- **A7**：`rust/crates/bsend/src/lib.rs` 增加 `rename_with_retry` / `is_transient_rename_error`，只重试 Windows 5/32/33；验证：`cargo test -p bsend --lib atomic_write` 重复运行 + 全量 `cargo test --workspace`。
- **A8/A10**：`form.rs` 与 `tests.rs` 补 CRLF/说明/`[quote=...]` 用例；验证：`cargo test -p bsend --lib qingwa`。
- **A11**：按 code-review 的文档同步原则修订 `.workbuddy/memory/README.md`；验证：只读 diff 与现役文档逐条对照。
- **B1**：在 `doc/ROADMAP.md` 测试分支按优先级逐项关闭；环境性限制（本地 llvm-cov、真实站点网络）如无法自动化，需要用户明确 `waived`，不能算已关闭。
- 受影响文件：`README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/SITES.md`、`doc/OPERATIONS.md`、`doc/ARCHITECTURE.md`、`doc/TESTING.md`、`doc/ROADMAP.md`、`.workbuddy/memory/README.md`、`rust/crates/bsend/src/lib.rs`、`rust/crates/bsend/src/reseed/form.rs`、`rust/crates/bsend/src/reseed/tests.rs`、`rust/crates/bsend/src/sites/nexusphp.rs`。

## 4. 优先级与并行性

1. **P0（串行）**：A7 + A10 的 Windows 原子写重试与回归测试（`lib.rs`）。
2. **P0（串行）**：A8 + A10 的青蛙 quote 兼容与回归测试（`form.rs` / `tests.rs`）。
3. **P1（可与 P0 并行）**：A1–A6 文档一致性修正（不同文档文件，写作用域与 P0 无重叠）。
4. **P1（串行在文档之后）**：A11 项目记忆同步。
5. **P2（后续测试分支）**：B1 覆盖缺口逐项；B2 仅记录。

所有修复完成后必须按 `verification-before-completion` 重跑 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`pytest scripts/tests -q`、`ruff check scripts`、`markdownlint`，并在最后一次改动后重做全仓复审。