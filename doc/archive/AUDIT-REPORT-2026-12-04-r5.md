# 项目审计报告（2026-12-04 复审 r5）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。对象是 r4 候选闭环提交后的 CLI 命令层覆盖和 golden 交付差距，不重复审计已经关闭的候选逻辑。

## 一、现状描述

- 仓库是 Rust workspace（`bsend` 引擎、`bsend-cli`、`bsend-gui`），另有 Python 维护脚本和 Swift 原版；当前跟踪 68 个 `.rs` 文件、约 63,210 行 Rust，48 个 `.md` 文件、约 5,863 行文档。
- r4 功能提交 `3e675ee` 已推送：真实候选提交、候选状态、候选回访、统计排除、`bsend audit` 候选桶、CLI/GUI 候选文案和 r4 三份报告都在远端。r4 文档补证提交 `217dc40` 也已推送。
- 审计时门禁：Rust 全 workspace 885 条、Python 83 条全绿；本轮测试分支补到 889 条（新增 `cli_smoke` 4 条）。`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过；markdownlint 零错误。
- CI：Rust run [47270483940](https://github.com/schalkiii/box-send/actions/runs/47270483940) 的 windows、覆盖率、ubuntu、MSRV 1.88 四个 job 全绿；scripts run [47270483836](https://github.com/schalkiii/box-send/actions/runs/47270483836) 的 markdown、syntax 两个 job 全绿。CI 行覆盖率 26,761 / 33,866 = **79.02%**，门槛 77%。
- 本机仍不能跑 `cargo llvm-cov`：GNU 缺 `profiler_builtins`，MSVC 的 `link.exe` 解析到 `C:\Program Files\coreutils\bin\link.exe`。覆盖率数字只能从 CI 的 `lcov.info` artifact 读取。

## 二、问题清单

| ID | 位置 | 问题描述 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- |
| S1 | `rust/crates/bsend-cli/src/commands.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs` | CLI 命令层覆盖不足：`cmd_sites` 0/164 行、`cmd_stats` 0/30、`cmd_cookies` 0/92、`cmd_inbox` 0/108、`cmd_followup` 0/71；`commands.rs` 整体只有 752/2,067 行（36.4%）。`sites` 的 JSON/Markdown/人读三种输出、Cookie 过期与鉴权判断、`stats` 的候选排除都没有 CLI 级回归，重构输出格式时测试不会红。**本轮已解决**：补 `sites`、`stats`、`cookies`、`report` 四组 CLI 冒烟。 | 中 | 审计时用户可见的 CLI 报表可能悄悄退化；补后 CI 行覆盖率 80.02%，越过 80% 目标。 |
| S2 | `rust/crates/bsend/src/review.rs`、`rust/crates/bsend/src/reseed/post.rs` | 候选审核通过后的自动挂回只有单元测试和真实 dry-run，没有真实“候选被批准”样本。 | 低 | 外部站点审核时间不可控；不是代码缺陷，但不能声称已经真实验证。 |
| S3 | `rust/crates/bsend-cli/src/main.rs` | `main.rs` 行覆盖 25/105（23.8%），主要是参数分派和错误出口；审计时已有 10 条 `cli_smoke`，补后 14 条，但只覆盖部分命令。 | 低 | 参数分派改错时可能只靠人工发现；收益低于 S1 的命令层测试。 |

七维结论：

1. 文档一致性：本维度未发现新问题。r4 的 885 基线、候选审计桶、候选页结构、`candidate_pending` 待跟进规则已同步到 `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md`、`doc/ARCHITECTURE.md`、`doc/OPERATIONS.md`、`doc/SITES.md`。
2. 文档缺漏：本维度未发现新的关键缺漏。CLI 命令的用法在 `README.md` 和 `doc/OPERATIONS.md` 有入口；候选提交的唯一受控入口仍是 `bsend reseed --candidate --yes`，GUI 不提供提交按钮。
3. 架构优化点：本维度未发现新问题。候选状态继续走 `CoverageStatus`、`review.rs`、`reseed.rs` 的分层；审计纠正复用 `poststats::row_identity`；CLI/GUI 只做展示，没有复制业务判断。
4. 代码写法：本维度未发现新的高/中问题。`cmd_sites`、`cmd_stats`、`cmd_cookies` 是纯展示或本地读取逻辑，没有网络副作用，适合直接用临时配置做 CLI 冒烟。
5. 测试覆盖率：S1 是审计时唯一中等级问题，已补 `sites`、`stats`、`cookies`、`report` 四组真实二进制冒烟，`cli_smoke` 从 10 条增至 14 条，Rust 全 workspace 从 885 条增至 889 条；CI 行覆盖从 79.02% 升到 80.02%。`spa.rs` 47.5%、`imagebed.rs` 51.9%、`tags.rs` 55.5%、`post.rs` 57.0% 仍是后续测试缺口，但不影响本轮 CLI 目标。
6. 测试严谨性：候选审计和候选状态测试都断言了具体输出/状态，不是只看“跑通”；但 `sites`、`stats`、`cookies` 三个用户可见命令没有 CLI 级断言，属于 S1 的具体缺口。
7. 工程规范：fmt、clippy、Rust 889 条、Python 83 条、markdownlint 和 CI 全部通过；`git status` 干净。S2 是外部样本缺口，S3 是低优先级覆盖缺口。

## 三、改进建议

### S1 补 CLI 命令层冒烟并冲到 80% 行覆盖

- 具体做法：在 `cli_smoke.rs` 增加三组真实二进制测试，全部使用临时目录和最小配置，不连 qB、不请求外网：
  1. `sites`：一份含启用/停用站点、`pausedSites`、`reseedPausedSites`、`formcheck.json`、`pieces-cache.json`、`cookies.json` 的临时配置，分别跑 `sites --json`、`sites --md` 和不带参数，断言 JSON 字段、Markdown 表头/转义、人读表头。
  2. `stats`：临时 `auto-audit.jsonl` 同时放正式 `posted` 和同站点同 key 的 `candidate_pending`，分别跑 `stats` 和 `stats --json`，断言候选被排除、正式条数正确。
  3. `cookies`：临时配置含一个已配置站点和一个缺失站点，`cookies.json` 含带鉴权字段且未过期、已过期两组 cookie；跑 `cookies`、`cookies --all` 和非法 `--from nope`，断言站点行、过期标记、鉴权列和错误提示。
  4. `report`：同一份索引先不落盘，跑 `report` 断言“索引是空的”；再写入一条 `seeding` 内容，跑 `report --top 5 --json`，断言覆盖报告表头、站点行和 JSON 落盘。
- 涉及文件：`rust/crates/bsend-cli/tests/cli_smoke.rs`。
- 验证方式：`cargo test -p bsend-cli --test cli_smoke` 全绿（14 条）；CI run [47272651168](https://github.com/schalkiii/box-send/actions/runs/47272651168) 的覆盖率 job 通过，行覆盖 27,098 / 33,866 = **80.02%**。

### S2 候选批准样本继续等站点

- 具体做法：不伪造批准样本；候选页仍是“候选种子”时只跑只读 `followup --dry-run`。等 audiences 审核通过后，用真实 `bsend followup --sites audiences` 回放，确认 `CandidatePending` 放行后能下载并挂回 qB。
- 涉及文件：`doc/OPERATIONS.md`、`doc/ROADMAP.md`（只更新证据，不改代码）。
- 验证方式：候选详情页不再有候选标记后，跑真实 `followup`；检查覆盖状态从 `candidate_pending` 变为做种类状态，并核对 qB tracker 和校验进度。

### S3 主入口覆盖率保持低优先级

- 具体做法：不为 `main.rs` 的参数分派硬造测试；后续新增命令时在 `cli_smoke.rs` 补一条真实二进制冒烟即可。
- 涉及文件：`rust/crates/bsend-cli/src/main.rs`（只读评估）、`rust/crates/bsend-cli/tests/cli_smoke.rs`。
- 验证方式：新增命令必须有至少一条 `cli_smoke`；`main.rs` 覆盖不作为独立门槛。

## 四、优先级与并行性

| 优先级 | 建议 | 并行性 | affected_files |
| --- | --- | --- | --- |
| 1 | S1 CLI 命令层冒烟与 80% 覆盖 | 需串行改同一测试文件 | `rust/crates/bsend-cli/tests/cli_smoke.rs` |
| 2 | S2 候选批准样本 | 需等站点审核，不能并行 | `doc/OPERATIONS.md`、`doc/ROADMAP.md` |
| 3 | S3 主入口覆盖 | 可并行，但本轮不做 | `rust/crates/bsend-cli/tests/cli_smoke.rs` |

S1 和 S3 都改 `cli_smoke.rs`，写作用域重叠，不能并行；本轮只做 S1。S2 受外部审核阻塞，不伪造样本。

## 五、审计结论

r4 的候选闭环没有留下新的高/中代码缺陷；审计时真正影响 golden 交付的是 S1：CLI 命令层有三个用户可见命令完全没有 CLI 级测试，整体行覆盖停在 79.02%。本轮补了 `sites`、`stats`、`cookies`、`report` 四组真实二进制冒烟，Rust 全量到 889 条，CI 行覆盖到 80.02%，S1 关闭；候选批准样本（S2）继续等站点审核，不用假数据充数。
