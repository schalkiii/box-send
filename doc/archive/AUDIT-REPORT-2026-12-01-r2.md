# BoxSend 项目审计报告（2026-12-01 第二轮）

## 1. 现状描述

- 审计基线：`master = 0b4c80f`，工作区干净，远端 `origin/master` 同提交；仓库是公开仓库（`visibility=public`）。
- 受版本控制文件 426 个；Rust 源码 63 个文件、52,443 行；Markdown 29 份；Python 脚本 18 个；PowerShell 脚本 4 个。
- 开发主线仍是 Rust workspace：`bsend` 核心库、`bsend-cli`、`bsend-gui`；`Sources/`、`Tests/`、`windows/` 是早期存档或打包目录，不作为主线。
- 运行态基线：配置 148 个源站、自动发种白名单 46 个；`bsend stats` 44 个站、161 条发种记录。
- 质量基线：`cargo test --workspace` 737 条全绿；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`markdownlint-cli 0.50.0`、Python 脚本 10 条行为测试均通过。Clippy 仍有第三方 `proc-macro-error2 2.0.1` 的未来兼容警告，按既有结论不自行 patch。
- 审计时，`artifacts/` 已按用户明确确认整目录删除；当前不存在，工作区忽略目录只剩 `.ruff_cache/`、`.workbuddy/`、`rust/target/`。
- 站点侧遗留不变：杏坛 456304 仍 `pending_review`，页面仍有 `title="未审"`；北洋园 652794 已完成，不需要重发。

## 2. 问题清单

### A1：公开 Git 历史里仍有真实形态的站点 passkey

- 维度：工程规范、隐私与凭据卫生。
- 严重程度：高。
- 位置：历史提交 `efc54e7`、`1b485eb`、`620ac9d`、`498f7da`、`fe0a223`、`80f5dba`、`8c30ceb` 中的 `Tests/BoxSendTests/Fixtures/haidan*.html`、`hdsky-detail.html`、`pter-detail.html`、`pter-freed-response.html`。
- 问题描述：当前工作树的 25 个 passkey 形态值全部是 `0123456789abcdef` 开头的确定性假值；但 Git 历史里还能扫到至少 5 个不同的 32 位十六进制值，不以假值前缀开头，分布在 haidan、hdsky、pter 三组真实页面夹具中。仓库是公开仓库，这些历史提交可以被任何人克隆。GitHub 自带 secret scanning 当前返回空数组，但它不认识这种 NexusPHP 自定义 passkey，不能据此判定安全。
- 影响范围：如果这些值曾经真实有效，拿到仓库历史的人可以直接构造对应站点的 tracker 地址；轮换前风险持续存在。当前文件已脱敏，只能阻止新增提交继续带出，不能清除历史。
- 改进建议：用户在 haidan、hdsky、pter 三个站点逐个轮换 passkey；轮换后更新本机 `boxsend.json` 或 qB tracker。若要求历史也不可见，需要用 `git filter-repo` 重写历史并强制推送，这会改变所有提交 hash、标签和 CI 链接，必须单独确认后执行，本轮不做。以后新增夹具先脱敏再提交。
- affected_files：历史 `Tests/BoxSendTests/Fixtures/haidan*.html`、`Tests/BoxSendTests/Fixtures/hdsky-detail.html`、`Tests/BoxSendTests/Fixtures/pter-detail.html`、`Tests/BoxSendTests/Fixtures/pter-freed-response.html`；本机配置 `%LOCALAPPDATA%\BoxSend\boxsend.json`；说明文档 `doc/PRIVACY-REVIEW-2026-12-01.md`。
- 验证方式：GitHub secret scanning 仍为空不能作为通过标准；以用户在三个站点完成轮换、旧值请求返回未授权或 tracker 拒绝为准。历史扫描脚本应能区分已知假值前缀和真实形态值。

### A2：维护脚本把仓库绝对路径和 `artifacts/` 写死

- 维度：架构优化点、代码写法、工程规范。
- 严重程度：中。
- 位置：`scripts/scan-site-messages.py` 第 41 行、`scripts/browser-inbox-check.py` 第 47 行、`doc/gui-review/tools/sync-snap.ps1` 第 6–7 行。
- 问题描述：两个 Python 脚本把 `C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34\artifacts\...` 写死；`sync-snap.ps1` 把仓库和截图目录写死。`artifacts/` 删除后，脚本要么因为目录不存在失败，要么把已清场的目录重新建出来；换一台机器或换用户名也不能直接跑。
- 影响范围：脚本不可移植；容易在仓库里重新制造证据目录；公开仓库继续暴露本机用户名和目录结构。
- 改进建议：脚本用 `Path(__file__).resolve().parent.parent` 推导仓库根；输出统一放到 `%LOCALAPPDATA%\BoxSend\evidence\`，写入前 `mkdir(parents=True, exist_ok=True)`。PowerShell 用 `$PSScriptRoot` 推导仓库根，截图目录用仓库父目录下的 `guisnap`。文档同步改成新路径。
- affected_files：`scripts/scan-site-messages.py`、`scripts/browser-inbox-check.py`、`doc/gui-review/tools/sync-snap.ps1`、`scripts/live-smoke.ps1`、`scripts/clean-live-descr.py`、`AGENTS.md`、`doc/OPERATIONS.md`、`doc/SITES.md`。
- 验证方式：`python -m py_compile scripts/*.py`、`python -m unittest discover -s scripts/tests -p 'test_*.py'`、`pwsh -NoProfile -Command "Get-Command ./doc/gui-review/tools/sync-snap.ps1"` 或语法解析；在临时目录运行脚本的 `--help`/只读分支，确认不再创建仓库内 `artifacts/`。

### A3：常驻文档仍引用已删除的 `artifacts/` 证据

- 维度：文档一致性、文档缺漏。
- 严重程度：中。
- 位置：`AGENTS.md` 第 83 行；`doc/OPERATIONS.md` 第 160、234、281 行；`doc/ROADMAP.md` 第 70、196、198、200 行；`doc/SITES.md` 第 436 行。
- 问题描述：这些位置仍把 `artifacts/...` 当成现役输出或证据路径。目录已经删除，读者按文档找不到文件；脚本如果按旧路径写，还会把目录重新建出来。
- 影响范围：交接时浪费排查时间；新 Agent 可能误以为证据仍在；文档和真实工作区不一致。
- 改进建议：常驻文档统一改成 `%LOCALAPPDATA%\BoxSend\evidence\...`；历史审计、测试、洁癖报告保留原文，但在 `doc/README.md` 里明确“历史报告里的 artifacts 路径是当时的证据，已于 2026-12-01 清场删除”。ROADMAP 的 P3 清场项改为已完成，并记录删除体积和文件数。
- affected_files：`AGENTS.md`、`doc/OPERATIONS.md`、`doc/ROADMAP.md`、`doc/SITES.md`、`README.md`、`doc/README.md`。
- 验证方式：`git grep -n 'artifacts/' -- ':!doc/AUDIT-REPORT-*' ':!doc/NEAT-FREAK-*' ':!doc/TEST-REPORT-*' ':!doc/SOFTWARE-IMPROVEMENT-*' ':!doc/SITE-REVIEW-*' ':!doc/COVERAGE-BENCH-*'` 不再命中常驻文档；`markdownlint` 零错误。

### A4：常驻文档暴露本机 Windows 用户名

- 维度：文档一致性、隐私。
- 严重程度：低。
- 位置：`AGENTS.md` 第 34 行、`doc/OPERATIONS.md` 第 10 行。
- 问题描述：两处写死 `C:\Users\Schal\AppData\Local\BoxSend`。公开仓库会暴露本机用户名；换用户或换机器时路径也不对。
- 影响范围：低敏感信息暴露；文档不可直接复用。
- 改进建议：统一改成 `%LOCALAPPDATA%\BoxSend`，需要展开时再说明“Windows 下通常是 `C:\Users\<用户名>\AppData\Local\BoxSend`”。
- affected_files：`AGENTS.md`、`doc/OPERATIONS.md`、`rust/crates/bsend-gui/src/main.rs`（注释示例）。
- 验证方式：`git grep -n -F 'C:\Users\Schal' -- README.md AGENTS.md doc/README.md doc/OPERATIONS.md doc/SITES.md doc/ROADMAP.md scripts rust/crates/bsend-gui/src/main.rs` 不再命中常驻文档和脚本；历史报告可保留原文。

### A5：`scripts/` 仍有 53 条 Ruff 告警，且没有进 CI

- 维度：代码写法、工程规范。
- 严重程度：低。
- 位置：`scripts/*.py`、`.github/workflows/scripts.yml`。
- 问题描述：`ruff check scripts --statistics` 仍是 53 条，主要是 `FURB167` 17 条、`UP031` 9 条、`BLE001` 8 条、`F401` 6 条、`SIM115` 4 条。CI 只跑 `py_compile` 和 10 条行为测试，不跑 Ruff。
- 影响范围：未使用 import、裸 `except`、百分号格式化这类问题会继续留在维护面；新问题没有门禁。
- 改进建议：先用 `ruff check --fix` 自动修复 22 条；剩下的 `BLE001` 按“确实需要兜底”加 `# noqa: BLE001` 和原因，`SIM115` 改 `with`，`PLW1510` 显式 `check=False`，`PERF102` 改用 `values()`/`keys()`。清到零后把 Ruff 加进 `scripts.yml` 的 syntax job。
- affected_files：`scripts/*.py`、`.github/workflows/scripts.yml`。
- 验证方式：`ruff check scripts` 零告警；`python -m unittest discover -s scripts/tests -p 'test_*.py'` 10 条通过；CI `scripts` workflow 通过。

### A6：文档没有索引，现役文档和历史报告混在一起

- 维度：文档一致性、文档缺漏。
- 严重程度：低。
- 位置：`README.md` 第 53–74 行、`doc/` 目录。
- 问题描述：根 README 的文档表只列了部分报告；`doc/` 下有 20 多份按日期命名的审计、测试、洁癖、站点复盘，没有一处说明“哪份是现役结论、哪些只是历史证据”。新 Agent 容易从旧报告里拿过期结论。
- 影响范围：交接成本增加；同一事实可能被旧报告覆盖。
- 改进建议：新增 `doc/README.md`，分“现役文档 / 当前收尾报告 / 历史报告 / 证据目录说明”四块；根 README 的文档表收缩为指向这个索引，只保留最常用的几份。
- affected_files：`doc/README.md`、`README.md`。
- 验证方式：从 `README.md` 能两步内找到架构、运维、站点、测试、路线图和最新审计；`doc/README.md` 中每个链接都存在。

### A7：站点复盘报告引用已删除证据，但没有历史标记

- 维度：文档一致性。
- 严重程度：低。
- 位置：`doc/SITE-REVIEW-2026-11-28.md` 第 31–43 行、第 82 行、第 106 行。
- 问题描述：报告正文把 `artifacts/site-message-scan*.json`、截图等当作可复核证据；这些文件已经随 `artifacts/` 清场删除。报告本身是历史结论，但没有像 r3 审计那样在顶部标“历史报告”。
- 影响范围：读者会按路径找证据，找不到时误判为文档损坏。
- 改进建议：在报告顶部加一段“历史报告，证据文件已于 2026-12-01 清场删除；结论保留，复核以站点当前页面和 Git 历史为准”。不改正文结论。
- affected_files：`doc/SITE-REVIEW-2026-11-28.md`。
- 验证方式：报告顶部有历史标记；正文链接不再被当作现役证据。

### A8：真实站点夹具里有其他用户的用户名和用户 ID

- 维度：隐私、测试数据管理。
- 严重程度：低。
- 位置：`Tests/BoxSendTests/Fixtures/` 下 76 个含 `userdetails.php?id=` 的 HTML/JSON 夹具。
- 问题描述：这些夹具是真实站点页面快照，包含其他用户的显示名、用户 ID、勋章等；不含密码或 cookie 值，但属于第三方数据。公开仓库会长期保留这些快照。
- 影响范围：第三方用户信息暴露；不影响程序功能。
- 改进建议：本轮不做大规模重写，避免破坏解析测试；以后新增夹具先替换用户名和用户 ID，或只保留解析必需的最小 HTML。涉及公开仓库的隐私说明写进 `doc/PRIVACY-REVIEW-2026-12-01.md`。
- affected_files：`Tests/BoxSendTests/Fixtures/*`（后续新增夹具）；`doc/PRIVACY-REVIEW-2026-12-01.md`。
- 验证方式：新增夹具的 diff 中不再出现真实用户名或 `userdetails.php?id=` 的个人 ID；现有测试仍全绿。

## 3. 改进建议汇总

| 编号 | 优先级 | 建议 | affected_files | 并行性 |
| --- | --- | --- | --- | --- |
| A1 | P0 | 轮换 haidan、hdsky、pter 的 passkey；历史重写单独确认 | 历史夹具、`boxsend.json`、隐私报告 | 需用户操作，不能与代码改动并行完成 |
| A2 | P1 | 脚本去绝对路径，证据目录移到 `%LOCALAPPDATA%\BoxSend\evidence` | 3 个脚本 + 2 个输出脚本 + 4 份文档 | 与 A3/A4 串行（文档写集重叠） |
| A3 | P1 | 清理常驻文档的 `artifacts/` 死引用，更新清场状态 | `AGENTS.md`、`OPERATIONS.md`、`ROADMAP.md`、`SITES.md`、`README.md`、`doc/README.md` | 与 A2/A4 串行 |
| A4 | P2 | 常驻文档改用 `%LOCALAPPDATA%` | `AGENTS.md`、`OPERATIONS.md`、`rust/crates/bsend-gui/src/main.rs`（注释示例） | 与 A2/A3 串行 |
| A5 | P2 | 清 Ruff 53 条并接 CI | `scripts/*.py`、`.github/workflows/scripts.yml` | 可与 A6/A7 并行（文件不重叠） |
| A6 | P2 | 新增文档索引，区分现役与历史 | `doc/README.md`、`README.md` | 与 A5/A7 可并行 |
| A7 | P3 | 给站点复盘加历史标记 | `doc/SITE-REVIEW-2026-11-28.md` | 与 A5/A6 可并行 |
| A8 | P3 | 后续新增夹具先脱敏 | 后续夹具、隐私报告 | 本轮不做 |

## 4. 优先级与并行性

- **P0（先处理）**：A1。它是唯一确认的凭据形态泄漏，代码改动无法替代站点轮换；历史重写属于破坏性操作，必须单独确认。
- **P1（随后做）**：A2、A3。先把脚本输出移出仓库，再统一文档路径；两者都碰常驻文档，按 A2 → A3 顺序改。
- **P2（并行做）**：A4、A5、A6。A4 只改两份文档；A5 只改脚本和 CI；A6 只新增索引并收缩 README 文档表。三者文件基本不重叠，可并行。
- **P3（本轮只记录）**：A7、A8。A7 是历史标记，A8 是后续夹具规范；不阻塞本轮发布。

## 5. 本轮执行记录

- A1：已写入 `doc/PRIVACY-REVIEW-2026-12-01.md`；当前树 25 个 passkey 形态值全部为假值，历史至少 5 个不同真实形态值仍留在公开提交里。需要用户在 haidan、hdsky、pter 轮换；历史重写未执行，等单独确认。
- A2：`scan-site-messages.py`、`browser-inbox-check.py`、`clean-live-descr.py`、`live-smoke.ps1` 输出统一改到 `%LOCALAPPDATA%\BoxSend\evidence`，写前自动建目录；`sync-snap.ps1` 改用 `$PSScriptRoot` 推导路径。Python 10 条测试通过。
- A3：`AGENTS.md`、`doc/OPERATIONS.md`、`doc/ROADMAP.md`、`doc/SITES.md`、`README.md` 已清理现役 `artifacts/` 引用；历史报告里的引用保留，并在 `doc/README.md` 说明是已删除的当时证据。
- A4：`AGENTS.md`、`doc/OPERATIONS.md` 改用 `%LOCALAPPDATA%`；GUI 注释示例用户名改成 `<name>`。
- A5：`ruff check scripts --fix` 自动修复 22 条，手工处理 17 条；`ruff check scripts` 零告警；`.github/workflows/scripts.yml` 增加 `ruff==0.16.10` 门禁。Linux CI 另报 16 个 `EXE001`（shebang 无可执行位），已在 Git 索引补 `100755`。
- A6：新增 `doc/README.md`；根 `README.md` 文档表收缩为索引入口。
- A7：`doc/SITE-REVIEW-2026-11-28.md` 顶部加历史报告标记。
- A8：写入隐私报告，作为后续夹具规范，本轮不改现有夹具。
- 验证：`cargo test --workspace` 737 条全绿；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`markdownlint`、`ruff check scripts`、`py_compile`、Python 10 条测试全部通过。
- 提交与 CI：已推送 `e598f0c`（脚本/CI）、`2fe505a`（文档）、`940b8b9`（shebang 可执行位）。`940b8b9` 的 `scripts` workflow 成功：https://github.com/schalkiii/box-send/actions/runs/46590847534 ；`2fe505a` 的 `rust` workflow 成功：https://github.com/schalkiii/box-send/actions/runs/46590704430 。`2fe505a` 的 `scripts` 曾因 Linux 侧 `EXE001`（16 个脚本有 shebang 无可执行位）失败，`940b8b9` 已修复并重跑通过。
