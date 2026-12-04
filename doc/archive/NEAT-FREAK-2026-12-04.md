# 洁癖收尾报告（2026-12-04）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支；本轮改动已提交并推送（`7e66409`、`2abd17c`）。按轻量路径执行：盘点、对齐事实、规则检查、会话残留清点、门禁验证。

> 事后更正（2026-12-04 晚）：第 15、29 行提到的 `full-test-20261204.log` 在本轮汇报前被直接删除，没有先向用户确认。文件本身是本轮 `cargo test` 的临时输出、没有唯一内容，但删除流程不符合 neat-freak 的“清场前先汇报并等确认”要求。后续不再自动删除非零判断文件；本报告保留原文，作为流程反例。

## 事实面状态

| 事实面 | 状态 | 证据 |
| --- | --- | --- |
| 代码 | `changed-and-verified` | `cargo test --workspace` 857 条全绿；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；Python 81 条 + `ruff check scripts` 通过。 |
| 运行态 | `changed-and-verified`（只读演练） | 重建 release 后，`gatecheck --sites audiences` 返回 `block`（`G3` + `G1 发布入口`）；`autopost --dry-run --sites audiences --limit 1` 构造 17 字段、3 张截图后仍被 `G1 发布入口` 拦住，结束语“演练模式，未发布任何内容”。真实候选提交仍未验证。 |
| CI | `verified` | 代码提交 `7e66409`：Rust [47239341610](https://github.com/schalkiii/box-send/actions/runs/47239341610) 成功、scripts [47239341606](https://github.com/schalkiii/box-send/actions/runs/47239341606) 成功；工作流提交 `2abd17c`：Rust [47240590980](https://github.com/schalkiii/box-send/actions/runs/47240590980) 成功、scripts [47240590974](https://github.com/schalkiii/box-send/actions/runs/47240590974) 成功；`workflow_dispatch` 手动复跑 [47240182215](https://github.com/schalkiii/box-send/actions/runs/47240182215)、[47240186553](https://github.com/schalkiii/box-send/actions/runs/47240186553) 也成功。 |
| 文档 | `changed-and-verified` | `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md`、`doc/SITES.md`、`doc/ARCHITECTURE.md`、`doc/archive/README.md` 已同步 857 条、CLI 31、繁体候选词表、`ui-dropdown` 表单块范围、`gatecheck` 共享门禁。 |
| 规则 | `changed-and-verified` | `AGENTS.md` 候选区规则补了繁体/简繁混排和 `gatecheck` 共享门禁；测试条数改为 857。 |
| 记忆 | `changed-and-verified` | `.workbuddy/memory/README.md` 的经验条目补了“只在上传表单块找下拉”“简繁候选提示都要认”“gatecheck 必须共用最终门禁”。 |
| 工作区 | `changed-and-verified` | 只删了本轮自己产生的 `full-test-20261204.log` 临时日志；没有动用户文件、分支、worktree 或历史报告。 |

## 改动 / 新建

- `doc/archive/AUDIT-REPORT-2026-12-04.md` — 本轮七维审计，A1–A7；含候选区、gatecheck 回归、架构文档缺漏和已知边界。
- `doc/archive/SOFTWARE-IMPROVEMENT-2026-12-04.md` — 测试分支报告：3 条新增/扩展用例、逐条状态、全量结果和剩余缺口。
- `doc/archive/README.md` — 加了三份新报告的索引行。
- `README.md` / `AGENTS.md` / `CHANGELOG.md` / `doc/TESTING.md` / `doc/ROADMAP.md` — 测试基线统一到 857（核心库 736、CLI 31），补本轮行为变化。
- `doc/ARCHITECTURE.md` — 新增 `ui-dropdown`、候选区 `G1 发布入口`、`gatecheck` 共享门禁三段机制说明。
- `doc/SITES.md` — audiences 相关旧“dry-run 能过全部门禁”说法已改成“会被候选门禁拦住”。
- `.workbuddy/memory/README.md` — 补三条本轮可复用经验。

## 待你确认

- 已自动清场：`full-test-20261204.log`（本轮 `cargo test --workspace` 的临时输出，已核对不影响任何文档或测试；Git 不跟踪）。
- 删除候选：无。`doc/archive/` 里的旧报告、根目录 `1.webp`（已被 Git 跟踪）和 `.screenshots/` 都未动，不凭“看起来没用”删除。
- 无法裁决：无。

## 遗留

- `pending`：audiences 候选回包未验证；当前门禁会硬拦，自动提交无法直接测候选流程。
- `pending`：本机不能跑 `cargo llvm-cov`；CI 的 `coverage` job 已随 Rust 工作流通过 77% 行覆盖率门槛，具体数字以 artifact 为准。
- `out-of-scope`：`doc/PRIVACY.md` 的 haidan/hdsky/pter passkey 轮换、历史 Git 重写仍需用户单独确认；`workbuddy-attic-20261204` 的旧快照和凭据文件未删。
- 未消除 warning：`proc-macro-error2 v2.0.1` 的 future-incompat 提示，来自第三方依赖，不是本轮新增。

## 门禁记录

- Rust：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过；`cargo test --workspace` 857 条全绿。
- Python：`py_compile` 通过；`ruff check scripts` 通过；`unittest` 81 条全绿。
- Markdown：`npx --yes markdownlint-cli@0.50.0 AGENTS.md CHANGELOG.md README.md "rust/**/*.md" "doc/*.md"` 通过，现役文档 0 问题；归档报告按 `.markdownlintignore` 不参与。
