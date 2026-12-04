# 项目审计报告（2026-12-04 r8）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支，HEAD `7a0b82e`。本轮是 r7 修复后的复审，只读审计，不改代码。

## 一、现状描述

- 规模：68 个 `.rs` 文件、约 63,700 行 Rust；54 个 `.md` 文件、约 6,100 行文档；8 个 Python 测试文件。
- 结构：`bsend` 核心库负责配置、覆盖库、站点适配、转种、审核回访；`bsend-cli` 负责命令层；`bsend-gui` 负责桌面界面；`scripts/` 放仓库脚本和 Python 回归。
- 质量基线：Rust 全 workspace **894 条**、Python **83 条**全绿；fmt、clippy、markdownlint 通过；CI 行覆盖 **27,318 / 33,997 = 80.35%**；Rust run [47275492772](https://github.com/schalkiii/box-send/actions/runs/47275492772) 四 job 全绿，r7 文档提交 `7a0b82e` 的 scripts run [47275965756](https://github.com/schalkiii/box-send/actions/runs/47275965756) 全绿。
- 真实候选：audiences 的 Poirot 候选 [https://audiences.me/details.php?id=753959](https://audiences.me/details.php?id=753959) 仍在候选区等审核；这是唯一未闭环的外部样本，不是代码缺陷。

## 二、七维结论

1. **文档一致性**：未发现矛盾。894 条基线、80.35% 总覆盖、`spa.rs` 63.0% 已同步到 `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md`；r7 审计、修复、洁癖三份报告已进 `doc/archive/README.md`。r7 的历史报告保留当时的 80.32%，补记了 80.35 的结果。
2. **文档缺漏**：未发现关键缺漏。SPA 判重、发后定位、完整 IMDb URL、Windows 保留名、临时目录同秒不碰撞都已写进 `doc/TESTING.md`；候选状态、CLI 命令和站点边界都有现役说明。
3. **架构优化点**：未发现需要拆分的耦合。`spa.rs` 仍围绕 PeerGo 适配一个职责；r7 只加了一个 `imdb_id` 辅助函数和两个小保护，没有出现职责扩散。现有覆盖率 63.0%，拆文件不会直接降低维护成本。
4. **代码写法**：r7 的 S1–S3 已复验：完整 IMDb URL 能取到 `tt1234567`；`CON`/`con.txt` 加 `_` 前缀，`Movie.` 去结尾点；同标题连续 50 次得到 50 个不同临时目录。没有发现新的冗余、潜在 bug 或命名问题。
5. **测试覆盖率**：S1 已关闭。总行覆盖 80.35%，高于 80% 的 golden 目标；`spa.rs` 从 47.5% 升到 63.0%。低于总覆盖的残余是 `bsend-cli/src/main.rs` 27.6%、`imagebed.rs` 51.9%、`commands.rs` 52.1%、`reseed/tags.rs` 55.5%、`reseed/post.rs` 57.0%，属于后续可选测试项，不是本轮新发现的功能缺陷，不阻塞 golden。
6. **测试严谨性**：未发现“跑通即通过”。SPA 单测 18 条、CLI 冒烟 14 条、GUI 22 条都有明确输入和断言；r7 的三条缺陷都是先有失败断言再修，修复后全量 894 条全绿。真实候选提交、候选状态、候选审计和 CLI/GUI 展示都有测试或真实只读回放。
7. **工程规范**：未发现新问题。fmt、clippy、Rust 894 条、Python 83 条、markdownlint 和两个 CI workflow 均通过；工作区干净；没有未跟踪产物进仓库；提交历史按功能/测试/文档分开。

## 三、问题清单

| 编号 | 位置 | 问题描述 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- |
| — | — | 本轮未发现新的高/中/低缺陷。 | — | — |
| R1 | `imagebed.rs`、`reseed/tags.rs`、`reseed/post.rs`、`bsend-cli/src/main.rs` | 这些文件行覆盖低于总覆盖（51.9% / 55.5% / 57.0% / 27.6%），但都已有行为测试或端到端路径，且总覆盖已达 80.35%。 | 已知残余，不阻塞 | 后续可选补测；不影响当前发种、候选、CLI/GUI 功能。 |
| R2 | audiences 候选页 | 候选仍在等站点审核，没有真实“批准后自动挂回”的站点样本。 | 外部等待 | 不能伪造样本；代码路径已有单测和 dry-run，等站点侧动作。 |

## 四、改进建议

- R1 如果继续做，只按测试分支单独补 `imagebed.rs` 的 MIME/扩展名/图片解析边界，再补 `tags.rs` 和 `post.rs`；一次只做一个模块，不和功能改动混做。验证方式：对应模块单测 + `cargo test --workspace` + CI lcov 该文件行覆盖上升。
- R2 不做代码改动。等 audiences 审核通过后跑 `bsend followup --sites audiences --dry-run` 确认候选标记消失，再按现有 `settle`/`pull` 路径挂回；如果站点侧仍不批，保留 `candidate_pending`，不重发、不伪造批准。
- 涉及文件：R1 仅测试文件和对应模块；R2 无代码文件。

## 五、优先级与并行性

| 顺序 | 建议 | 优先级 | 并行性 | affected_files |
| --- | --- | --- | --- | --- |
| 1 | R1 可选补测 | 低 | 可并行（模块间无写集重叠，但按项目纪律串行做） | `rust/crates/bsend/src/imagebed.rs`、`rust/crates/bsend/src/reseed/tags.rs`、`rust/crates/bsend/src/reseed/post.rs` 及各自 `mod tests` |
| 2 | R2 等候选审核 | 外部等待 | 不可并行（依赖站点侧） | 无 |

结论：r7 修复后复审没有发现新的代码、文档、架构、测试严谨性或工程规范问题。当前达到 golden 交付标准：真实候选已提交并落在候选区，GUI/CLI 候选状态有覆盖，Rust 894 条 / Python 83 条全绿，CI 行覆盖 80.35%，fmt、clippy、markdownlint 和两个 workflow 全绿，工作区干净。唯一未闭环是 audiences 候选审核这一外部等待项，不用假数据补。
