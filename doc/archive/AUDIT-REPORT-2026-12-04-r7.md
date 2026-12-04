# 项目审计报告（2026-12-04 r7）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支，HEAD `ce435be`。本轮只审计，不改代码。

## 一、现状描述

- 规模：68 个 `.rs` 文件、约 63,700 行 Rust；54 个 `.md` 文件、约 6,100 行文档；8 个 Python 测试文件。
- 结构：`bsend` 核心库负责配置、覆盖库、站点适配、转种、审核回访；`bsend-cli` 负责命令层；`bsend-gui` 负责桌面界面；`scripts/` 放仓库脚本和 Python 回归。
- 质量基线：Rust 全 workspace **894 条**、Python **83 条**全绿；fmt、clippy、markdownlint 通过；CI 行覆盖 **27,280 / 33,963 = 80.32%**；Rust run [47274258638](https://github.com/schalkiii/box-send/actions/runs/47274258638) 四 job 全绿，r6 文档提交 `ce435be` 的 scripts run [47274793237](https://github.com/schalkiii/box-send/actions/runs/47274793237) 全绿。
- 当前低覆盖文件：`bsend-cli/src/main.rs` 27.6%、`imagebed.rs` 51.9%、`commands.rs` 52.1%、`reseed/tags.rs` 55.5%、`reseed/post.rs` 57.0%、`spa.rs` 61.5%。

## 二、七维结论

1. **文档一致性**：未发现新矛盾。894 条基线、80.32% 行覆盖和 `spa.rs` 61.5% 已同步到 `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md`；r6 三份报告已进 `doc/archive/README.md`。
2. **文档缺漏**：未发现关键缺漏。SPA 判重、发后定位、临时文件名和外部 id 的测试点已写进 `doc/TESTING.md`；候选状态、CLI 命令和站点边界都有现役说明。
3. **架构优化点**：未发现需要拆分的耦合。`spa.rs` 仍围绕 PeerGo 适配一个职责，r6 补测试后覆盖率从 47.5% 到 61.5%，没有证据表明拆文件能降低维护成本。
4. **代码写法**：发现三处低风险缺陷，都在 `spa.rs`：
   - `external_id` 用 `lower.find("tt")` 找 IMDb id；传入完整 `https://www.imdb.com/title/tt1234567/` 时会先命中 `https` 里的 `tt`，长度不足后返回 `None`。
   - `torrent_file_name` 不处理 Windows 保留名（`CON`、`PRN`、`AUX`、`NUL`、`COM1` 等）和结尾点；极端标题会让临时种子写入失败。
   - `spa_work_dir` 用 `stem-{秒级时间}`，同标题同秒的两次调用会撞同一临时目录，后一次会覆盖前一次的种子和截图。
5. **测试覆盖率**：未发现新的中等级缺口。SPA 纯函数已在 r6 补测；`imagebed.rs` 51.9%、`tags.rs` 55.5%、`post.rs` 57.0% 仍是后续测试缺口，但都高于本轮 S1，且不是当前用户可见回归。
6. **测试严谨性**：未发现“跑通即通过”。r6 新增的 SPA 测试有明确输入和断言；本轮三个缺陷都能用一条失败用例复现，适合先写测试再修。
7. **工程规范**：未发现新问题。fmt、clippy、Rust 894 条、Python 83 条、markdownlint 和 CI 均通过；工作区干净；没有未跟踪产物进仓库。

## 三、问题清单

| 编号 | 位置 | 问题描述 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- |
| S1 | `rust/crates/bsend/src/reseed/spa.rs` 的 `external_id` | IMDb 提取从第一个 `tt` 开始取数字；完整 IMDb URL 的 `https` 里先出现 `tt`，导致取不到 `tt1234567`。当前调用方只传归一化 `tt...`，不是现网故障。 | 中 | 以后把 `imdb_url` 原样放进字段时，SPA 提交会静默少填 IMDb id。 |
| S2 | `rust/crates/bsend/src/reseed/spa.rs` 的 `torrent_file_name` | 只替换非法字符和截断 120 字，不处理 Windows 保留名和结尾点；`CON.torrent`、`Movie..torrent` 在 Windows 上会被拒绝或改名。 | 低 | 极端标题或带结尾点的标题写临时种子失败；正常发种不受影响。 |
| S3 | `rust/crates/bsend/src/reseed/spa.rs` 的 `spa_work_dir` | 目录名只用 `stem-{秒级时间}`；同标题同秒的两次调用会拿到同一路径，后一次覆盖前一次的种子、截图和 `submit-fields.txt`。 | 低 | 并发重试或同秒重复提交时排查证据互相覆盖；单次发种不受影响。 |

## 四、改进建议

### S1（优先，缺陷修复，先写失败测试）

- 具体做法：把 IMDb 提取改成扫描 `tt` 后紧跟 5–13 位数字的片段，不从 `https` 里找；保留现有归一化输入的行为。
- 涉及文件：`rust/crates/bsend/src/reseed/spa.rs` 的 `external_id` 及 `mod tests`。
- 验证方式：新增“完整 IMDb URL 能取到 `tt1234567`”和“`https` 本身不产生 id”两条单测；`cargo test -p bsend reseed::spa::tests` 全绿。

### S2（低，缺陷修复，与 S1 同批）

- 具体做法：清洗后先去掉结尾点和空白；首段（第一个点之前）命中 Windows 保留名时加 `_` 前缀；空标题仍落 `upload.torrent`。
- 涉及文件：`rust/crates/bsend/src/reseed/spa.rs` 的 `torrent_file_name` 及 `mod tests`。
- 验证方式：新增 `CON`、`con.txt`、`Movie.` 三条断言；`cargo test -p bsend reseed::spa::tests` 全绿。

### S3（低，缺陷修复，与 S1/S2 同批）

- 具体做法：目录名在秒级时间后加进程 id 和进程内自增序号；同一进程连续调用也得到不同目录。
- 涉及文件：`rust/crates/bsend/src/reseed/spa.rs` 的 `spa_work_dir` 及 `mod tests`。
- 验证方式：连续调用 50 次，断言目录名全部不同；`cargo test -p bsend reseed::spa::tests` 全绿。

## 五、优先级与并行性

| 顺序 | 建议 | 优先级 | 并行性 | affected_files |
| --- | --- | --- | --- | --- |
| 1 | S1 IMDb id 提取收紧 | 中 | 需串行（同文件） | `rust/crates/bsend/src/reseed/spa.rs`（`external_id`、`mod tests`） |
| 2 | S2 临时文件名 Windows 保留名/结尾点 | 低 | 需串行（同文件） | `rust/crates/bsend/src/reseed/spa.rs`（`torrent_file_name`、`mod tests`） |
| 3 | S3 临时目录同秒碰撞 | 低 | 需串行（同文件） | `rust/crates/bsend/src/reseed/spa.rs`（`spa_work_dir`、`mod tests`） |

结论：r6 的 SPA 测试目标已达成，当前没有高等级问题。S1–S3 都在同一个文件、都是小范围缺陷，按“先写失败测试 → 最小修复 → 全量门禁”一批处理；不混入覆盖率补测或架构调整。`software-improvement` 的代码质量分支只允许等价变换，这三条会改变行为，因此按缺陷修复走，不套代码质量分支。

## 六、本轮结果（补记）

S1–S3 已由提交 `5d0d015` 修复：完整 IMDb URL 能取到 `tt1234567`；`CON`/`con.txt` 加 `_` 前缀、`Movie.` 去掉结尾点；临时目录名加进程 id 和进程内序号，连续 50 次不重复。Rust 全量仍 **894 条**；CI run [47275492772](https://github.com/schalkiii/box-send/actions/runs/47275492772) 行覆盖 **80.35%**（27,318 / 33,997），`spa.rs` 升到 **63.0%**。
