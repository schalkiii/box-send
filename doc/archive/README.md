# 历史报告存档

这里放按日期命名的审计、测试、洁癖和站点复盘，只作当时证据。现役结论看 `../README.md` 指向的文档；运行态用 `bsend status` / `bsend stats`，不要拿这里的数字当今天的状态。

| 报告 | 当时讲什么 | 现在看哪里 |
| --- | --- | --- |
| `AUDIT-REPORT-2026-11-25.md` | 第一轮全仓审计，47 条问题 | 已关闭的看 `CHANGELOG.md`；未关闭的看 `../ROADMAP.md` |
| `AUDIT-REPORT-2026-11-27.md` | 大拆分前审计，当时测试基线（已过时） | 只作拆分前快照；当前基线看 `../TESTING.md` |
| `AUDIT-REPORT-2026-11-27-r2.md` | 11-27 复审，当时测试基线（已过时） | 被 r3 取代；当前基线看 `../TESTING.md` |
| `AUDIT-REPORT-2026-11-27-r3.md` | 七维审计，S1–S7 建议 | 已完成项看 `CHANGELOG.md` |
| `AUDIT-REPORT-2026-11-30.md` | 上传、锁、GUI 和工程规范审计 | 已完成项看 `CHANGELOG.md` |
| `AUDIT-REPORT-2026-12-01.md` | 12-01 第一轮审计，A1–A8 | 被 r2 和 12-03 接续 |
| `AUDIT-REPORT-2026-12-01-r2.md` | 12-01 第二轮审计，A1–A7 收口 | 被 12-03 接续 |
| `AUDIT-REPORT-2026-12-03.md` | 12-03 审计，A1–A18，标签和肉丝接口 | 现役规则看 `../ARCHITECTURE.md`、`../SITES.md`、`../ROADMAP.md` |
| `AUDIT-REPORT-2026-12-04.md` | 12-04 审计，A1–A7，候选区门禁、gatecheck 回归与架构文档缺漏 | 改进项看 `../ROADMAP.md`；机制看 `../ARCHITECTURE.md` |
| `AUDIT-REPORT-2026-12-04-r2.md` | 12-04 复审 r2，只读预览、`[mediainfo]` 和测试补强，A1–A5 | 已关闭项看 `CHANGELOG.md`；遗留看 `../ROADMAP.md` |
| `SOFTWARE-IMPROVEMENT-2026-12-04.md` | 12-04 测试分支，简繁候选词表、gatecheck 回归、下拉表单块隔离 | 当前测试看 `../TESTING.md` |
| `SOFTWARE-IMPROVEMENT-2026-12-04-r2.md` | 12-04 复审 r2 测试分支，预览服务失败回归和测试基线 864 | 当前测试看 `../TESTING.md` |
| `NEAT-FREAK-2026-12-04.md` | 12-04 知识收尾，文档/规则/记忆同步和临时日志清场 | 只作证据；顶部有越权清场的事后更正 |
| `NEAT-FREAK-2026-12-04-r2.md` | 12-04 复审 r2 洁癖收尾，预览/文档/记忆同步，未删除任何文件 | 只作证据 |
| `REVIEW-2026-12-04-r3.md` | 12-04 r3 复审，gatecheck 完整 CLI 冒烟、假服务器超时保护和 865 条基线 | 当前测试看 `../TESTING.md` |
| `AUDIT-REPORT-2026-12-04-r4.md` | 12-04 r4 复审，候选审计桶、旧行纠正和真实候选批准缺口 | 已修项看 `CHANGELOG.md`；遗留看 `../ROADMAP.md` |
| `SOFTWARE-IMPROVEMENT-2026-12-04-r4.md` | 12-04 r4 测试分支，候选审计桶、旧行纠正和 CLI 冒烟，885 条基线 | 当前测试看 `../TESTING.md` |
| `NEAT-FREAK-2026-12-04-r4.md` | 12-04 r4 洁癖收尾，候选审计口径与 885 基线同步，未删除文件 | 只作证据 |
| `AUDIT-REPORT-2026-12-04-r5.md` | 12-04 r5 复审，CLI 命令层覆盖缺口和 80% 目标，S1–S3 | 已修项看 `CHANGELOG.md`；当前测试看 `../TESTING.md` |
| `SOFTWARE-IMPROVEMENT-2026-12-04-r5.md` | 12-04 r5 测试分支，补 `sites`/`stats`/`cookies`/`report` CLI 冒烟，889 条基线 | 当前测试看 `../TESTING.md` |
| `NEAT-FREAK-2026-12-04-r5.md` | 12-04 r5 洁癖收尾，CLI 冒烟和 889 基线同步，未删除文件 | 只作证据 |
| `AUDIT-REPORT-2026-12-04-r6.md` | 12-04 r6 复审，肉丝 SPA 纯函数覆盖缺口和外部 id/临时文件加固建议，S1–S3 | 已修项看 `CHANGELOG.md`；当前测试看 `../TESTING.md` |
| `SOFTWARE-IMPROVEMENT-2026-12-04-r6.md` | 12-04 r6 测试分支，补肉丝 SPA 判重/发后定位/外部 id/临时文件测试，894 条基线 | 当前测试看 `../TESTING.md` |
| `NEAT-FREAK-2026-12-04-r6.md` | 12-04 r6 洁癖收尾，SPA 测试覆盖与 894 基线同步，未删除文件 | 只作证据 |
| `AUDIT-REPORT-2026-12-04-r7.md` | 12-04 r7 复审，肉丝 SPA 外部 id、Windows 保留名和临时目录碰撞，S1–S3 | 已修项看 `CHANGELOG.md`；当前测试看 `../TESTING.md` |
| `SOFTWARE-IMPROVEMENT-2026-12-04-r7.md` | 12-04 r7 缺陷修复，先写失败测试再修 SPA 外部 id/临时文件，894 条基线 | 当前测试看 `../TESTING.md` |
| `NEAT-FREAK-2026-12-04-r7.md` | 12-04 r7 洁癖收尾，SPA 加固与 894 基线同步，未删除文件 | 只作证据 |
| `AUDIT-REPORT-2026-12-04-r8.md` | 12-04 r8 复审，r7 修复后无新问题，记录 golden 状态和候选外部等待 | 当前结论看 `../ROADMAP.md`、`../TESTING.md` |
| `AUDIT-REPORT-2026-12-04-r9.md` | 12-04 r9 文档基线复核，历史存档旧测试数加“当时”，现役 894 条口径收口 | 当前基线看 `../TESTING.md` |
| `AUDIT-REPORT-2026-12-08-r8.md` | 12-08 r8 审计，做种核验接口找回、404 落 gone、`needs_manual` 筛选和测试缺口，A1–A3/T1 | 已修项看 `../../CHANGELOG.md`；遗留看 `../ROADMAP.md` |
| `AUDIT-REPORT-2026-12-16.md` | 12-16 全仓审计，青蛙 quote 兼容、Windows 原子写 rename 重试、文档白名单/候选/audiences 口径漂移 | 已修项看 `../../CHANGELOG.md`；剩余缺口看 `../ROADMAP.md`、`../TESTING.md` |
| `AUDIT-REPORT-2026-12-16-r2.md` | 12-16 r2 复审，A1–A11 全部关闭，无新发现，仅剩既有覆盖缺口 B1 | 当前缺口看 `../TESTING.md` §6 |
| `REVIEW-2026-12-16.md` | 12-16 修复后三轴审查（Standards / Spec / Interrogate），三轴均无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r2.md` | 12-16 第 150 轮三轴审查，批量 tracker 状态测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r3.md` | 12-16 第 151 轮三轴审查，set-cell-status 坏输入与 review-reason 行为测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r4.md` | 12-16 第 152 轮三轴审查，set-cell-note 区间限定修复与 5 条黑盒测试，三轴无未关闭发现 | 只作证据 |
| `AUDIT-REPORT-2026-12-16-r3.md` | 12-16 第 153 轮全仓审计，reseedRules 文档数量、手改脚本原子写和备份重名、既有测试缺口 | 已修项看 `../../CHANGELOG.md`；剩余缺口看 `../TESTING.md` §6 |
| `REVIEW-2026-12-16-r5.md` | 12-16 第 154 轮三轴审查，覆盖记录脚本原子写、唯一备份和迁移脚本测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r6.md` | 12-16 第 155 轮三轴审查，发种统计坏日期和时区处理及测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r7.md` | 12-16 第 156 轮三轴审查，站点种子下载脚本失败路径和成功写盘测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r8.md` | 12-16 第 157 轮三轴审查，简介图片替换脚本格式识别和张数校验测试，三轴无未关闭发现 | 只作证据 |
| `AUDIT-REPORT-2026-12-16-r4.md` | 12-16 第 158 轮全仓复审，r3 的 A1–A3 已关闭，A4 脚本覆盖部分关闭，外部验证边界待确认 | 未关闭项看报告 |
| `REVIEW-2026-12-16-r9.md` | 12-16 第 159 轮三轴审查，已发布简介清理脚本纯函数测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r10.md` | 12-16 第 160 轮三轴审查，修复简介转 BBCode 的 URL 多重引号清理并补测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-16-r11.md` | 12-16 第 161 轮三轴审查，重放检查脚本失败/过滤/断言测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-17-r12.md` | 12-17 第 162 轮三轴审查，简介抓取脚本参数/目录/cookie 修复与测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-17-r13.md` | 12-17 第 163 轮三轴审查，Windows 并发原子写同进程互斥与更大重试窗口，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-17-r14.md` | 12-17 第 164 轮三轴审查，简介图片转存脚本顺序/主机名/换行修复与 12 条行为测试，三轴无未关闭发现 | 只作证据 |
| `REVIEW-2026-12-17-r15.md` | 12-17 第 165 轮三轴审查，肉丝移入自动白名单、北洋园客户端结论纠正与文档/覆盖备注同步，三轴无未关闭发现 | 只作证据 |
| `SOFTWARE-IMPROVEMENT-2026-12-04-r9.md` | 12-04 r9 文档分支，现役基线与历史存档措辞对齐，不改代码 | 当前测试看 `../TESTING.md` |
| `NEAT-FREAK-2026-12-04-r9.md` | 12-04 r9 洁癖收尾，文档/规则/工作区对账，未删除文件 | 只作证据 |
| `NEAT-FREAK-2026-11-27.md` | 11-27 清场盘点和删除候选 | 清场已处理，只作证据 |
| `NEAT-FREAK-2026-11-28.md` | 11-28 文档和证据路径对账 | 只作证据 |
| `NEAT-FREAK-2026-11-30.md` | 11-30 知识收尾 | 只作证据 |
| `NEAT-FREAK-2026-12-01.md` | 12-01 收尾和隐私/脚本清理 | 现役隐私看 `../PRIVACY.md` |
| `NEAT-FREAK-2026-12-03.md` | 12-03 标签、qB 双实例和 lajidui 经验 | 长期经验已并入 `.workbuddy/memory/README.md` |
| `SOFTWARE-IMPROVEMENT-2026-11-27.md` | 11-27 代码质量分支 | 只作证据 |
| `SOFTWARE-IMPROVEMENT-2026-12-01.md` | 12-01 脚本和 Ruff 清零 | 只作证据 |
| `SOFTWARE-IMPROVEMENT-2026-12-03.md` | 12-03 测试分支和问题清零 | 只作证据 |
| `TEST-REPORT-2026-11-25.md` | 11-25 测试基线和补测 | 当前测试看 `../TESTING.md` |
| `TEST-REPORT-2026-11-27.md` | 11-27 拆分和真实发种证据 | 当前测试看 `../TESTING.md` |
| `SITE-REVIEW-2026-11-28.md` | 11-28 站点审核和收件箱复盘 | 当前站点状态看 `../SITES.md` |
| `REVIEW-RECURRENCE-2026-11-28.md` | 审核退回原因复发复盘 | 现行规则看 `../SITES.md`、`../ARCHITECTURE.md` |
| `COVERAGE-BENCH-2026-11-27.md` | 覆盖索引读写基准 | 结论已并入 `../ROADMAP.md` 的“不分片”说明 |
| `CHANGELOG-DETAIL-2026-12-04.md` | 压缩前的逐条变更记录，含当时测试条数和站点细节 | 用户可见变化看 `../../CHANGELOG.md`；现役规则看 `../ARCHITECTURE.md`、`../SITES.md` |

## 使用边界

- 这些报告里的“当前”“现在”都指报告日期，不是今天。
- 报告里的测试条数、站点审核状态、覆盖数量只代表当时快照。
- 需要查一件事的来龙去脉时看这里；需要判断现在能不能发、该跑什么命令时，看 `../README.md` 指向的现役文档。
- 报告里的 `artifacts/...` 路径是当时的证据位置，目录已在 2026-12-01 按用户确认删除，不能按原路径查找。
