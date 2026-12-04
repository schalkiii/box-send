# 项目审计报告（2026-12-04）

范围：当前 `master` 工作树（提交 `8837e1e` 之后的未提交改动），Rust workspace、Python 维护脚本、现役文档与归档索引。审计只做只读检查，不改代码；本文是给后续执行 Agent 的改进清单。

> 审计时基线是 855 条。后续测试分支补了简繁候选、gatecheck 回归和下拉表单块隔离，已到 857 条；逐条结果看 `SOFTWARE-IMPROVEMENT-2026-12-04.md`。A1 已补架构文档，A2、A3 已修，A4 的 855 基线已随全量同步改为 857；收尾复审见第 5 节。

## 1. 现状描述

- **规模**：Rust 约 61,655 行（`rust/crates` 下 `.rs` 文件按行统计），三个 crate：`bsend`（引擎）、`bsend-cli`、`bsend-gui`；另有 Swift 原版、Windows 打包脚本和 Python 维护脚本。
- **结构**：站点适配在 `sites/nexusphp/`、`sites/peergo.rs`，转种主流程在 `reseed.rs` 与 `reseed/{form,audit,upload,post,tags,title,tests}.rs`，自动发种在 `autopost.rs`，覆盖/统计在 `coverage.rs`、`report.rs`，门禁在 `gates.rs`；CLI 参数在 `bsend-cli/src/cli.rs`，命令处理在 `commands.rs`。
- **质量基线**：Rust 全 workspace 855 条测试（核心库 735），Python 81 条；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；CI 的 Rust 四 job（MSRV、覆盖率、Windows、Ubuntu）和 scripts 两个 job 均通过。
- **文档**：`doc/` 根目录 8 份现役文档，历史报告在 `doc/archive/`；`README.md`、`AGENTS.md`、`doc/TESTING.md`、`doc/ROADMAP.md` 的测试数已统一到 855。
- **运行态**：`audiences` 上传页已能静态构造 17 字段、8 个下拉；`gatecheck` 现在同时报“简介图片全被剪掉”和“G1 发布入口：候选区”两条阻断。未真发，候选回包未验证。

## 2. 问题清单

| ID | 维度 | 位置 | 问题 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- | --- |
| A1 | 文档缺漏 | `doc/ARCHITECTURE.md` | 没有记录 `ui-dropdown`（hidden input + `data-value`）的解析约定，也没有记录“候选区页面由 `G1 发布入口` 硬拦”的发布门禁语义；现役说明分散在 `SITES.md` 和 `CHANGELOG.md`。 | 中 | 后续维护者只看架构文档时会以为上传下拉仍然是 `<select>`，改解析器或加站点时容易重新引入“字段全是 0、门禁却判已命中”的问题。 |
| A2 | 测试严谨性 | `rust/crates/bsend-cli/src/commands.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs` | `cmd_gatecheck` 原先自己拼 `GateInput` 调 `gates::evaluate`，绕过 `reseed::evaluate_publish_gates`；本轮已改为共享函数，但没有 CLI 级回归测试证明 `gatecheck` 和真实发种用的是同一份最终门禁。 | 中 | 以后有人再在 `cmd_gatecheck` 里复制一套判断，候选区、图片门槛或官方预审可能只在真发时生效，演练结果会骗人。 |
| A3 | 测试严谨性 / 代码写法 | `rust/crates/bsend/src/reseed/audit.rs` | `candidate_only_notice` 只匹配简体词“进入候选区 / 候选区等待审核 / 不支持直接发布”；繁体页面（“進入候選區 / 候選區等待審核 / 不支援直接發布”）或简繁混排会漏拦。 | 中 | 繁体 NexusPHP 站点的候选区页面可能被当成普通上传页，候选回包会被误记成正式发布；当前 `audiences` 是简体，所以现场没暴露。 |
| A4 | 文档一致性 | `AGENTS.md` | 常用命令注释仍写“当前 852 条”，与 README/TESTING/ROADMAP 的 855 不一致。 | 低 | 接手的人会按旧基线判断测试是否跑全；本轮已改为 855。 |
| A5 | 测试覆盖率 | 全局 | 本机 Windows GNU 工具链不能跑 `cargo llvm-cov`（缺 profiler runtime），只能看 CI 的 77% 行覆盖率门槛；GUI 仍只有 22 条不依赖窗口的纯状态/配置/后台任务测试，真实窗口渲染和按钮可用性靠手工。 | 低（已知边界） | 本地无法复现覆盖率数字；GUI 交互回归仍可能漏。属于 `ROADMAP.md` 已登记项，不是本轮新问题。 |
| A6 | 工程规范 / 安全 | `doc/PRIVACY.md` | 公开 Git 历史里仍有真实形态的 passkey，haidan、hdsky、pter 三个站点待轮换；历史重写未执行。 | 高（已知，需用户操作） | 凭据泄露风险；不能在代码或文档里自行动手轮换，必须先由用户在站点操作。属于已登记的用户侧待办，不是本轮新问题。 |
| A7 | 文档维护 | `doc/archive/*.md` | 归档报告里有若干 Markdownlint 问题（MD012、MD029、MD028 等），现役文档 lint 为 0；归档按项目规则不纳入 CI lint。 | 低 | 只影响直接打开归档时的排版，不影响现役结论；不建议为了历史报告改内容。 |

七个维度结论：

1. **文档一致性**：现役测试数已同步；A4 已修。`SITES.md` 的 audiences 旧“dry-run 过全部门禁”说法已改成“会被候选门禁拦住”。未发现新的现役文档与代码矛盾。
2. **文档缺漏**：A1 是唯一实质缺漏；其余关键机制在 `ARCHITECTURE.md`、`OPERATIONS.md`、`SITES.md` 有对应段落。
3. **架构优化点**：本轮已消除 `cmd_gatecheck` 与 `evaluate_publish_gates` 的重复门禁装配；未发现新的跨层耦合或循环依赖。
4. **代码写法**：A3 的词表覆盖不足；未发现新的死代码、未使用导入或明显复制粘贴。
5. **测试覆盖率**：新候选门禁有引擎级测试；缺 CLI 级回归（A2）和繁体词表测试（A3）。覆盖率数字以 CI 为准，A5 是工具链边界。
6. **测试严谨性**：A2 是“共享函数没有行为级回归”的典型；A3 是“只测简体样本”的边界缺口。其余新测试都有明确断言，不是只跑通。
7. **工程规范**：fmt、clippy、Rust/Python 测试、现役 Markdown lint 均通过；归档 lint 问题和隐私轮换是已知项，不构成本轮新增工程问题。

## 3. 改进建议

### P1（中）补繁体候选区词表

- **做法**：在 `candidate_only_notice` 里增加繁体/混排词：“進入候選區”“候選區等待審核”“不支援直接發布”“不支持直接發布”（最后一条已覆盖简体“不支持直接发布”之外的混排情况）。保持只做提示/门禁，不替站点勾 `waitcheck`。
- **涉及文件**：`rust/crates/bsend/src/reseed/audit.rs`、`rust/crates/bsend/src/reseed/tests.rs`。
- **验证**：新增单测，分别断言简体、繁体、混排三类页面都返回 `Some`，普通上传页返回 `None`；再跑 `cargo test -p bsend --lib candidate_only`。

### P2（中）给 `gatecheck` 加共享门禁回归

- **做法**：在 CLI 侧加一个不依赖真实网络的测试入口，或把 `cmd_gatecheck` 的门禁装配抽成纯函数，测试它返回的 gate 列表与 `evaluate_publish_gates` 一致；最低要求是有一个测试能证明候选区页面在 `gatecheck` 结果里出现 `G1 发布入口`，而不是只在 `autopost` 里出现。
- **涉及文件**：`rust/crates/bsend-cli/src/commands.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs`（或新增 `tests/gatecheck_e2e.rs`）。
- **验证**：跑该测试；再跑 `cargo test --workspace`，确认没有把 CLI 现有 30 条测试打破。

### P3（中）把新机制写进架构文档

- **做法**：在 `doc/ARCHITECTURE.md` 的上传表单解析和发布门禁章节各加一段：`ui-dropdown` 的 hidden input + `data-value` 读取规则；`candidate_only` 的识别范围（表单内 + 整页）和 `G1 发布入口` 的阻断语义。只写机制，不写当天测试条数。
- **涉及文件**：`doc/ARCHITECTURE.md`。
- **验证**：通读 `doc/ARCHITECTURE.md` 相关章节，确认不再出现“上传下拉只有 `<select>`”的旧说法；`npx markdownlint-cli2` 现役文档 0 问题。

### P4（低）保持已知项的边界

- A5、A6、A7 不纳入本轮代码修改：覆盖率以 CI 为准，GUI 窗口测试和隐私轮换是已知边界；归档 lint 不为历史报告改内容。继续在 `ROADMAP.md` / `PRIVACY.md` 保留。

## 4. 优先级与并行性

| 顺序 | 项 | 优先级 | 并行性 | affected_files |
| --- | --- | --- | --- | --- |
| 1 | P1 繁体候选词表 | 中 | 可与 P2 并行 | `rust/crates/bsend/src/reseed/audit.rs`、`rust/crates/bsend/src/reseed/tests.rs` |
| 2 | P2 gatecheck 共享门禁回归 | 中 | 可与 P1 并行 | `rust/crates/bsend-cli/src/commands.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs`（或新增 CLI 测试文件） |
| 3 | P3 架构文档补缺 | 中 | 可与 P1/P2 并行 | `doc/ARCHITECTURE.md` |
| 4 | P4 已知边界 | 低 | 不并行，保持登记 | `doc/ROADMAP.md`、`doc/PRIVACY.md` |

P1 与 P2 的写集没有交集；P3 只改文档，也不与代码写集重叠。执行时仍按“改一处、跑一处测试”的纪律，不要批量改完再统一验证。

## 5. 复审结论（2026-12-04 收尾）

- A1–A4 全部关闭：架构文档补了 `ui-dropdown` 和候选门禁；`gatecheck` 改为共享 `evaluate_publish_gates` 并有 CLI 回归；候选提示覆盖简/繁/混排；测试基线统一到 857。
- 复跑 `gatecheck --sites audiences` 和 `autopost --dry-run --sites audiences --limit 1`，两条只读路径都出现 `G1 发布入口` 阻断，没有把候选回包记成正式发布。
- Rust 全 workspace 857 条、Python 81 条、fmt、clippy、现役 Markdown lint 均通过；代码提交 `7e66409` 的两条 CI 和后续工作流提交 `2abd17c` 的两条 CI 均成功，`workflow_dispatch` 手动复跑也成功。
- 复审未发现本轮改动引入的新阻断项；A5（本机覆盖率工具链、GUI 窗口测试）、A6（passkey 轮换与历史重写）、A7（归档 lint）仍是已知边界，留在 `ROADMAP.md` / `PRIVACY.md`，不算新问题。
