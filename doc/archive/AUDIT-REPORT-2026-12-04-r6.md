# 项目审计报告（2026-12-04 r6）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支，HEAD `dc2b08c`。本轮只做审计，不改代码。

## 一、现状描述

- 规模：68 个 `.rs` 文件、约 63,564 行 Rust；54 个 `.md` 文件、约 6,051 行文档；8 个 Python 测试文件。
- 结构：`bsend` 核心库负责配置、覆盖库、站点适配、转种、审核回访；`bsend-cli` 负责命令层；`bsend-gui` 负责桌面界面；`scripts/` 放仓库脚本和 Python 回归。候选提交、候选回访、候选审计已在 r4 接通，r5 补了 CLI 命令层冒烟。
- 质量基线：Rust 全 workspace **889 条**、Python **83 条**全绿；fmt、clippy、markdownlint 通过；CI 行覆盖 **27,098 / 33,866 = 80.02%**，门槛 77%。Rust run [47272651168](https://github.com/schalkiii/box-send/actions/runs/47272651168) 四 job 全绿；r5 收尾提交 `dc2b08c` 的 scripts run [47273356186](https://github.com/schalkiii/box-send/actions/runs/47273356186) 已排队。
- 当前 CI lcov 里覆盖率最低的文件：`bsend-cli/src/main.rs` 27.6%、`reseed/spa.rs` 47.5%、`imagebed.rs` 51.9%、`commands.rs` 52.1%、`reseed/tags.rs` 55.5%、`reseed/post.rs` 57.0%。

## 二、七维结论

1. **文档一致性**：未发现新矛盾。`README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md` 都写 889 条；`doc/TESTING.md` 写 80.02%；r5 审计、测试、洁癖报告已进 `doc/archive/` 索引。`doc/ARCHITECTURE.md` 5.9 的肉丝 SPA 说明与 `spa.rs` 的接口准备、最多 6 张截图、只留 `announce` + `info`、按接口 `state` 回访一致。
2. **文档缺漏**：未发现关键缺漏。SPA 接口边界、候选状态、CLI 命令、测试门禁都有现役文档；没有需要新增的独立文档。
3. **架构优化点**：未发现需要本轮拆分的耦合。`spa.rs` 同时放接口准备、提交、发后定位和纯函数，但边界仍围绕“PeerGo 适配”一个职责；在 47.5% 覆盖和缺少定位测试的情况下先拆文件，收益低于先补测试。
4. **代码写法**：`spa.rs` 的 `screenshot_urls` 只是对 `form::image_urls_from_descr` 再做一次去重，属于冗余包装；`external_id` 用 `find("tt")` 找 IMDb id，遇到带 `https://` 的完整 URL 会先命中 `https` 里的 `tt`；`torrent_file_name` 没处理 Windows 保留名和结尾点。三处当前都不会让已跑通的肉丝路径立刻出错，但属于后续可收紧的低风险点。
5. **测试覆盖率**：S1。`reseed/spa.rs` 行覆盖 416 / 875 = 47.5%，未覆盖 444 行；`pick_search_hit`、`external_id`、`torrent_file_name`、`spa_work_dir`、`screenshot_urls` 这些不依赖网络和浏览器的纯函数基本没有直接测试。发后定位和判重都靠 `pick_search_hit`，它选错会把别人的种子当自己的下载；`external_id` 丢 id 会让 SPA 提交少填 IMDb/豆瓣/TMDB。
6. **测试严谨性**：现有 SPA 测试覆盖分类、类型、地区、来源组、分辨率、截图截断、HTTP 错误识别，但缺少“同名不同大小不能算命中”“缺大小时按标题命中”“外部 id 只取数字部分”“临时文件名清洗和截断”的断言。不是“跑通即通过”，但边界不够。
7. **工程规范**：未发现新问题。fmt、clippy、Rust 889 条、Python 83 条、markdownlint 和 CI 均通过；工作区干净；没有未跟踪产物进仓库。

## 三、问题清单

| 编号 | 位置 | 问题描述 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- |
| S1 | `rust/crates/bsend/src/reseed/spa.rs` | SPA 纯函数缺少直接测试：`pick_search_hit` 没有“同名不同大小/缺大小”用例，`external_id` 没有 IMDb/豆瓣/TMDB 提取用例，`torrent_file_name` 和 `spa_work_dir` 没有文件名清洗/截断/兜底用例。当前 `spa.rs` 行覆盖 47.5%。 | 中 | 发后定位可能把同名不同大小的种子当成自己的，导致下载错种或挂错 qB；外部 id 提取回退时静默丢字段。 |
| S2 | `rust/crates/bsend/src/reseed/spa.rs` | `external_id` 用 `lower.find("tt")` 找 IMDb id；传入完整 `https://www.imdb.com/title/tt1234567/` 时会先命中 `https` 里的 `tt`，长度不足后直接返回 `None`。当前调用方只放已归一化的 `tt...`，所以不是现网故障。 | 低 | 以后若把 `imdb_url` 原样放进字段，SPA 提交会静默少填 IMDb id。 |
| S3 | `rust/crates/bsend/src/reseed/spa.rs` | `torrent_file_name` 只替换 Windows 非法字符并截断 120 字，不处理 `CON`/`PRN`/`AUX`/`NUL`/`COM1` 等保留名和结尾点；`spa_work_dir` 用 `stem-{秒级时间}`，同标题同秒的两个进程会撞同一临时目录。 | 低 | 极端标题或并发重试时，临时种子写入失败或互相覆盖；正常发种不受影响。 |

## 四、改进建议

### S1（优先，测试分支）

- 具体做法：在 `spa.rs` 的 `mod tests` 增加纯函数用例：
  1. `pick_search_hit`：同名但大小差 1 字节不命中；同名且大小一致命中；候选缺大小时按标题命中；期望大小缺省时按标题命中。
  2. `external_id`：优先取第一个非空字段；IMDb 只留 `tt` + 数字；豆瓣/TMDB 从 URL 取最后一段数字；空字段跳过；全空返回 `None`。
  3. `torrent_file_name`：替换 `/ \ : * ? " < > |`；超过 120 字截断；空标题落 `upload.torrent`；保留中文标题。
  4. `spa_work_dir`：指定 dump 目录时落在 `<dump>/spa-uploads/`；文件名只留字母数字、`-`、`_`；空 stem 落 `upload-<时间>`。
  5. `screenshot_urls`：BBCode 重复图只留第一张，顺序不变。
- 涉及文件：`rust/crates/bsend/src/reseed/spa.rs`（仅 `mod tests`）。
- 验证方式：`cargo test -p bsend reseed::spa::tests` 全绿；`cargo test --workspace` 总数增加；CI lcov 中 `spa.rs` 行覆盖上升。

### S2（低，代码质量分支，需等 S1 完成后单独做）

- 具体做法：把 IMDb 提取改成只认 `tt` 后紧跟 5–13 位数字的片段，不从 `https` 里找；保留现有归一化输入的行为。
- 涉及文件：`rust/crates/bsend/src/reseed/spa.rs` 的 `external_id`。
- 验证方式：新增“完整 IMDb URL 能取到 `tt1234567`”和“`https` 本身不产生 id”两条单测；`cargo test --workspace` 全绿。

### S3（低，代码质量分支，需与 S2 串行）

- 具体做法：`torrent_file_name` 在清洗后检查 Windows 保留名，命中时加 `_` 前缀；去掉结尾点/空格；`spa_work_dir` 在秒级时间后加进程 id 或纳秒，避免同秒碰撞。
- 涉及文件：`rust/crates/bsend/src/reseed/spa.rs` 的 `torrent_file_name`、`spa_work_dir`。
- 验证方式：新增保留名、结尾点、同秒不同进程目录不相同的单测；`cargo test --workspace` 全绿。

## 五、优先级与并行性

| 顺序 | 建议 | 优先级 | 并行性 | affected_files |
| --- | --- | --- | --- | --- |
| 1 | S1 SPA 纯函数测试 | 中 | 可并行（与 S2/S3 文件重叠，实际按串行排） | `rust/crates/bsend/src/reseed/spa.rs`（`mod tests`） |
| 2 | S2 IMDb id 提取收紧 | 低 | 需串行（同文件） | `rust/crates/bsend/src/reseed/spa.rs`（`external_id`） |
| 3 | S3 临时文件名/目录加固 | 低 | 需串行（同文件） | `rust/crates/bsend/src/reseed/spa.rs`（`torrent_file_name`、`spa_work_dir`） |

结论：r5 的 CLI 覆盖目标已达成，当前没有高等级问题。下一步先做 S1，把肉丝 SPA 的判重、发后定位和外部 id 行为用纯函数测试钉住；S2、S3 留到后续代码质量分支，一次只改一个分支，不和测试分支混做。

## 六、本轮结果（补记）

S1 已由测试提交 `0cdc2fe` 完成：新增 5 条 SPA 纯函数测试，Rust 全量从 889 条增至 **894 条**；CI run [47274258638](https://github.com/schalkiii/box-send/actions/runs/47274258638) 行覆盖 **80.32%**（27,280 / 33,963），`spa.rs` 从 47.5% 升到 **61.5%**。S2、S3 仍是低优先级代码质量项，未在本轮改动。
