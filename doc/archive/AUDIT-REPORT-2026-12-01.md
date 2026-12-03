# BoxSend 项目审计报告（2026-12-01）

> **后续状态（2026-12-01 第二轮）**：A9 的 `artifacts/` 清场已按用户明确确认执行，删除前 692 个文件、90.28 MB；当前目录不存在。A1–A8 的结论保持当时记录，最新审计和修复见 `AUDIT-REPORT-2026-12-01-r2.md`。

## 1. 现状描述

- 审计基线：`master = 81cb664`，工作区干净，远端 `origin/master` 同提交。
- 开发主线是 Rust workspace：`bsend` 核心库、`bsend-cli`、`bsend-gui`；另有早期 Swift 源码和 Windows 打包目录，均不作为主线。
- 受版本控制的 Rust 源码 63 个文件、52,429 行，含 737 个测试注解。
- Markdown 文档 32 份；Python 脚本 17 个，PowerShell 脚本 4 个。
- 当前配置 148 个源站，自动发种白名单 46 个；`bsend stats` 统计 44 个站、161 条发种记录。
- 基线验证：`cargo test --workspace` 737 条全绿（核心库 623、`coverage_e2e` 58、`other_version` 2、`skip_keywords` 2、CLI 27、`cli_smoke` 3、GUI 22）；格式检查、Clippy、MSRV 1.88、发布版 CLI 构建均通过。
- CI 已有四份工作流：Rust 双平台测试、MSRV、覆盖率、脚本语法与 Markdown。仓库根目录有 `.markdownlint.json`、`.markdownlintignore`，本地 `pre-commit` 会扫描疑似密钥并跑格式与 Clippy。
- 站点侧遗留：杏坛 456304 仍为 `pending_review`，页面仍有 `title="未审"`；北洋园 652794 已完成，不需要重发。

## 2. 问题清单

### A1：常驻文档的站点数、发种数和测试数与当前配置不一致

- 维度：文档一致性。
- 严重程度：中。
- 位置：`README.md` 第 22 行、第 61 行；`AGENTS.md` 第 12 行；`doc/ROADMAP.md` 第 101 行。
- 问题描述：`README.md` 仍写“147 个站、160 条、713 条测试”，`AGENTS.md` 仍写“当前 713 条”，`ROADMAP.md` 仍写“147 站表”。当前配置是 148 个源站，`bsend stats` 是 44 个站、161 条，测试基线是 737 条。
- 影响范围：接手的人会拿旧基线判断回归是否正常，容易把 737 条误当成多出来的测试，也会误以为站点清单少了一个。
- 改进建议：统一改成 148 个站、46 个白名单、44 个站 161 条、737 条测试；测试数旁注明“精确数以 `doc/TESTING.md` 为准”，避免下次再追着每个文档改数字。
- affected_files：`README.md`、`AGENTS.md`、`doc/ROADMAP.md`。
- 验证方式：全文搜索 `713|147 个站|147 站|160 条`，除历史报告和历史段落外不再命中；`markdownlint` 零错误。
- 优先级：P1；与 A2、A3 同属文档写集，需串行。

### A2：路线图的 P3 状态停留在旧结论

- 维度：文档一致性、工程规范。
- 严重程度：中。
- 位置：`doc/ROADMAP.md` 第 186–192 行。
- 问题描述：标题写“P1、P2 已完成，P3 待做”，但 P3 的 `unwrap/expect` 清理已在 2026-11-30 完成；清场候选项里写的三个 `reseed.rs` 备份、根目录 47 个一次性文件、`main` / `rust/coverage` 分支也已经不存在。当前实际只剩 `artifacts/` 约 90.28 MB、6 个含 passkey 的 torrent，以及 `.ruff_cache/`、`.workbuddy/`、`artifacts/`、`rust/target/` 四个忽略目录。
- 影响范围：后续 Agent 可能重复做已完成的清理，或者按旧清单寻找不存在的文件；也可能把 `artifacts/` 的真实体积估小一半。
- 改进建议：把 P3 代码项标为已完成；把清场候选改成当前实测值；新增 2026-12-01 审计收口小节，写清本轮修了什么、还剩什么。
- affected_files：`doc/ROADMAP.md`。
- 验证方式：逐行核对 `git branch --list`、`git status --short --ignored`、`artifacts/` 体积和 torrent 清单；路线图数字与命令输出一致。
- 优先级：P1；与 A1、A3 串行。

### A3：上一轮审计报告的 E6 仍是 pending，和已落地的 Markdown 配置矛盾

- 维度：文档一致性。
- 严重程度：低。
- 位置：`doc/AUDIT-REPORT-2026-11-30.md` 第 385–398 行、第 479 行。
- 问题描述：报告把 E6“Markdown 静态检查缺少仓库配置”记为 pending，但仓库现在已有 `.markdownlint.json`、`.markdownlintignore`，CI 的 `scripts.yml` 也有 `markdown` job。两份文档对同一事实给出相反状态。
- 影响范围：会让下一次审计重复登记 E6，也会让人误以为 Markdown 门禁没有接入。
- 改进建议：在 2026-11-30 报告顶部加一条后续复核说明，明确 E6 已于 2026-12-01 关闭；E7、E8、G5 仍按原文 pending 处理。历史问题描述保留，不改写当时的判断。
- affected_files：`doc/AUDIT-REPORT-2026-11-30.md`。
- 验证方式：在报告中搜索 E6，能看到“后续复核已关闭”；`doc/ROADMAP.md` 和 CI 配置对得上。
- 优先级：P2；与 A1、A2 串行。

### A4：`index.rs` 在生产路径对刚赋值的 `Option` 再 `unwrap`

- 维度：代码写法。
- 严重程度：低。
- 位置：`rust/crates/bsend/src/index.rs` 第 455–458 行。
- 问题描述：`match files_of(t) { Some(fetched) => { files = Some(fetched); ... files.as_ref().unwrap() ... } }`，`unwrap` 的前提是上一行刚赋值，逻辑上不会失败，但读代码的人要来回确认，未来改分支顺序时容易变成真正的 panic。
- 影响范围：只影响可读性和维护安全，不改变当前功能。
- 改进建议：先用 `fetched` 计算指纹，再把 `fetched` 移进 `files`；不引入 `clone`，也不改变后续使用 `files` 的语义。
- affected_files：`rust/crates/bsend/src/index.rs`。
- 验证方式：`cargo test -p bsend --lib index` 通过；全量 `cargo test --workspace` 通过；Clippy 零告警。
- 优先级：P2；与 A5、A6 可并行（文件不重叠）。

### A5：`report.rs` 用 `expect("上面已过滤")` 维持跨段不变式

- 维度：代码写法。
- 严重程度：低。
- 位置：`rust/crates/bsend/src/report.rs` 第 169–172 行。
- 问题描述：候选列表在上面的 `filter` 里已经保证 `source` 是 `Some` 且 resolved，随后又用 `expect` 取出来。当前不会崩，但过滤条件和消费点隔了十几行，后续改过滤条件时容易忘掉这个隐式约定。
- 影响范围：只影响维护安全；正常路径没有行为变化。
- 改进建议：改成 `let Some(src) = entry.source.as_ref() else { continue; };`，把隐式约定变成显式兜底；加一行注释说明这是防御未来过滤条件变化。
- affected_files：`rust/crates/bsend/src/report.rs`。
- 验证方式：`cargo test -p bsend --lib report` 通过；全量测试通过；Clippy 零告警。
- 优先级：P2；与 A4、A6 可并行。

### A6：地区别名的测试只覆盖了部分英文写法

- 维度：测试覆盖率、测试严谨性。
- 严重程度：低。
- 位置：`rust/crates/bsend/src/reseed/tests.rs` 第 389–397 行。
- 问题描述：`region_from_metadata` 的英文别名里还有 `United Kingdom`、`United States`、`New Zealand`、`Mainland China` 等带空格的写法，现有用例只测了 `South Korea` 和 `Ukraine` 的负例。当前实现先把整行去空白再匹配，理论上能过，但没有用例锁住。
- 影响范围：以后如果有人把 `alias_position` 改成直接匹配原始行，带空格的英文别名会静默失效，现有测试不一定发现。
- 改进建议：在同一个用例里补 `United Kingdom`、`United States`、`New Zealand`、`Mainland China` 四个断言；再加一个“英文别名不能命中 Ukraine”的负例保持现状。
- affected_files：`rust/crates/bsend/src/reseed/tests.rs`。
- 验证方式：定向跑 `region_from_metadata_prefers_first_country_and_ignores_longer_words`；全量测试通过。
- 优先级：P2；与 A4、A5 可并行。

### A7：`SpecificCat` 和 `District` 的兜底表达式重复

- 维度：架构优化点、代码写法。
- 严重程度：低。
- 位置：`rust/crates/bsend/src/reseed/form.rs` 第 633–657 行。
- 问题描述：两个分支都写 `region.or_else(|| f.default.clone()).unwrap_or_else(|| "其他".to_string())`，行为相同但重复。以后要改默认值，需要同时改两处。
- 影响范围：只影响维护成本，不影响当前行为。
- 改进建议：抽一个小的 `region_or_default` 辅助函数，两个分支共用；默认值只保留一处。
- affected_files：`rust/crates/bsend/src/reseed/form.rs`。
- 验证方式：跑 `category_rule_specificcat_*`、`category_rule_movie_district_*` 和全量测试。
- 优先级：P2；与 A4、A5、A6 同属代码写集，但和 A4/A5/A6 文件不重叠，可并行；本轮已修。

### A8：`scripts/` 仍有 53 条 Ruff 告警，未进 CI

- 维度：工程规范。
- 严重程度：低。
- 位置：`scripts/*.py`。
- 问题描述：本轮本机 `ruff check scripts --statistics` 仍是 53 条，主要是 `FURB167` 17 条、`UP031` 9 条、`BLE001` 8 条、`F401` 6 条；CI 只跑语法检查和 10 条行为测试，不跑 Ruff。上一轮已明确这是存量债务，没有扩大范围。
- 影响范围：不影响当前脚本行为；但未使用 import、裸 `except` 这类问题会继续留在维护面。
- 改进建议：不把 53 条一次性塞进 CI；先按规则分组清理，能自动修的用 `ruff check --fix`，`BLE001` 这类需要人工判断的单独处理，清到零后再加 CI 门槛。
- affected_files：`scripts/*.py`、`.github/workflows/scripts.yml`。
- 验证方式：`ruff check scripts` 零告警；`python3 -m unittest discover -s scripts/tests -p 'test_*.py'` 通过。
- 优先级：P3；本轮不改。

### A9：清场候选还在，但不能在汇报前自动删除（已完成）

- 维度：工程规范、工作区。
- 严重程度：中（凭据卫生）。
- 位置：`artifacts/`、`artifacts/*.torrent`。
- 问题描述：当时 `artifacts/` 90.28 MB，里面有 6 个含 passkey 的 torrent（`hdvideo-26007.torrent`、`hdvideo-74646.torrent`、`pthome-285043.torrent`、`sbpt-21692.torrent`、`sbpt-21693.torrent`、`sbpt-21786.torrent`）。这些是历史巡检证据，删除会丢失复核现场；不删除则继续占空间并保留凭据形态。
- 影响范围：本地磁盘 90.28 MB；含 passkey 的文件不应外发或提交。
- 改进建议：已于 2026-12-01 按用户明确确认整目录删除；删除前 692 个文件、90.28 MB。历史报告里的路径不再可复核，结论保留。
- affected_files：`artifacts/`（已删除）。
- 验证方式：`Test-Path artifacts` 为 `False`；`git status --short --ignored` 只剩 `.ruff_cache/`、`.workbuddy/`、`rust/target/`。
- 优先级：P3；已执行。

### A10：G5 的 Swift/.NET 真实链路仍受本机工具链限制

- 维度：工程规范。
- 严重程度：低。
- 位置：`windows/BoxSend.Windows/`、`Tests/BoxSendTests/`、`Sources/`。
- 问题描述：本机仍没有 Swift 工具链；`dotnet` 只有运行时（10.0.15），没有 SDK，`dotnet --list-sdks` 为空。G5 的 `boxsend_set_ssh_exec` 导出符号只能继续静态核对，不能跑真实打包/调用链路。
- 影响范围：早期 Windows/Swift 存档不能在本机做完整验证；不影响 Rust 主线。
- 改进建议：保持 pending；如果以后要验证，先安装对应 SDK，或在一台带 SDK 的机器上跑一次真实构建和回调。
- affected_files：`windows/BoxSend.Windows/`、`Tests/BoxSendTests/`、`Sources/`。
- 验证方式：`dotnet --list-sdks` 有 SDK、`swift --version` 可用后，按原 G5 步骤构建并跑回调测试。
- 优先级：P3；本轮不修。

## 3. 改进建议汇总

| 编号 | 优先级 | 建议 | affected_files | 并行性 |
| --- | --- | --- | --- | --- |
| A1 | P1 | 更新站点数、发种数、测试基线 | `README.md`、`AGENTS.md`、`doc/ROADMAP.md` | 与 A2、A3 串行 |
| A2 | P1 | 更新 P3 状态和清场候选实测值 | `doc/ROADMAP.md` | 与 A1、A3 串行 |
| A3 | P2 | 给 11-30 审计报告补 E6 关闭说明 | `doc/AUDIT-REPORT-2026-11-30.md` | 与 A1、A2 串行 |
| A4 | P2 | 去掉 `index.rs` 刚赋值后的 `unwrap` | `rust/crates/bsend/src/index.rs` | 可与 A5、A6 并行 |
| A5 | P2 | 把 `report.rs` 的 `expect` 改成显式跳过 | `rust/crates/bsend/src/report.rs` | 可与 A4、A6 并行 |
| A6 | P2 | 补英文地区别名回归用例 | `rust/crates/bsend/src/reseed/tests.rs` | 可与 A4、A5 并行 |
| A7 | P2 | 抽 `SpecificCat` / `District` 共用兜底 | `rust/crates/bsend/src/reseed/form.rs` | 可与 A4、A5、A6 并行；已修 |
| A8 | P3 | 分批清理 Ruff 53 条告警后再进 CI | `scripts/*.py`、`.github/workflows/scripts.yml` | 本轮不做 |
| A9 | P3 | 核对并等确认后清场 `artifacts/` | `artifacts/` | 已完成（2026-12-01） |
| A10 | P3 | 等 SDK 到位再验 G5 | `windows/BoxSend.Windows/`、`Tests/BoxSendTests/`、`Sources/` | 本轮不做 |

## 4. 优先级与并行性

- **P1（先做）**：A1、A2。都是文档基线，影响下一次交接和回归判断；同一写集，按 A1 → A2 顺序改。
- **P2（随后做）**：A3、A4、A5、A6、A7。A3 是文档；A4/A5/A6/A7 分属四个不同文件，可并行执行；执行时每个改动点跑一次定向测试，最后跑全量。
- **P3（本轮不做或需确认）**：A8、A9、A10。A9 是删除类动作，必须等用户看完整汇报后明确确认，不能拿本轮开头一句“清理”当最终授权。

## 5. 本轮执行记录

- A1、A2、A3：已更新 `README.md`、`AGENTS.md`、`doc/ROADMAP.md`、`doc/AUDIT-REPORT-2026-11-30.md`；`README.md` 的文档表补了本报告。
- A4：`index.rs` 改为先用 `fetched` 计算指纹，再移入 `files`；行为不变，`cargo test -p bsend --lib index` 27 条通过。
- A5：`report.rs` 改为 `let Some(src) = ... else { continue; }`；过滤条件不变，`cargo test -p bsend --lib report` 38 条通过。
- A6：`region_from_metadata` 用例补了 `United Kingdom`、`United States`、`New Zealand`、`Mainland China` 和 `Ukraine` 负例；定向用例通过。
- 验证：`cargo test --workspace` 737 条全绿；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`markdownlint` 均通过。Clippy 仍报告 E7 的 `proc-macro-error2 2.0.1` 未来兼容警告，按原计划不自行 patch 第三方。
- 提交与 CI：`9aad92c` 已推送 `origin/master`；rust https://github.com/schalkiii/box-send/actions/runs/46550515800 和 scripts https://github.com/schalkiii/box-send/actions/runs/46550515877 均 success。
- A7：抽出 `region_or_default`，`SpecificCat` 和 `District` 共用；`cargo test -p bsend --lib category_rule_` 8 条通过。
- A8、A9、A10：未修，原因见上；A9 的删除候选保留现场，等待用户确认。
