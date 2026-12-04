# 软件改进报告（2026-12-04）

分支：**测试优化**（`software-improvement/testing.md`）。本轮只动测试和必要的实现修正；发现的两个真实缺口先登记在 `AUDIT-REPORT-2026-12-04.md`，再按项目规则修实现并补回归测试。

## 1. 覆盖率缺口分析（本轮变更模块）

| 模块 | 现有覆盖 | 缺口（量化） | 风险 |
| --- | --- | --- | --- |
| `reseed/audit.rs` 候选区提示 | 简体命中、普通页不命中、候选页门禁阻断，共 2 条测试 | 繁体/简繁混排 3 类输入未覆盖；`candidate_only_notice` 的否定分支只测了 1 个普通页 | 繁体站点可能漏拦，候选回包被误记成正式发布 |
| `reseed/form.rs` 自定义下拉 | 完整 `ui-dropdown` 表单解析与回填 1 条 | “导航栏也有同名/异名 `ui-dropdown`”未覆盖；`select_options`、`custom_dropdown_blocks`、`custom_dropdown_names` 的表单块/整页回退两条路径没有隔离断言 | 导航筛选下拉可能被算成提交字段，造成假缺口 |
| `bsend-cli/commands.rs` 的 `gatecheck` | 无 CLI 级门禁测试；只有真实 `gatecheck --sites audiences` 手工证据 | `gatecheck_gate_results` 的候选区路径 0 条；CLI 分派是否走共享门禁没有断言 | 以后复制一套判断，演练看不到候选门禁 |

量化基线：本轮开始前 Rust 全 workspace 855 条、Python 81 条；变更模块新增 2 条测试、扩展 1 条测试后为 857 条。CI 行覆盖率门槛仍是 77%，最近一次记录约 80%；本机 Windows GNU 工具链不能跑 `cargo llvm-cov`，因此不伪造本地覆盖率数字。

## 2. 测试计划

| 用例 | 测试目标 | 输入构造 | 预期检查点 |
| --- | --- | --- | --- |
| `candidate_only_notice_is_reported_without_guessing_waitcheck`（扩展） | 候选提示简繁都能识别 | 简体、繁体、简繁混排三句候选提示 + 一句普通上传页 | 前三句 `Some`，普通页 `None` |
| `gatecheck_surfaces_candidate_only_gate`（新增） | CLI 演练同样看到候选门禁 | `drill_release()` + 最小 `PreparedUpload`，`form_html` 含上传表单和表单外候选提示 | 结果里有 `G1 发布入口` 且为 `Block` |
| `custom_dropdown_scans_only_upload_form_block`（新增） | 导航下拉不污染提交字段 | 整页先放导航 `ui-dropdown name=nav_filter`，再放含 file/textarea 的上传表单和 `name=type` 下拉 | `custom_dropdown_names` 只返回 `["type"]`；`select_options("type")` 只返回表单里的 `402/剧集` |

## 3. 增补与修正

1. **候选提示补繁体词表**：`candidate_only_notice` 增加“進入候選區”“候選區等待審核”“不支援直接發布”“不支援直接发布”“不支持直接發布”。只做识别和门禁，不替站点勾 `waitcheck`。
2. **`gatecheck` 抽出窄入口**：新增 `gatecheck_gate_results`，`cmd_gatecheck` 只调它；测试直接喂构造好的上传字段，证明候选区门禁在 CLI 演练结果里也存在。
3. **自定义下拉限定上传表单块**：`select_options`、`custom_dropdown_blocks`、`custom_dropdown_names` 先用 `upload_form_block(page).unwrap_or(page)` 收窄；找不到上传表单时才回退整页。新增导航下拉隔离测试。

这三项都是最小改动，没有改站点配置、没有改发布流程、没有新增依赖。

## 4. 执行结果

| 检查 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过（仅 `proc-macro-error2` future-incompat 提示，不是本轮新增） |
| `cargo test --workspace` | **857 条全绿**：核心库 736、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 31、`cli_smoke` 5、GUI 22 |
| Python `py_compile` + `ruff check scripts` | 通过 |
| Python `unittest` | **81 条全绿** |
| 新增用例逐条状态 | 3 条全部通过，无跳过、无顺序依赖 |

真实只读复跑（release 重建后）：

- `bsend gatecheck --sites audiences`：`block`，同时出现 `G3 必填字段:简介图片全被剪掉（0 张可用）` 和 `G1 发布入口:站点明写当前账号只能进候选区……`。
- `bsend autopost --dry-run --sites audiences --limit 1`：构造 17 字段、注入 3 张截图，最后仍被 `[block] G1 发布入口` 拦住，结束语“演练模式，未发布任何内容”。

覆盖率提升情况：新增用例覆盖了“候选提示繁体/混排”“gatecheck 候选门禁”“导航下拉隔离”三个此前没有断言的路径。代码提交 `7e66409` 的 Rust CI [47239341610](https://github.com/schalkiii/box-send/actions/runs/47239341610) 和 scripts CI [47239341606](https://github.com/schalkiii/box-send/actions/runs/47239341606) 均成功；Rust 工作流里的 `coverage` job 通过 77% 行覆盖率门槛，具体数字以 artifact 为准。本机没有 `cargo llvm-cov`，不把测试条数冒充行覆盖率。

## 5. 仍未覆盖

- `gatecheck` 的完整 CLI 端到端仍缺：当前测试覆盖“共享入口 + 候选门禁”，没有起假站点跑 `cmd_gatecheck` 全流程。
- `custom_dropdown_names` 只测了“有上传表单”的分支；页面完全没有上传表单时回退整页的行为没有单独断言。
- 归档 Markdown 不在 lint 门禁内，历史报告格式问题不追。

## 6. 涉及文件

- `rust/crates/bsend/src/reseed/audit.rs`
- `rust/crates/bsend/src/reseed/form.rs`
- `rust/crates/bsend/src/reseed/tests.rs`
- `rust/crates/bsend-cli/src/commands.rs`
- `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md`、`doc/ARCHITECTURE.md`
