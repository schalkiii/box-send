# BoxSend 文档索引

这份索引只回答一件事：**现在该看哪份。** 日期命名的报告统一放在 `archive/`，只作历史证据。

## 1. 现役文档

| 文档 | 讲什么 |
| --- | --- |
| [`../README.md`](../README.md) | 项目定位、当前基线、快速开始 |
| [`../AGENTS.md`](../AGENTS.md) | 开发命令、目录约定、不能违反的规则 |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | 为什么以 qB 为准、一条种子怎么发、辅种怎么判 |
| [`OPERATIONS.md`](OPERATIONS.md) | 数据文件、命令、巡检、排障顺序 |
| [`SITES.md`](SITES.md) | 148 个站的清单、自动发种白名单、站点现状 |
| [`SITE-DEBUG.md`](SITE-DEBUG.md) | 新站怎么接、上传被拒怎么查 |
| [`TESTING.md`](TESTING.md) | 测试分层、跑法、当前基线、缺口 |
| [`ROADMAP.md`](ROADMAP.md) | 还没做完什么、下一步做什么、风险 |
| [`PRIVACY.md`](PRIVACY.md) | 当前工作树和公开 Git 历史的凭据/隐私风险、轮换和复核命令 |

## 2. 历史报告

[`archive/README.md`](archive/README.md) 是完整索引。审计、测试、洁癖、软件改进和站点复盘都在 `archive/`，只代表报告当天的事实，不参与日常判断。

## 3. 证据目录

- 运行证据统一放 `%LOCALAPPDATA%\BoxSend\evidence\`，由脚本按需创建；不要写回仓库。
- `artifacts/` 已在 2026-12-01 按用户确认整目录删除。历史报告里出现的 `artifacts/...` 是当时的证据路径，不能按原路径查找。
- 需要复核历史结论时，优先看 Git 提交、站点当前页面和现役文档；不要把历史报告里的数字当成当前基线。

## 4. 建议阅读顺序

1. 第一次接手：`README.md` → `AGENTS.md` → `ARCHITECTURE.md`。
2. 要跑命令或排障：`OPERATIONS.md` → `SITE-DEBUG.md`。
3. 要发种或看站点：`SITES.md` → `ROADMAP.md`。
4. 想知道最近改了什么：`../CHANGELOG.md`；需要原始证据再去 `archive/`。
