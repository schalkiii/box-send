# BoxSend 文档索引

这份索引只回答一件事：**现在该看哪份、哪些只是历史证据。** 日常维护优先改现役文档，不再新开零散手册。

## 1. 现役文档

| 文档 | 讲什么 |
| --- | --- |
| [`../README.md`](../README.md) | 项目定位、当前基线、快速开始 |
| [`../AGENTS.md`](../AGENTS.md) | 开发命令、目录约定、不能违反的规则 |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | 为什么以 qB 为准、一条种子怎么发、辅种怎么判 |
| [`OPERATIONS.md`](OPERATIONS.md) | 数据文件、命令、巡检、排障顺序 |
| [`SITES.md`](SITES.md) | 148 个站的清单、46 站自动发种白名单、卡住的站 |
| [`SITE-DEBUG.md`](SITE-DEBUG.md) | 新站怎么接、上传被拒怎么查、单站结论 |
| [`TESTING.md`](TESTING.md) | 测试分层、跑法、假服务端、当前测试数 |
| [`ROADMAP.md`](ROADMAP.md) | 已经做完什么、还在做什么、有什么风险 |

## 2. 当前收尾报告

| 文档 | 讲什么 |
| --- | --- |
| [`AUDIT-REPORT-2026-12-03.md`](AUDIT-REPORT-2026-12-03.md) | 2026-12-03 全仓审计、问题清单和本轮修复记录 |
| [`NEAT-FREAK-2026-12-03.md`](NEAT-FREAK-2026-12-03.md) | 2026-12-03 标签判据改动的知识收尾、事实矩阵和经验 |
| [`SOFTWARE-IMPROVEMENT-2026-12-03.md`](SOFTWARE-IMPROVEMENT-2026-12-03.md) | 2026-12-03 软件改进测试分支：问题清零、回归用例和剩余外部项 |
| [`PRIVACY-REVIEW-2026-12-01.md`](PRIVACY-REVIEW-2026-12-01.md) | 公开仓库隐私与凭据核查；历史 passkey 风险和轮换建议 |
| [`AUDIT-REPORT-2026-12-01-r2.md`](AUDIT-REPORT-2026-12-01-r2.md) | 2026-12-01 第二轮全仓审计；A1–A7 已修，由 12-03 接续 |
| [`AUDIT-REPORT-2026-12-01.md`](AUDIT-REPORT-2026-12-01.md) | 2026-12-01 第一轮审计；A1–A7 已修，A9 清场已执行，由 r2 接续 |

## 3. 历史报告

按日期命名的审计、测试、洁癖、站点复盘保留作证据；结论以最新一份为准。

- [`AUDIT-REPORT-2026-11-25.md`](AUDIT-REPORT-2026-11-25.md)
- [`AUDIT-REPORT-2026-11-27.md`](AUDIT-REPORT-2026-11-27.md)
- [`AUDIT-REPORT-2026-11-27-r2.md`](AUDIT-REPORT-2026-11-27-r2.md)
- [`AUDIT-REPORT-2026-11-27-r3.md`](AUDIT-REPORT-2026-11-27-r3.md)
- [`AUDIT-REPORT-2026-11-30.md`](AUDIT-REPORT-2026-11-30.md)
- [`NEAT-FREAK-2026-12-01.md`](NEAT-FREAK-2026-12-01.md)
- [`SOFTWARE-IMPROVEMENT-2026-12-01.md`](SOFTWARE-IMPROVEMENT-2026-12-01.md)
- [`TEST-REPORT-2026-11-25.md`](TEST-REPORT-2026-11-25.md)
- [`TEST-REPORT-2026-11-27.md`](TEST-REPORT-2026-11-27.md)
- [`NEAT-FREAK-2026-11-27.md`](NEAT-FREAK-2026-11-27.md)
- [`NEAT-FREAK-2026-11-28.md`](NEAT-FREAK-2026-11-28.md)
- [`NEAT-FREAK-2026-11-30.md`](NEAT-FREAK-2026-11-30.md)
- [`SITE-REVIEW-2026-11-28.md`](SITE-REVIEW-2026-11-28.md)
- [`REVIEW-RECURRENCE-2026-11-28.md`](REVIEW-RECURRENCE-2026-11-28.md)
- [`SOFTWARE-IMPROVEMENT-2026-11-27.md`](SOFTWARE-IMPROVEMENT-2026-11-27.md)
- [`COVERAGE-BENCH-2026-11-27.md`](COVERAGE-BENCH-2026-11-27.md)

## 4. 证据目录

- 运行证据统一放 `%LOCALAPPDATA%\BoxSend\evidence\`，由脚本按需创建；不要写回仓库。
- `artifacts/` 已在 2026-12-01 按用户确认整目录删除。历史报告里出现的 `artifacts/...` 是当时的证据路径，不能按原路径查找。
- 需要复核历史结论时，优先看 Git 提交、站点当前页面和现役文档；不要把历史报告里的数字当成当前基线。

## 5. 建议阅读顺序

1. 第一次接手：`README.md` → `AGENTS.md` → `ARCHITECTURE.md`。
2. 要跑命令或排障：`OPERATIONS.md` → `SITE-DEBUG.md`。
3. 要发种或看站点：`SITES.md` → `ROADMAP.md`。
4. 想知道最近改了什么：最新的 `AUDIT-REPORT-2026-12-03.md`、`SOFTWARE-IMPROVEMENT-2026-12-03.md` 和 `NEAT-FREAK-2026-12-03.md`。
