# BoxSend 软件改进记录（2026-12-04 r9）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`。只走**文档分支**，不改产品代码、不改站点规则、不改测试断言。基线是 r8 的 Rust 894 条 / Python 83 条 / CI 行覆盖 80.35%。

## 1. 一致性校对

逐项核对现役文档与当前代码：

| 事实 | 现役文档 | 当前值 | 结论 |
| --- | --- | --- | --- |
| Rust 测试总数 | `AGENTS.md:12`、`README.md:22`、`doc/ROADMAP.md:10`、`doc/TESTING.md:88` | 894 | 一致 |
| 核心库测试数 | `doc/ROADMAP.md:10`、`doc/TESTING.md:89` | 763 | 一致 |
| Python 测试数 | `README.md:22`、`doc/ROADMAP.md:10`、`doc/TESTING.md:90` | 83 | 一致 |
| CI 行覆盖 | `doc/TESTING.md:84` | 80.35% | 一致 |
| 候选状态 | `README.md`、`CHANGELOG.md`、`doc/TESTING.md` | `candidate_pending`，不计正式发种 | 一致 |
| 真实候选链接 | `CHANGELOG.md:13`、`doc/SITES.md` | `https://audiences.me/details.php?id=753959` | 一致 |

发现的问题不在现役文档，而在历史存档的措辞：旧测试数没有标“当时”，索引行直接列旧数字。已按审计 D1 修改。

## 2. 去历史化

- 现役文档只保留当前 894 条基线，不写“从多少条涨到多少条”的流水账；历史过程继续留在 `CHANGELOG.md` 和 `doc/archive/`。
- 历史存档改成“当时 527 条”“13 条状态测试（当时）”，避免和现役值混淆。
- `doc/archive/README.md` 的 11-27 两行改成“当时测试基线（已过时）”，并明确指向 `../TESTING.md`。

## 3. 结构重构

不调整目录结构。只在现役基线行补“2026-12-04 r9 核对”日期，让读者知道这四个数字是同一次核对的结果；不新增第二套基线文档。

## 4. 修订摘要

| 文件 | 改动 |
| --- | --- |
| `AGENTS.md` | 全量门禁行补“2026-12-04 r9 核对”，数字仍为 894 |
| `doc/ROADMAP.md` | 当前基线补“2026-12-04 r9 核对”，数字仍为 894（核心库 763） |
| `README.md` | 当前基线日期改为“2026-12-04 r9 核对” |
| `doc/TESTING.md` | 当前基线日期改为“2026-12-04 r9 核对” |
| `doc/archive/AUDIT-REPORT-2026-11-27.md` | 旧的 527 条当前口径改为“当时 527 条”；旧的 GUI 纯状态测试 13 条改为“13 条状态测试（当时）” |
| `doc/archive/AUDIT-REPORT-2026-11-27-r2.md` | 旧的 GUI 纯状态测试 13 条改为“13 条状态测试（当时）” |
| `doc/archive/CHANGELOG-DETAIL-2026-12-04.md` | 旧的 GUI 纯状态测试 13 条改为“GUI 13 条状态测试（当时）已纳入” |
| `doc/archive/README.md` | 11-27 两行去掉裸旧数字，改成“当时测试基线（已过时）”，指向 `../TESTING.md` |

## 5. 验证

```powershell
Set-Location C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34
rg -n '旧口径关键词' doc\archive   # 期望 0 命中
rg -n '894 条' AGENTS.md README.md doc\ROADMAP.md doc\TESTING.md
npx markdownlint-cli2 "**/*.md" "#rust/target/**" "#node_modules/**"
git status --short
```

结果：旧短语 0 命中；四处现役文档都能命中 894；markdownlint 0 错误；工作区只包含本次文档改动。文档分支不改代码，Rust 894 条 / Python 83 条 / 80.35% 沿用 r7 CI 证据。
