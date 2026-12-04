# BoxSend 洁癖收尾（2026-12-04 r9）

范围：当前项目 `C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`。只做文档同步和只读检查，不删除文件、不改代码、不写长期记忆。

## 事实面

| 事实面 | 状态 | 证据 |
| --- | --- | --- |
| 代码 | `verified-current` | HEAD `62c9036` 后只有文档改动，无 `.rs` / `Cargo.toml` 变更；r7 修复的 SPA 三条边界仍在。 |
| 运行态 | `not-applicable` | 本轮没有部署、发种或候选提交；audiences 候选 `https://audiences.me/details.php?id=753959` 仍在等站点审核，属于外部等待。 |
| 文档 | `changed-and-verified` | `AGENTS.md:12`、`README.md:22`、`doc/ROADMAP.md:10`、`doc/TESTING.md:88` 统一为 894 条并标 r9 核对日期；历史存档旧数字加“当时”，索引指向 `../TESTING.md`。 |
| 规则 | `changed-and-verified` | `AGENTS.md` 只补核对日期，命令、站点边界、候选规则未变；没有新增规则文件。 |
| 记忆 | `not-applicable` | 用户未要求写长期记忆；本轮不新增。 |
| 工作区 | `verified-current` | `git status --short` 只显示 r9 文档改动；没有未跟踪的构建产物或临时文件进仓库。 |

## 影响

- 消除了“全仓检索看到 527 / 13 就以为现役基线没同步”的误判来源。
- 现役基线只保留一个答案：Rust 894 条、Python 83 条、CI 行覆盖 80.35%，出处统一指向 `doc/TESTING.md`。

## 改动 / 新建

- `AGENTS.md` — 全量门禁行补 r9 核对日期，数字未变。
- `README.md` — 当前基线日期改 r9 核对。
- `doc/ROADMAP.md` — 当前基线补 r9 核对。
- `doc/TESTING.md` — 当前基线日期改 r9 核对。
- `doc/archive/AUDIT-REPORT-2026-11-27.md` — 旧测试数改成“当时”，去掉可被误读为现役值的措辞。
- `doc/archive/AUDIT-REPORT-2026-11-27-r2.md` — 同上。
- `doc/archive/CHANGELOG-DETAIL-2026-12-04.md` — 同上。
- `doc/archive/README.md` — 11-27 索引行去掉裸旧数字，指向 `../TESTING.md`。
- `doc/archive/AUDIT-REPORT-2026-12-04-r9.md` — 本轮审计报告。
- `doc/archive/SOFTWARE-IMPROVEMENT-2026-12-04-r9.md` — 本轮文档分支记录。

## 待你确认

- 已自动清场：无。
- 删除候选：无。历史存档只改措辞，没有删除任何报告。
- 无法裁决：无。

## 遗留

- audiences 候选 `https://audiences.me/details.php?id=753959` 仍等站点审核；批准前不伪造批准样本。
- 低覆盖模块 `imagebed.rs`、`reseed/tags.rs`、`reseed/post.rs`、`bsend-cli/src/main.rs` 仍是已知残余，总覆盖 80.35% 已过 golden 线。
- 本机不能跑 `cargo llvm-cov`，覆盖率以 CI artifact 为准。
