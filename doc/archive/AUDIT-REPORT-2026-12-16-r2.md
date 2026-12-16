# 2026-12-16 全仓审计复审（第 149 轮修复后）

审计基点：`d52009f` + 第 149 轮修复后的工作区。方法：核对现役文档与运行配置、复查全仓代码/文档引用、重跑门禁，并逐条回流 r1 的 A1–A11。

## 1. 现状描述

- Rust 全量门禁：`cargo test --workspace` 1073 条通过（核心 922、`coverage_e2e` 59、`fixture_secrets` 1、`other_version` 2、`skip_keywords` 2、CLI 46、`cli_smoke` 19、GUI 22）；`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets -- -D warnings` 退出码 0。
- Python 门禁：`pytest scripts/tests -q` 105 passed + 14 subtests；`ruff check scripts` 通过。
- 文档门禁：`markdownlint AGENTS.md CHANGELOG.md README.md doc/*.md` 退出码 0。
- 配置与文档：`assist.autoReseedSites` 44 站与 `doc/SITES.md` 逐站表 44 行一致；`agsvpt`、`gtk` 在表内，`cspt`、`iloli` 只存在于历史记录和变更日志；audiences 现役表述统一为直连优先、Kimi 兜底；`candidate_pending` 已写明北洋园候选挂回 qB 保持做种。
- 文档/代码改动：r1 的 A1–A11 全部完成并验证；新增回归测试 2 条（青蛙 quote CRLF/说明段落、Windows rename 错误码分类），工作区改动尚未提交。

## 2. 问题清单（七维度）

| 维度 | 结论 |
| --- | --- |
| 1 文档一致性 | r1 的 A1–A6、A9、A11 全部关闭；复审又抓到 `doc/SITES.md` 三处 audiences 旧表述和 `doc/ROADMAP.md` 第 121 行旧表述，已同步并复查；未发现其他新矛盾 |
| 2 文档缺漏 | 未发现关键接口/使用方式缺文档；`atomic_write` 重试与青蛙 quote 规则已在 `ARCHITECTURE.md`、`OPERATIONS.md`、`SITES.md`、`CHANGELOG.md` 有落点 |
| 3 架构优化点 | 未发现新增架构问题；`rename_with_retry` 归在统一 `atomic_write` 内，青蛙规则归在 `reseed/form.rs`，未增加跨层耦合；B2（`tests.rs` / `commands.rs` 体量大）属于既有维护性观察，继续记录不阻断 |
| 4 代码写法 | r1 的 A7、A8、A9 全部关闭；重读 `lib.rs` 与 `form.rs` diff 未发现漏改调用方、注释漂移或死代码；全仓 Grep 旧函数名 0 处 |
| 5 测试覆盖率 | 新增 2 条回归后 Rust 1073 条全绿；既有缺口 B1 仍在（真实站点网络命令、GUI 真实窗口渲染/按钮、`kimi.rs` 空会话新建标签页真实浏览器回放、`coverage_e2e` 其他业务分支、脚本参数组合/坏输入端到端、qB 4 万条批量路径逐条核对 status），未新增缺口 |
| 6 测试严谨性 | 新增用例断言具体输出顺序、具体错误码集合、不重复 quote、其他站不误包 quote；不是跑通即通过；1073 条包含并发原子写用例通过 |
| 7 工程规范 | `git diff --check` 通过；无 TODO/FIXME 新增；无未跟踪调试文件（唯一未跟踪是审计/审查报告，提交时一并入库） |

未关闭项：**仅 B1 既有覆盖缺口**（见 r1 报告）。本轮没有新的高/中/低问题。

## 3. 改进建议

- B1 按 `doc/TESTING.md` §6 拆成可执行测试点，优先补不依赖真实站点/窗口的：`coverage_e2e` 其他业务分支、脚本坏输入/组合端到端、qB 批量 tracker status 的假服务端逐条断言；真实站点网络/GUI 真实窗口/Kimi 空会话浏览器回放需要外部环境或用户明确豁免，不能用假服务代替。
- 每条新增测试补完后跑 `cargo test --workspace` 或 `pytest scripts/tests -q`，并把缺口从 `doc/TESTING.md` §6 删除；改动文件：`rust/crates/bsend/tests/coverage_e2e.rs`、`scripts/tests/`、`rust/crates/bsend/src/qbittorrent.rs`（仅测试模块）、`doc/TESTING.md`。

## 4. 优先级与并行性

1. **P1（串行）**：B1 中的 `coverage_e2e` / 脚本端到端测试补充（写集分别落在 Rust 集成测试与 Python 脚本测试，可与 qB 单测文件并行）。
2. **P1（串行）**：B1 中的 qB 批量 tracker status 假服务端断言（`qbittorrent.rs` 测试模块）。
3. **P2（需用户确认或环境）**：真实站点网络命令、GUI 真实窗口自动化、Kimi 空会话浏览器回放；无法在本地自动补齐时按发现台账由用户 `waived`。
4. **观察项**：B2 不安排改动。

本轮复审结论：修复后未发现新问题；项目达到“审查/复审无新发现”，但 B1 未关闭，未达到最终收敛交付标准。