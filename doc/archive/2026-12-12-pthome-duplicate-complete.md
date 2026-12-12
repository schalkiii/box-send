# 2026-12-12 pthome 判重漏掉「Complete」整包

## 现场

- 本地 qB 种子：`94a3fb5e0e848bddf8836adee3ee2d59aebf3041`，名字 `The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING`，总大小 88,934,300,600 字节，只挂 pthome tracker，`progress=1`，tracker 顶层 `status=2`、13 个做种者。
- 站点详情：<https://www.pthome.net/details.php?id=58420>，标题 `The Disguiser Complete HDTV 1080p AAC x264-JING`，大小 82.83 GB。
- 预检的发布名：`The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`。
- `bsend preflight --site pthome --draft 1 --json` 当时回 `targetDuplicate.checked=true`、`hit=null`、`blockers=[]`，即判成“站内没有”。

## 原因

词元比对只允许缺 1 个词元，而且缺的关键字元直接否决。发布名比站点名多两个词元：

- `2015`（年份，形状字元）；
- `s01e01e41`（连续季集范围，形状字元）。

站点名用 `complete` 代替季集范围，且不写年份，于是两个都成了“缺失的关键字元”，判重直接 Miss。

## 修复

`rust/crates/bsend/src/sites/nexusphp/search.rs` 的 `name_tokens_contained` 增加受限等价：

- 只有「Complete」一侧没写年份、另一侧是连续季集范围（`S01E01-E41`、`S01-S13`）时，才把季集范围和年份当作可互相替代；
- 两侧都写年份但年份不同，仍判不同；
- 两个不同季集范围（`S01E01-E20` 对 `S01E01-E41`）仍判不同；
- 原有 `relaxed_search_rejects_different_episode_range_same_size` 用例保留。

分词同时修了一个会掩盖该问题的老 bug：以前把所有连字符删掉，`x264-JING` / `AAC-JING` 会粘成 `x264jing` / `aacjing`，编码和制作组只剩一边有词元。现在只保留 `Blu-ray`、`WEB-DL`、`DTS-HD` 这类介质写法的连写，季集范围 `S01E01-E41` 的连字符也保住，其他连字符按分隔符拆开；`x265-GROUP` 也不会因为粘连和 `x264-GROUP` 混成同一条。单个 `S01E01` 不算季集范围，不能拿它和 Complete 整包互相替代。

新增用例：

- `relaxed_search_matches_complete_pack_against_episode_range`：Complete 整包对 S01E01-E41，命中 pthome 58420；
- `relaxed_search_keeps_different_year_complete_pack_apart`：Complete 写 2020、发布名写 2015，不命中；
- `sites::nexusphp::search::tests::*` 三条：介质连字符保留、季集范围保留、单集不算范围。

## 后续回放（2026-12-12）

- sbpt 第一条《伪装者》预检直接命中 [21684](https://sbpt.link/details.php?id=21684&hit=1)，标题 `The Disguiser Complete HDTV 1080p AAC x264-JING`，判重方式为 `name`；这次不再依赖“本地旧记录”兜底。
- 熊猫第一条《伪装者》同样命中 [143621](https://pandapt.net/details.php?id=143621&hit=1)，说明 Complete 等价不是 pthome 的单站特例。
- 麒麟第一条本地已有 [483983](https://www.hdkyl.in/details.php?id=483983)，新版 preflight 用 `localExisting` 在提交前直接阻断；以前要等真发时才由本地覆盖记录拦下。
- 熊猫第二条《绿里奇迹》列表名显示 UHD，源页实际解析出 1080p CMCT 版，命中站上已有的 [49359](https://pandapt.net/details.php?id=49359&hit=1)。这条不是判重放宽，而是源页内容和内容键名称不一致；真发前仍以实际解析字段为准。


## 覆盖写回

`m:6670376785b4a878` / pthome 已从旧 `seeding`（无 URL）补成：

```json
{"status":"seeding","url":"https://www.pthome.net/details.php?id=58420","verifyHash":"94a3fb5e0e848bddf8836adee3ee2d59aebf3041"}
```

按用户口径，qB 里有该站 tracker 的种子就是站上已发布；这条不再重投。
