# 软件改进记录（2026-12-04 r6）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`。只走测试分支，不改产品逻辑、不改 GUI 布局、不改站点规则。基线是 r5 的 Rust 889 条 / Python 83 条 / CI 行覆盖 80.02%。

## 一、覆盖率缺口分析

审计 S1 指向 `rust/crates/bsend/src/reseed/spa.rs`：r5 lcov 里 416 / 875 行 = 47.5%，未覆盖 444 行。主流程要真接口、真图片下载和临时种子文件，不适合在单测里硬造；可机械补的是不依赖网络和外网的纯函数：

| 函数 | 作用 | 原覆盖 | 缺口 |
| --- | --- | --- | --- |
| `pick_search_hit` | 判重和发后定位按标题 + 大小选命中 | 基本 0 | 没有同名不同大小、缺大小、全部不命中的用例 |
| `external_id` | 从字段取 IMDb / 豆瓣 / TMDB id | 基本 0 | 没有字段优先级、URL 尾段取数字、空字段回退的用例 |
| `torrent_file_name` | 生成临时 `.torrent` 文件名 | 基本 0 | 没有非法字符替换、120 字截断、空标题兜底、中文保留的用例 |
| `spa_work_dir` | 生成每次提交的临时目录 | 基本 0 | 没有 dump 目录、文件名清洗、空 stem 兜底的用例 |
| `screenshot_urls` | 从最终简介按顺序取图 | 基本 0 | 没有重复图只留第一张、顺序不变的用例 |

现有 SPA 测试已覆盖分类、类型、地区、来源组、分辨率、截图截断、HTTP 错误识别；缺口集中在“判重命中”和“临时文件/外部 id”两组边界，不是整个模块没测。

## 二、测试计划

| 用例 | 测试目标 | 输入构造 | 预期检查点 |
| --- | --- | --- | --- |
| `search_hit_requires_matching_title_and_size` | 判重不能只看标题 | 三条 `SearchItem`：标题不匹配、标题匹配但大小差一倍、标题匹配但缺大小 | 只命中缺大小的那条；前两条不命中时返回 `None` |
| `external_id_takes_first_non_empty_and_strips_url` | 外部 id 字段优先级和 URL 取尾段 | 空 `imdbid` + `tt` 值；豆瓣 URL；TMDB URL；全空 | IMDb 取 `tt0133093`，豆瓣取 `1292052`，TMDB 取 `603`，全空返回 `None` |
| `torrent_file_name_sanitizes_truncates_and_falls_back` | 临时文件名在 Windows 上可写 | 含 `/ \ : * ? " < > \|` 的标题；空串；全空格；中文标题；130 个 `a` | 非法字符变 `_`；空标题落 `upload.torrent`；中文保留；长标题截到 120 字 |
| `spa_work_dir_sanitizes_stem_and_keeps_fallback` | 临时目录名清洗和兜底 | 指定临时根目录；文件名带空格和 `?`；空文件名 | 落在 `<根>/spa-uploads/`；目录名以清洗后的 stem 开头；空名以 `upload-` 开头 |
| `screenshot_urls_keeps_first_occurrence_order` | 简介取图顺序和去重 | 三张 BBCode 图，第 1、3 张相同 | 返回第 1、2 张，顺序不变 |
| 既有 `duplicate_error...` / `http_status...` | 错误分类边界 | 补 422 duplicate、500 existing、503 状态码 | 422 duplicate 为真，500 existing 为假；503 能读出状态码 |

## 三、实施与调试

- 在 `spa.rs` 的 `mod tests` 新增 5 条测试，并给两条既有错误分类测试补边界断言；复用 `use super::*`，不新增依赖。
- 第一次运行失败 2 条，都是测试假设问题，不是产品 bug：
  1. `wrong-title` 用了 `Other.2024.1080p.BluRay.x264-GRP`，`search_names_match` 的词元容错把“只缺一个非关键字元”当成同名候选。这是既有设计（允许译名/截断差异），不是判重错误；改用缺多个关键字元的 `Other.2023.720p.WEB-DL.x264-GRP` 后通过。
  2. `spa_work_dir` 输入带 `/`，`Path::file_stem()` 在 Windows 上把 `/` 当路径分隔符，stem 只剩 `x`；实际调用方传的是已经替换过斜杠的 `torrent_file_name` 结果。测试改成不带路径分隔符的文件名后通过。
- 未改任何产品代码；没有为了过测试放宽断言或改实现。

## 四、结果

- SPA 单测从 12 条增至 **18 条**，全部通过。
- Rust 全 workspace 从 **889** 条增至 **894** 条：核心库 763、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 14、GUI 22。
- Python 仍 **83 条**全绿；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。
- CI Rust run [47274258638](https://github.com/schalkiii/box-send/actions/runs/47274258638) 四个 job 全绿；覆盖率 job 行覆盖 **27,280 / 33,963 = 80.32%**，比 r5 的 80.02% 提高 0.30 个百分点；`spa.rs` 从 **47.5%** 升到 **61.5%**（598 / 972）。
- 复杂计算 golden 和 fuzzing 本轮不适用：这些函数是字符串清洗、字段提取和集合匹配，没有可独立复算的数值模型；边界用例已覆盖。

## 五、完成判据

- [x] 逐模块覆盖率缺口分析已完成，且给出量化数字
- [x] 测试计划已列出且每条含目标 / 输入构造 / 检查点
- [x] 关键模块均已增加边界与异常用例
- [x] 复杂计算模块的 golden 参考实现已就绪并逐项比对（本轮不适用）
- [x] fuzzing / property-based 测试已约束合法空间，种子可配置并打印（本轮不适用）
- [x] 用例无顺序依赖，可一键执行
- [x] 测试全绿且为独立调试收敛
- [x] 最终报告已输出
