# BoxSend 全仓审计（2026-12-17）

审查基线：`master` 提交 `9b74553`（第 168 轮收口后），工作区干净。本次按七维度检查仓库代码、脚本、测试和活跃文档；行为测试口径为 Python 178 条通过、`ruff check scripts` 通过、`markdownlint` 与 `git diff --check` 通过；Rust 最近记录为 1074 条，本轮未重跑 Rust 门禁。

## 1. 现状描述

- 仓库为 Rust workspace 加维护脚本：核心库、CLI、GUI 和集成测试由 Cargo 管理；`scripts/` 下维护脚本已有 178 条 Python 行为测试，覆盖到站内消息扫描、浏览器收件箱检查和 imgbox 上传。
- 活跃文档集中在 `README.md`、`AGENTS.md` 和 `doc/` 的架构、操作、站点、测试与路线图文档；历史报告与旧站点记录在 `doc/archive/`。
- 工作区当前无未提交变更，最近提交集中在脚本测试补齐、Windows 原子写修复与站点结论更新。
- 测试与静态门禁最近一次结果：Python 178 条通过；`ruff check scripts`、`markdownlint`、`git diff --check` 通过。外部真实浏览器、真实 GUI 窗口和真实站点网络边界仍未 waived。

## 2. 问题清单

| 编号 | 位置 | 问题 | 严重度 | 影响范围 |
| --- | --- | --- | --- | --- |
| A1 | `doc/ROADMAP.md` 2.7 节北洋园 656479 条目 | 仍写“候选待审；qB 已有目标种…回访时按详情页补记录”，但 2026-12-17 `bsend followup --sites tjupt` 已把 656479 同步为站上已找不到，`doc/SITES.md` 同一天记录已删除；路线图与运行态、SITES 冲突 | 低 | 接手者会误以为 656479 仍在候选待审并安排回访 |
| A2 | `doc/ROADMAP.md` 顶部“当前基线” | 标题仍写“截至 2026-12-15”，正文已包含 2026-12-17 的肉丝白名单、北洋园复核和 Python 178 条基线，日期与内容不一致 | 低 | 读者判断基线时效性时容易误读 |

## 3. 改进建议

1. A1：把 `doc/ROADMAP.md` 2.7 节 656479 条目改成“站上已找不到（`gone_from_site`，2026-12-17 回访同步）；不再等待审核、不重投”，与 `doc/SITES.md` 保持一致。`affected_files`：`doc/ROADMAP.md`。验证方式：`markdownlint doc/ROADMAP.md`、`git diff --check`，并检查全文不再出现“656479…候选待审”。
2. A2：把 `doc/ROADMAP.md` 顶部“截至 2026-12-15”改为当前复核日期“2026-12-17”。`affected_files`：`doc/ROADMAP.md`。验证方式：`markdownlint doc/ROADMAP.md`、`git diff --check`；可与 A1 串行在同一提交完成（同一文件写作用域，不并行）。

## 4. 优先级与并行性

- 优先级：A1（中低，先修）→ A2（低，随后同文件修改）。
- 两条都涉及 `doc/ROADMAP.md`，写作用域重叠，必须串行，不可并行。
- 其余五个维度未发现新的高、中、低问题：文档计数与测试脚本清单一致；脚本依赖、错误处理和输出有对应行为测试；Python 测试断言检查真实请求参数、解析结果和文件落盘；工程目录与 Git 状态干净。外部验证边界和站点侧人工事项仍按 `doc/ROADMAP.md` 跟踪，不在本次审计中改写为关闭。

## 5. 后续处置

- 2026-12-17 第 170 轮已修复 A1/A2：`doc/ROADMAP.md` 基线日期改为 2026-12-17，北洋园 656479 改为 `gone_from_site`（站上已找不到、不重投）；经 `markdownlint` 与 `git diff --check` 验证通过。
