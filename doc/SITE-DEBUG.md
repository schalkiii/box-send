# 新站接入与上传失败排查

这份文档讲怎么把一个新站接进来、上传被拒时从哪查、已经查过哪些站。站点清单和白名单见 `SITES.md`，整体发种流程见 `ARCHITECTURE.md`。

## 1. 什么时候用

- 新站第一次接入；
- 老站改版，原来的字段或下拉选项失效；
- 上传被站点拒绝，需要找原因。

2026-11-22 以后，不再为了判断“站上有没有”去逐个站点搜索。表单检查（命令 `formcheck`）只允许新站第一次接入时做一次，用来拿上传页字段和下拉选项；日常不要批量探测。

## 2. 先用哪些命令

| 命令 | 用途 | 会不会改站点 |
| --- | --- | --- |
| `bsend scan` | 建立或刷新 qB 内容索引 | 只读 qB |
| `bsend formcheck --sites a,b` | 拉上传页，核对字段和下拉选项 | 只读站点，不提交表单；仅新站首次 |
| `bsend layoutcheck --limit N` | 核对种子加入 qB 后的目录布局 | 只读 qB |
| `bsend plan --only 名称` | 预演一轮，只出结论 | 读站点；过渡期命令，会逐步退役 |
| `bsend reseed --draft N` | 审阅一条待发，跑预检、官方预审、字段检查 | 读站点 |
| `bsend reseed --draft N --yes` | 真正上传 | 写站点 |
| `bsend gatecheck` | 查看发布检查规则矩阵 | 只读 |

## 3. 接入一个新站要做什么

### 第零步：填好该站 tracker 地址

第一次向这个站发种时，qB 里还没有该站种子，程序抄不到带 passkey 的 tracker。先在配置里该站的 `overrides.announceURL` 填完整地址（从站点“做种/下载”页面复制），再做后面的检查。没填会直接中止上传，不会伪造一个没有 passkey 的种子。

### 第一步：能不能连上

检查域名解析、TLS、首页和上传页的 HTTP 状态。

- 域名解析失败：按关站处理；
- 连接超时：只标“连不通”，不要写成“站上没有这条内容”；
- 有证书错误：先确认是不是本机代理或证书链问题，不要直接放弃。

### 第二步：登录和权限

带 Cookie 打开上传页。

- 看到密码输入框：Cookie 失效，整站暂停；
- 看到“没有发布种子的权限”（简体和繁体都要认）：账号没有发布权限，只停发种，辅种照常；
- 正常看到上传表单：继续下一步。

### 第三步：找到真正的上传表单

页面上可能有多个表单。按下面的顺序打分定位：

```text
有 type="file" 的 > action 含 takeupload 的 > action 含 upload 的
```

导航栏的搜索表单经常混进来，早期有 9 个站因为把搜索表单当上传表单，字段类型全错。找不到静态表单，说明是 JavaScript 动态上传或自定义界面，当前版本不支持，记录下来即可。

### 第四步：核对必填字段

重点看：分类、媒介、编码、分辨率、音频编码、标题、简介、MediaInfo。

- 页面没有标题输入框：标题由站点自动生成，不算缺口，发完再核对；
- 缺 MediaInfo：可以用本机的 `MediaInfo.dll` 生成；
- 缺简介：先看源站有没有简介，不要自己编。

### 第五步：核对下拉选项

每个站的下拉选项都要拉真实值，不要凭字段名猜。

- 一个页面有多组同类下拉（例如 `medium_sel[4]` 和 `medium_sel[9]`）：每组独立配对，不能只配第一组；
- 站点写的标签和本地不同（例如站内写 `TV`、分辨率只写 `1080`）：用别名表吸收；
- 同名但含义不同（例如 `source_sel` 在某个站其实表示地区）：先判断和影视域有没有关系，无关就跳过；
- 同名重复项（两个 `AAC` 没有其他属性区分）：留空，并把歧义写进结论，不要猜。

### 第六步：跑一次只审不发

用 `bsend reseed --draft N` 看三处：

1. 本地预检：标题、简介、MediaInfo、截图是否齐；
2. 站点官方预审：有些站有自己的检查接口；
3. 将要提交的字段：尤其是多组下拉和必填项。

源站缺 MediaInfo 时用本机 DLL 生成；完结剧集要勾“完结”；缺链接按 IMDb、豆瓣、TMDB 补。

### 第七步：把结论写回站点表

只改 `SITES.md` 对应行的备注，不新建按日期命名的报告。原始表单输出留在 `formcheck.json` 里，方便下次对比。

## 4. 常见原因

| 原因 | 怎么认 | 怎么处理 | 例子 |
| --- | --- | --- | --- |
| 账号没有发布权限 | 页面出现“没有发布种子的权限”，简繁体都有 | 只停发种，辅种保留 | hdsky、pter 等 29 站 |
| Cookie 失效或 403 | 跳登录页、返回 403 | 整站暂停，重新同步 Cookie | piggo、tu88 |
| 域名失效或关站 | 域名解析失败 | 标记关站并暂停；换域复站要重新验登录、上传页和站规 | movie52；yinghua 旧域 2026-09-20 关站，2026-12-08 新域 `https://pt.yinghuapt.top/` 复站 |
| 站点换形态 | 首页正常，上传页 404 | 按关站或待重做处理 | ptlao |
| JavaScript 动态上传 | 没有静态表单，或只有文件框和隐藏字段 | 当前版本不支持 | ttg、keepfrds、hdcity |
| 搜索表单混入 | 字段类型变成搜索选项 | 按表单特征重新定位 | 早期 9 站 |
| 多组参数化下拉 | 同名字段带不同编号 | 每组独立配对 | ptba、iloli、panda |
| 选项文字不同 | 站内写 `TV`、裸数字 `1080` | 加别名映射 | aling、ptcafe、ptsbao |
| 同名不同义 | `source_sel` 实际是地区 | 判断域相关性后跳过 | aling、ubits |
| 同名重复选项 | 两个 `AAC` 无法区分 | 留空并记录歧义 | muxuege |
| 站点改写 `info.source` | 站上 hash 与上传构造 hash 不同，pieces 和标题相同 | 只对实测确认的站放行；其他站仍拒绝，防错种 | ptba、cspt、dubhe |
| 站点不收这类内容 | 站内同媒介 0 条 | 老实记缺口，不硬塞 | ptfans |
| 垂直站类目不符 | 只有曲艺、电子书、音乐 | 软提示，不算表单缺口 | haitang、kelu、dicmusic |
| 标题自动生成 | 没有标题输入框 | 不算缺口，发后核对 | tjupt |
| 不是 NexusPHP | 字段结构完全不同 | 当前版本不参与 | 17 个其他框架站点 |
| 字符边界错误 | 程序 panic 或选错值 | 按字符边界截断 | xingtan |
| 把网页描述当字段 | `<meta description>` 被读成上传字段 | 只认 `input`、`textarea`、`select` | hdcity |

## 5. 反复验证过的经验

- **先看结构，再看文字**：找上传表单看 `type=file` 和 `takeupload`；文字只用来判断权限和限流。
- **先拿证据再改映射**：改任何选项前，先拉真实的 `<select>`、字段名、权限页。没有证据不要猜。
- **用候选链吸收差异**：标题字段 `name → title`，副标题 `small_descr → subtitle`，简介 `descr → release_desc`。不要为单个站写死分支。
- **允许三种降级**：有歧义就留空；和影视无关就跳过；无法验证就回到旧行为。
- **MediaInfo 用 DLL**：图形界面版不能无界面运行；剧集包取单集或最大的视频文件做代表。
- **发完立刻挂回**：上传成功后马上从目标站下载种子并加进 qB。qB 5.3 已经移除 `skip_checking`，实际用 `seedMode=true` 和 `paused=false`。
- **处理 Cloudflare**：它会对表单里的内联 `on*=` 属性计数，4 处就可能 403；提交前清掉事件属性。
- **不要信单个回包 id**：luckpt 实测回包 `id=10230`，真实种子是 `61140`；多条新种的初始详情页打不开。发后只从回包正文或最终跳转里找链接，并且详情和下载的 id 必须对得上；对不上就记 `posted_unresolved` 等人工核对，不额外搜索。
- **停用要分层**：`pausedSites` 整站停；`reseedPausedSites` 只停发种；关站另外写 `statusNote`。
- **`existed=1` 不是作者证明**：它只说明站点上已有同 `info hash` 的条目。判断是自己发的还是别人发的，必须看详情页“由 … 发布”和发布时间；sbpt 七条实测作者全是本站账号 `Schalkiiii`，不能叫成“别人发的可辅种”。
- **简介有图不等于独立字段有图**：ptlgs 这类站把海报、截图放在 `cover` / `screenshots`，数值存在 `required` 也不代表内容被填了；上传页有字段就必须从最终简介抽图填进去。详情页 `ktorrentcover` 为空、简介 0 张图，就是没填的实证，不是站点不显示。
- **门禁分三层看**：全站硬规则（单 tracker、逐图剪死图、最低图数、上传后立刻挂回）、按站配置（`titleNoCjk`、`descrOrder`、必填字段、选档、日限额）、站点侧限制（没有 Blu-ray 档、种子文件上限、图床黑名单、Cloudflare）。前两层能改代码/配置解决，第三层只能绕开发种对象或换入口，不能硬填。

## 6. 已经查过的站

### 6.1 hdvideo

- 现象：提交后被通用“上传失败！”拒绝，文件字段和 token 都排除了。
- 原因：必填的地区字段 `region_sel[4]` 没选、题材多选 `style_sel[4][]` 没勾。
- 处理：配置里补 `region_sel[4]=2`（美国）和 `style_sel[4][]=6`（剧情）；调试时设 `BSEND_DUMP_UPLOAD=1`，会把上传回包和表单落盘。
- 结果：发布检查 8/8 通过，回包明文“发布成功！”，新种 `78856`（11.56 GB，1080p，国语/中字/HDR10）。这是必填项缺失导致的拒绝，不是文件字段问题。
- 补挂：上传回包把新种 `78856` 和相关旧种 `14469` 混在一起，旧的发后定位取错成 `14469`，qB 里没有挂上 78856。代码已改为按 id 配对详情/下载（详见 `ROADMAP.md` 4.3）。2026-11-23 已从详情页 `https://hdvideo.top/details.php?id=78856` 下载目标种补挂，qB hash `dd7f6097…`、校验 100%、状态 `stalledUP`；站点种自带 `tracker.hdvideo.top` + `hdvideo.top` 两条同站 announce，保留原样。不要重复上传。

### 6.2 luckpt

- 现象：站点自带的发布检查（LuckAudit）95/100；BDRip 的媒介和分辨率选不中；截图数量不足。
- 图片死链原因：豆瓣图床防盗链，补 `Referer` 后从 418 变 200；`img.pterclub.com` 在本机 TLS 连不上，剪掉死图后截图仍不够。不要靠关闭“清理死图”来掩盖。
- 表单实测：提交地址是 `https://pt.luckpt.de/takeupload.php`，18 个字段、9 个下拉；`medium_sel[4]` 没有 `BDRip`，BDRip 归在 `Encode(7)`，现有配置已经是 7。
- `standard_sel`、`codec_sel`、`audiocodec_sel` 和具体内容有关，不要写死一个值；等真实 BDRip 待发条目试运行时再复验。
- `team_sel` 只是软提示；可以兜底成 `Other(5)`，但会丢制作组信息，默认不填。

luckpt 的候选规则（**还没有写进 `boxsend.json`**）：

```json
"reseedRules": {
  "luckpt": {
    "selectPicks": {
      "medium_sel": "7"
    }
  }
}
```

### 6.3 qingwa

665/667 条有记录，约 99.7%。没覆盖的是成人合集和多片合集，前者被内容黑名单拦掉，后者不是适配器故障。保留白名单，不再投入映射修复。

- **Remux 标题与标签（2026-11-26 站内信实测）**：`A Touch of Zen 1971 1080p Blu-ray REMUX AVC LPCM 1.0-WScode` 被拒，原因两条：片源必须写 `BluRay`，不能带 `Blu-ray` 的横杠；媒介是 Remux，必须勾「Remux」标签。已在 `edit.php?id=208804` 把标题改成 `... 1080p BluRay REMUX ...` 并勾上 `tags[4][]=15`，页面提示“编辑成功”，标签显示 `中字 国语 Remux`。站内信 `643794` 后续确认该条审核通过，qB 本来就在做种。代码同步加 `normalize_title_for_site`（只对 qingwa 把 `Blu-ray` 写成 `BluRay`）和 `wanted_tags` 的 Remux 自动勾选，避免下一条再犯。

### 6.4 haitang 和 haoxue

- haitang：只有曲艺、有声书类目，和影视范围不匹配，已移出白名单，规则留档。
- haoxue：Next.js/Flux 单页应用，静态提交地址为空，旧检索路由 404；需要按前端接口重做，已移出白名单。2026-11-27 走站点接口真发一条（23943），引擎静态表单仍走不了，见 6.21。

### 6.5 agsvpt、tey

- agsvpt：2026-11-23 当时提交域和登录域不一致，返回“你没有该权限”并跳登录页，已 `enabled=false` 并移出自动发种白名单。2026-11-26 复核见 6.19：上传页 GET 能返回完整表单、无权限拒绝字样，旧“无发布权限”结论可能已过时，但未实证；标签值与剪图现场也记在 6.19。
- tey：发布检查曾报 `medium_sel` 没选，根因是该站 `medium_sel[4]` 只有 WEB-DL/HDTV/DVDR/CD/Track，蓝光/Remux 源没有对应项；HDTV/WEB-DL 源可正常选档。2026-11-23 已用 HDTV 源实发成功，见 6.7。

### 6.6 qilin 和 panda

站上其实已经发布（qilin 479362、panda 141276），但旧逻辑拿旧种或错误详情页当结果，记成了失败；新 hash 不在 qB。这是发后定位错误，不是上传失败。新版流程已经改成从回包正文/跳转里按 id 配对详情和下载链接，再下载目标种独立挂回；发后定位缺陷已修（见 `ROADMAP.md` 4.3）。2026-11-23 已补挂：qilin 479362（hash `bd348dfc…`，站点审核仍显示缺图，不影响做种）、panda 141276（hash `3f8ed774…`），两条 qB 校验 100%。panda 的审核拒绝（主标题中文/简介顺序）已在 6.11 修复并重提，等复审。2026-11-24 回访：详情页报“没有该ID的种子”，重提的版本没留在站上，覆盖记录已改 `gone_from_site`；qB 里那条还在。

### 6.7 2026-11-23 新实发：ptba、cspt、dubhe、ptsbao、crabpt、hdbao、tey、oshen、ptfans、itzmx

十站都是第一次向目标站发种，上传本身成功；站上返回的 `.torrent` hash 与本地上传构造的 hash 不同。ptba 已确认是站点改写了 `info.source`；cspt、dubhe、ptsbao、crabpt、hdbao、tey、oshen、ptfans、itzmx 的 pieces 和 `info.name` 未变，但具体改写字段没有逐字节核对。**这是 2026-11-23 当时的规则**：程序默认拒绝 hash 不一致，十站经 pieces 和 `info.name` 核对后加入白名单，后续同站发种直接放行。现行规则已改为只核对 pieces + 文件清单，白名单只用于日志标注，见 `ARCHITECTURE.md` 5.3。

- **ptba**：源 `luckpt` 的 `金枝欲孽`（51.9 GB）→ `https://1ptba.com/details.php?id=106718`，站上 hash `abf41c82…`，构造 hash `4f8b63e2…`。站上 `info.source` 为 `[1ptba.com] 1PTBA.COM`，本地构造写的是 `ptba`。已把站点种子下回来挂进 qB，qB 校验 100%。
- **cspt**：源 `ptba` 的 `Mad Men S01-S07`（95.1 GB）→ `https://cspt.top/details.php?id=259870`，站上 hash `cf568e1a…`，构造 hash `516522da…`。第一次补挂被 tracker 校验拦住：站上种子的 announce 在 `tracker.cspt.cc`，页面域是 `cspt.top`，`extra_announce_hosts` 缺别名。补 `cspt => ["tracker.cspt.cc"]` 后重新补挂成功；站上种子自带两条同站 announce，保留原样。
- **dubhe**：源 `soulvoice` 的 `知否知否应是绿肥红瘦`（119.6 GB）→ `https://dubhe.site/details.php?id=55492`，站上 hash `b5ebc539…`，构造 hash `0e53fd1b…`。第一次判重搜索 30 秒超时，重试才通过；表单里没有“完结”标签复选框，发布后需要人工补。已把站点种子下回来挂进 qB，qB 校验 100%。
- **ptsbao**：源 `soulvoice` 的同一条《知否知否应是绿肥红瘦》→ `https://ptsbao.club/details.php?id=135787`，站上 hash `0b0087f7…`，构造 hash `bf6e43ae…`。`source_sel[1]` 是二级分类（`剧集-美剧` / `电影-WEB-DL`），旧逻辑会按“WEB-DL”错填成 `电影-WEB-DL`；已改成先识别二级分类、type 选完后再按父子关系填，实发时选到 `剧集-大陆(23)`。已把站点种子下回来挂进 qB，qB 校验 100%；表单没有“完结”标签，发布后需要人工补。
- **crabpt**：源 `hdsky` 的 `The Disguiser`（88.9 GB）→ `https://crabpt.vip/details.php?id=240242`，站上 hash `732e2c99…`，构造 hash `fe9204e8…`。此前候选《人民的名义》卡在源站 `hdfans` 502（当时按 6 小时失败冷却被挡住），这次改选 `hdsky` 源后一次通过；站上已有同片 2160p 其他版本 214580，按策略继续发布。已把站点种子下回来挂进 qB，qB 校验 100%。
- **hdbao**：`autopost --sites hdbao --limit 1` 实际发了 2 条：源 `ptba` 的 `Mad Men S01-S07`（102.1 GB）→ `https://hdbao.cc/details.php?id=54402`，站上 hash `95eacf24…`，构造 hash `e88d740e…`；源 `hdfans` 的《人民的名义》（95.8 GB）→ `https://hdbao.cc/details.php?id=54403`，站上 hash `51ededb2…`，构造 hash `1f8a0104…`。两条都先落 `posted_unresolved`，挂回后 qB 校验 100%。`--limit` 少算 `posted_unresolved` 的缺陷已修，后续同站不再连发。
- **tey**：源 `hdsky` 的 `The Disguiser`（HDTV 1080p，82.8 GB）→ `https://pt.tey.cc/details.php?id=623`，站上 hash `c9570904…`，构造 hash `465916fd…`。该站 `medium_sel[4]` 没有 Blu-ray，蓝光/Remux 候选会被选档门禁拦住；这次改用 HDTV 源才通过。qB 里 5 条老种全走 `tracker.tey.cc`，页面域是 `pt.tey.cc`，补 announce 别名后 qB 覆盖从 0 变 5，也能抄到 passkey。上传回包同样没给详情链接，落 `posted_unresolved`；挂回后 qB 校验 100%。新种在站上暂时显示“未审”，等站点审核。2026-11-24 回访仍未审，覆盖记录落 `pending_review`，由回访接着跟。
- **oshen**：源 `soulvoice` 的《知否知否应是绿肥红瘦》（119.6 GB）→ `http://www.oshen.win/details.php?id=57082`，站上 hash `22e3dd63…`，构造 hash `0f73ae73…`。前两次分别断在“send failed because receiver is gone”和判重搜索超时；第三次站点恢复，判重正常、上传成功。回包没给详情链接，落 `posted_unresolved`；挂回后 qB 校验 100%，tracker 为 `https://www.oshen.win/announce.php?...`。表单没有“完结”标签，发布后需要人工补。
- **ptfans**：源 `carpt` 的 `Agatha.Christies.Poirot.S01-S13.Collection`（294.3 GB）→ `https://ptfans.cc/details.php?id=11111`，站上 hash `fdf27b29…`，构造 hash `4fd4392f…`。此前上传页和 IMDb 判重都超时；2026-11-23 站点恢复后一次通过。站上已有 720p 其他版本 `6095`，按“同名其他版本照样发”的策略继续上传。回包没给详情链接，落 `posted_unresolved`；挂回后 qB 校验 100%，tracker 为 `https://ptfans.cc/announce.php?...`。表单没有“完结”标签，发布后需要人工补。
- **itzmx**：源 `ubits` 的 `Liar.Game.S01.2007.2160p.WEB-DL.H264.AAC-ADWeb`（40.0 GB）→ `https://pt.itzmx.com/details.php?id=13134`，站上 hash `88e3103b…`，构造 hash `7744200c…`。此前大合集候选都被站点以“种子文件过大”拒绝；改用这个源种只有 96,934 bytes 的条目后一次通过。上传回包没给详情链接，落 `posted_unresolved`，但 `reseed-log.jsonl` 已记录详情页；补 `itzmx` 到 hash 改写白名单后挂回，qB 校验 100%，tracker 为 `https://pt.itzmx.com/announce.php?...`。详情页没找到“中字/完结”标签，发布后需要人工补。

十站共同的结论：站点改写种子元信息是正常行为，不能把 hash 不一致一概当错种；但只对实测确认的站放行，且必须 pieces 和标题同时一致。新增站先按默认严格模式跑，出现 hash 不一致再核对，不要预先扩大白名单。

### 6.8 itzmx 的 torrent 文件上限（已绕过）

- 站点 `takeupload.php` 对 `.torrent` 文件有硬上限 **266,240 bytes**，超过时返回 HTTP 200 和错误框：`上传失败！ 种子文件过大！最大允许266,240 bytes。请使用更大的区块大小重新制作种子文件，或者将内容分为多个种子发布。` 回包证据在 `upload-debug/itzmx-1795436357-a0.html`。
- 早前 Poirot 合集、周星驰合集两次返回 Kangle `HTTP 403 access denied by input filter`（`upload-debug/itzmx-1795423111-a0.html`），容易误判成 WAF 规则；后续用非合集候选拿到 200 业务错误后才确认真正门槛是**文件大小**，403 更像超大请求体触发的前置拦截。
- 解决方式优先换一个源种本身足够小的候选：`Liar Game` 的源种 96,934 bytes，构造后仍远低于上限，上传一次成功。站点提示也允许“用更大的区块大小重新制作种子文件，或者将内容分为多个种子发布”；但 2026-11-28 的 294GB 波洛合集要压进 266,240 bytes 约需 32MB 分片并重新读取、哈希全部文件，而且 itzmx 卡的是 `.torrent` 文件字节数，不是片数，重分片反而可能更大。`torrent_rewrite.rs` 现在支持 lajidui 这类片数超限时按 8 MiB 重建，但 itzmx 这条仍不自动重做分片，也不拆种。大合集/大剧包仍会被 266,240 bytes 卡住，后续给该站选种时先看 `.torrent` 文件大小，不要只看内容体积。
- 上传错误文本提取还暴露了一个 Rust panic：错误文本含中文时 `body[p..p+120]` 会切在 UTF-8 字符中间。已改为 `floor_char_boundary` 并加回归测试 `error_extraction_does_not_split_utf8`，避免再把业务错误变成进程崩溃。

### 6.9 cangbao（藏宝阁）

- 现象：`Quick Change 1990 BDRip X264 iNT-TLF`（43994）审核拒绝：未填写媒介类型、未选择分辨率、简介未包含图片。
- 媒介：标题只有 `BDRip`/`X264`，旧映射没把 BDRip 当光盘源，`medium_sel[4]` 留空。BDRip + x264 是重编码，站点 `Encode(3)` 才对。
- 分辨率：标题没有 `1080p`/`720p`，旧逻辑不从 MediaInfo 取值；实际 MediaInfo 是 1290x696，按长边归 `720p(3)`（裁黑边的 720p 编码）。
- 简介：站点简介框是 BBCode 编辑器，源站 hdfans 的简介是裸 HTML；原样提交后数据库里是 `&lt;fieldset&gt;…`，页面显示字面标签，审核端看不到 `<img>`。代码已改为默认把 HTML 简介转 BBCode（`descrFormat=html` 才保留 HTML），43994 已用 `[quote]`/`[img]` 重新提交，详情页正常渲染。
- 2026-11-23 抽查 29 条已发布种子，lajidui、ptcafe、sbpt、luckpt、ptlgs、tangpt、longpt、cyanbug、kufei、xingyunge、city13、shuioudao、xdy、baozi、novahd、ptzone 等站的历史简介也是字面 HTML；已用 `scripts/fix-bbcode-descr.py` 批量改成 BBCode，只改简介、不换种子文件，29 条复查全部为 BBCode。
- 修复后先只编辑 43994，不新发种；2026-11-23 已重提，等复审再考虑恢复藏宝阁自动发种。
- 2026-11-23 复审仍拒绝，原因变成“简介图片全部无法访问”。用登录 Cookie 读 43994 编辑页确认简介只剩两张图：豆瓣海报 `img9.doubanio.com` 裸请求 418/HTML 防盗链，`imgs.loukky.com` 本机 TLS 失败；都不可达。已用 imgbox 重传海报/截图（`images4.imgbox.com/f6/3a/MpwvlgiL_o.jpg`、`/af/5c/Z9Nm7U76_o.jpg`），带藏宝阁 Referer 均 200 image/jpeg，`edit-seed.py` 只改简介后详情页两张图正常显示。等站审核，不再私信管理。2026-11-24 回访：详情页审核图标已标 `title="通过"`，审核已过。
- 发种前门禁已加（当时按配置；2026-11-24 晚起改为全站无条件硬规则）：逐图探测死图，少于图数门槛直接拦；不再出现“图片全死但照样提交”。

### 6.11 panda（熊猫高清）审核拒绝

- 141276 `Star Wars Episode IX ... MNHDR-FRDS` 被 `NoCaps` 拒绝：主标题不得含中文、简介框要按【转载出处-制作说明-海报-简介-info-截图】顺序。
- 旧标题从源站带回了 `[50%] 剩余时间：26年4月`，中文促销尾巴没被剥掉；已在编辑页改成纯英文标题，中文只留在副标题。
- 源简介只有 `转自KEEPFRDS` + 豆瓣文字 + 两张空 `fieldset`，没有海报/截图，也不符合顺序。已重写为六个显式标记段落：转载出处 → 制作说明 → 海报（imgbox）→ 简介 → info → 截图（3 张 imgbox）；4 张图都带熊猫 Referer 实测 200 image/jpeg。编辑已提交，详情页图片和段落顺序可读，等站审核。
- 门禁已加（当时按配置；2026-11-24 晚起图门禁改为代码硬规则）：`titleNoCjk=true`、剪死图、至少 4 张图、`descrOrder` 六个标记；源简介缺图/乱序会在上传前被拦，不再靠人工事后补。

### 6.10 2026-11-23 继续实发：railgun、lemonhd

- **railgun**：源 `carpt` 的 `Agatha.Christies.Poirot.S01-S13.Collection`（294.3 GB）→ `https://bilibili.download/details.php?id=60632`，站上 hash `72889498…`，构造 hash `6debbce8…`。目标站已有其他版本 4414，按策略继续发布；上传回包没给详情链接，落 `posted_unresolved`；补 `railgun` 到 hash 改写白名单后挂回，qB 校验 100%，tracker 为 `https://bilibili.download/announce.php?...`。第一次挂回读 tracker 列表时 qB 返回 404，日志“tracker 列表核对跳过”；已确认这是刚 add 后的瞬态，挂回读列表增加 3 次短重试。
- **lemonhd**：同源同内容 → `https://lemonhd.net/details.php?id=48970`，站上 hash `3c00cbb2…`，构造 hash `d50dfa19…`。站上已有其他版本 13452，按策略继续发布；上传回包没给详情链接，落 `posted_unresolved`；补 `lemonhd` 到 hash 改写白名单后挂回，qB 校验 100%，tracker 为 `https://tracker.lemonhd.net/announce.php?...`。
- 两站都只改写了元信息，pieces 和 `info.name` 与本地源种一致；当时仍按“白名单 + pieces + 标题”三重校验放行。现行规则已改成 pieces + 文件清单，白名单只记日志。

### 6.12 2026-11-24 图片类的审核退回：ubits 379266、tey 623、麒麟 479362

- **ubits 379266**（《伪装者》1080p HDTV，源 hdsky）：站内信写“种子审核拒绝，原因：海报与截图均无法访问（图床域名已失效）”。详情页简介是 9 张 `http://i13.tietuku.com/*.jpg`（1 海报 + 8 截图），域名 DNS 无记录、http/https 都连不上，站点说得对。
- **tey 623**（同一条内容发到太乙）：简介同样是从源站带来的那 9 张贴图库链接，只是当时页面还标着 `title="未审"`，没到拒的阶段。
- 为什么藏宝阁没事：11-23 那次只修了藏宝阁 43994 自己那一份简介，也只给 cangbao/panda/sbpt/luckpt/ptlgs 开了死图门禁。这条内容 11-24 凌晨发到 ubits/tey 时，两站都没开门禁，于是带着死图照样提交。
- **麒麟 479362**（《铁拳男人》2005 BluRay）：横幅写“审核不通过，原因：缺少海报或截图（图片少于 2 张）”。简介其实有 7 张图，但 1 张豆瓣海报 `img9.doubanio.com` 裸请求回 418/HTML（防盗链），6 张 `img.pterclub.com` 本机 TLS 连不上——站审时等于 0 张可达图。
- 修法三站一样（新脚本都进了 `scripts/`）：
  1. `py -3 scripts/fetch-descr.py <站点> <id>`：读编辑页 takeedit 表单，把简介字段原样落盘（默认只读，不提交）；
  2. 备图：海报按原简介里的豆瓣图 id 带 `Referer: https://movie.douban.com/` 取；截图用 `py -3 scripts/seed-images.py --content <内容键> --video <本地视频>` 从本机正片按时间比例抓（本机没有 ffmpeg 时脚本会去 MoviePilot 路径找）。《伪装者》41 集取 EP01/EP06/EP11 各 3 帧，《铁拳男人》单文件取 6 帧；
  3. `py -3 scripts/imgbox-upload.py --json <图...>`：拿 `images4.imgbox.com` 直链；
  4. `py -3 scripts/swap-descr-images.py --descr-file 原简介 --urls 直链,直链,... --out 新简介`：按出现顺序 1:1 只换链接、不动排版；BBCode 与 HTML 都支持，张数对不上直接报错不写文件；
  5. `py -3 scripts/edit-seed.py --site <站点> --id <id> --descr-file 新简介` 先演练，再加 `--apply` 提交；
  6. 复查详情页：`imgbox.com` 出现次数等于张数（tey 那条每张在简介里出现两次，所以是 18）、旧图站点计数 0；覆盖记录用 `py -3 scripts/set-cell-note.py <内容键> <站点> "说明"` 写成“已换图、等复审、别重发”，状态留 `review_rejected`，交给 `bsend followup` 盯。
- 结果：ubits 379266 详情页 tietuku 0 处 / imgbox 9 处；tey 623 tietuku 0 / imgbox 18；麒麟 479362 豆瓣与 pterclub 都 0 / imgbox 14（7 张 ×2）。三站页面还挂着“不通过 / 未审”，站点没有用户侧“重新提交审核”的入口，等管理复审；程序不重发、不私信管理。
- 门禁现状（2026-11-24 晚起）：剪死图是全站无条件硬规则；要图的站有硬性最低图数（ubits/tey/麒麟/藏宝阁 3 张，熊猫 4 张 + 段落顺序，ptlgs 4 张 = 1 海报 + 3 截图），由 `gates::image_floor` 硬编码，不再逐站配 `pruneDeadImages` / `requireImages`。以后再发同类内容，死图会在上传前被剪掉或拦下，不会等到站审才发现。

### 6.13 2026-11-25 调试期回归：标题、图床与简介字段

- **青蛙标题规则（站内信实测）**：《伪装者》208575 被拒，原因是完结剧集标题不用写 `Complete`，勾“完结”标签即可；参数顺序必须是“分辨率 → 片源类型 → 视频编码 → 音频编码”。代码已加 `reorder_release_title`：完结内容去 `Complete`、技术词按固定顺序排，站点改写标题时也按这套顺序生成。2026-11-25 回访 208575 页面已标“待审”，208692 仍“未审”；不私信管理。
- **Qilin 的简介必须是 BBCode**：479362 原来简介是 HTML `<img>`，站审按 BBCode 图片计数，显示“图片少于 2 张”。`scripts/fix-bbcode-descr.py` 把整段 HTML 转成 `[quote]`/`[img]`，提交后详情页 `[img]` 正常渲染；审核结果还要等站点重跑。
- **CSpt 不收 MediaInfo 和图片外 URL 标签**：260049/260050 上传后都被拒，原因“简介中包含 Mediainfo”。站点的 `technical_info` 字段单独存 MediaInfo，此外简介里还带 `[url]`。处理方式：清空 `technical_info`、把 `[url=…]` 包皮去掉只留文字，再用 `edit-seed.py --clear-technical-info` 提交；等待重审。以后向 CSpt 发种前先按这条规则预处理源简介，不要等拒绝后再补。
- **UBITS 图床黑名单**：知否 3 张 imgbox 图被 `takeupload.php` 直接拒绝，错误框写“检测到种子简介中包含黑名单图床，请将图片重新上传至其他图床（例如 pixhost.to）”。这不是网络故障，也不是重复；程序要能在上传前识别站点图床黑名单，或改用 pixhost 直链。测试 pixhost API `POST https://api.pixhost.to/images`（multipart `img`）可用，返回 `show_url`，原图直链在 `img*.pixhost.to/images/...`。
- **NovaHD 的 4K 60fps 选档**：`standard_sel[4]` 同时有 `2160p/4K` 和 `2160p/4K 60Fps`，旧逻辑按 `2160p` 匹配出两个候选，判为歧义留空，发布检查报 `standard_sel 未选`。新增 `pick_resolution_option`：标题带 `60fps` 就选带 60Fps 的档，没写帧率就选普通 2160p 档；已用人民的名义实发验证。
- **标题重排的边界**：`Coraline 2009 1080p USA Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE` 旧算法把 `USA`、`MA`、`5.1` 全塞到技术词后面，页面变成 `DTS-HD USA MA 5.1`。已把地区（USA/UK/JPN…）排在片源后、视频前，把 `MA`/`5.1`/`2Audio` 归到音频细节，压制组仍在最后；hdbao 54657、ptlgs 115313 已手工修正页面标题。
- **200 未识别不能当失败**：city13 知否上传返回 HTTP 200 未识别，站内搜索 `Ming Lan` 命中自己刚发的 88256，随后 `bsend pull` 成功挂回。遇到这类回包，先站内搜索或看账号上传列表，确认没发出去才允许重试。
- **审核回访里仍显示旧结论**：qilin、shuioudao、luckpt 的部分页面在改简介后仍显示旧“审核不通过”；qingwa 208575 改标题后已转“待审”，208692 仍“未审”。编辑页字段已经更新；`bsend followup` 继续按页面标记跟踪，不把旧文案当新拒绝，也不重发。等站点自动复审或管理处理。

### 6.14 2026-11-25 源站无图补图与 audiences 的 Kimi 判重

- **源站 0 图不要当“tey 图床坏了”**：tey 623《伪装者》9 张图全部 HTTP 200；卡住的是《波洛》源种 `carpt 532`，简介 428 字节、0 个 `[img]`，编辑页没有 `takeedit` 表单（无编辑权限）。tey 每次从源种重建简介都只有 0 图，低于 3 张门禁。
- **补图脚本**：`py -3 scripts/seed-images.py --content <内容键> --video <本地视频>`。脚本用本机 ffmpeg 抽帧（可多条视频各取一帧，或单条按比例取多帧），也可用 `--douban <条目id>` 自动取豆瓣海报，默认上传 pixhost（UBITS 接受；tey 也可用），写入 `screenshot-overrides.json`；`prepare_released` 会把图追加到简介末尾。波洛这次用 S01E01 / S07E01 / S10E01 各取一帧，3 张图都返回 200；tey 预检从“简介图片 0 张”变成“3 张 ≥ 3”。下一道门是 `medium_sel`：tey 的选项只有 WEB-DL / HDTV / DVDR / CD / Track，没有 Bluray，这条 Blu-ray 合集不能硬填 HDTV，所以仍未上传；不是图床问题。
- **audiences 判重先直连，浏览器只做兜底**：保存的 Cookie 用系统 curl 直连 `torrents.php?search=` 能拿到结果页；reqwest/rustls 会被 Cloudflare 挡成挑战页，所以直连固定走 curl。2026-12-11 实测零结果有两种版式：带 `torrenttable` 表头，或只写“没有种子”没有表；两种都算“查过了、站内没有”。只有挑战页、登录页、非结果页才启动 Kimi WebBridge。Kimi 通道仍保留 2026-12-11 的导航修复：页面内 `fetch` 在没有 Turnstile token 时会忽略 `search` 参数，返回 1.26 MB、303 行的整页列表；改成导航后同一查询是“搜索结果”页、43 行。Kimi 的后台标签页卡点也保留：Edge 窗口最小化时 `document.visibilityState=hidden`，程序会单独报“标签页在后台”，提示切到前台后重试，不把验证页当“站内没有”。
- **术语**：`info hash` 是整个 `info` 字典的 SHA1，tracker/announce 不在 `info` 里；`pieces` 是每个分片的 SHA1 串；pieces 指纹（`pieces_hash`）是对 `pieces` 整串再算的 SHA1；分片长度是 piece length。三者不要混叫，详见 `ARCHITECTURE.md` 7.1。

### 6.15 2026-11-25 sbpt 归属与 ptlgs 独立图字段

- **sbpt 七条不是“别人发的可辅种”**：21764、21767、21768、21780、21782、21783、21784 的详情页作者全部是本站账号 `Schalkiiii`。`existed=1` 只能说明站点按同 `info hash` 判重，不能说明谁先发。21764 早上先被旧 `same_hash_skip` 误记，后来按 qB progress/tracker 复核为做种；其余按 `existed` 路径下载目标种、校验 pieces 后挂回。详情链接见 `SITES.md` 2.5.1。
- **ptlgs 的 `cover` / `screenshots` 是独立必填字段**：上传页有 `cover`、`screenshots`，页面写“至少需要 3 张原始截图”；实际详情页 `115117`、`115313` 的 `ktorrentcover` 是 `<img src=''/>`，简介 0 张图，说明旧代码没填独立字段。Rust 已补 `posterField` / `screenshotField`：从最终简介按顺序抽图，第一张填海报，其余一行一个填截图；字段不存在就不硬塞，简介没图时清空。ptlgs 总图数按 4 张进 `gates::image_floor`。2026-11-25 真发《苦月亮》`115350` 做字段复测：详情页 `ktorrentcover` 有海报，`ktorrentscreenshots` 有 3 张截图，qB 校验 100%；站点仍标“未审”，等审核结果。
- **为什么先剪死图再抽字段**：`apply_site_rules` 会先剪死图、转 BBCode，再重新抽一次独立字段；否则简介剪掉了死图，独立字段还留着死链，审核端仍会退回。

### 6.16 2026-11-26 挂回别名、审核判定与青蛙 BDInfo

- **qilin 480763 挂回失败不是种子坏了**：站点下载种子的 tracker 是 `www.hdkylin.top`，程序内置别名只有 `tracker.hdkyl.in`，`ensure_trackers_on_site` 把它判成“非目标站 tracker”后中止。`extra_announce_hosts("qilin")` 补上两个 host 后重跑 `bsend pull`，返回“下载器里已有同 hash、只挂目标站 tracker”，覆盖状态从 `review_pending` 变 `seeding`。
- **审核页同时有“拒绝”和“待审队列”时按拒绝算**：青蛙拒绝页会在“审核不通过，原因：…”后面补一句“修改完成后会自动进入待审队列”。旧判定先扫待审词，把已拒绝的种子误记成待审；现在先判硬拒绝词，`208692`、`208575` 已由 `bsend followup` 写回 `review_rejected`，没有发私信或复审请求。
- **青蛙蓝光原盘要 BDInfo，不是 MediaInfo**：`208692` 的站内信明确要求 BDInfo、音频编码选 Other。源页 `1ptba 89950` 有完整 BDInfo，已写入 `technical_info`；`audiocodec_sel[4]` 选 7（Other），补“原生原盘”标签。代码在 `prepare_released` 对青蛙蓝光优先取源页 BDInfo，本地 MediaInfo 生成对这类型号跳过；预检再硬拦一次，防止又交 MediaInfo。
- **图片全剪光要在提交前拦住**：白色巨塔、伪装者曾被剪掉全部图片后仍过预检。`apply_site_rules` 现在记录剪前/剪后张数，剪后 0 张写入 `required_gaps`；审阅把它计入预检阻断，`run_reseed` 在 `--yes` 前再检查一次，不把空图种子 POST 出去。单测 `all_images_pruned_sets_required_gap` 覆盖这条路径。

```powershell
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" formcheck --sites <site>

# 2) 审阅一条，不发布
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" reseed --draft <N>

# 3) 单站试运行
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" autopost --dry-run --sites <site> --limit 1
```

需要看原始表单时，带 Cookie 打开上传页，打印所有 `..._sel` 下拉的 value 和显示文字。不要把 Cookie 值写进文档、日志或截图。

### 6.17 为什么早期发布没有立刻做种（2026-11-25 复核）

- **现场证据**：2026-11-22 熊猫 `10265` 的 `reseed-log.jsonl` 一行是 `result=posted`、`cell_status=same_hash_skip`、`seeded=false`。上传确实成功，但 qB 里同 `info hash` 的种子不是只挂熊猫 tracker；qB 不允许同 hash 存两条，程序按策略跳过。旧版把任何非 `Reseeded` 的结果都包成 `posted`，所以日志和界面看起来“发布完成”，实际没做种。
- **原因一：早期上传没有目标站专属 `info.source`。** 2026-11-23 08:38 之前，`torrent_rewrite.rs` 还没接入上传链路；目标种 hash 往往等于 qB 里源种 hash，qB 只能保留一条，挂回必然走同 hash 跳过。现在 `run_reseed` 上传前会写 `info.source`、断言新旧 hash 不同，并检查新 hash 不在 qB。
- **原因二：站点刚建种时 `download.php` 先回 `torrent not registered`。** 旧版只下载一次，失败就落 `posted_unresolved`，不会自己再试；2026-11-24 的 `951c476` 改成固定 4 轮、每轮 15 秒。
- **原因三：站点改写 hash/标题时旧版直接拒绝。** 2026-11-25 的 `727001c` 把挂回校验改成只核对 pieces 指纹和文件清单（忽略首段根目录名）；hash、标题不同都放行，白名单只用于日志标注。
- **现在的边界**：新上传走“写目标站 `info.source` → 上传 → 立刻下载站点种 → 校验 pieces/文件清单 → 挂 qB”这条硬链路；同 hash 跳过仍按项目规则不补挂、不加第二条，但已修掉“跳过却报 posted”的残留（2026-11-25）。历史同 hash 条目仍需人工决定删种或重发，程序不自动改原种。

### 6.17 tjupt 上传超时：小种能发，274GB 合集后端超时（2026-11-25）

- **25GB 单条成功**：源 hdfans 24558《我们的父辈》25.31GB 真发 tjupt，`130695` 字节种子上传后回包带详情链接；站点把 hash 改成 `2e8e1a98…`、标题也改写，但 pieces 和文件清单与构造一致，程序按新规则挂回 qB，校验 100%。详情页 `https://www.tjupt.org/details.php?id=652794`，页面还标“待审核”，覆盖记录 `pending_review`，日志 note 写明“种子已挂回 qB 做种”。
- **274GB 合集失败在站点侧**：源 carpt 532《大侦探波洛全季》274.06GB，种子 371628 字节、17542 个分片。上传 POST 120 秒时 `operation timed out`；放宽到 300 秒后回 HTTP 200、正文 0 字节，正好 5 分钟，站上搜索仍只有旧的 `416154`、`236519`，没有新条目。同一请求换成 400KB 假文件只回必填项错误（2.3 秒），说明网络和 multipart 没问题，是 tjupt 后端处理这个大种子到超时/崩溃后返回空正文。
- **代码对应**：`assist.reseedRules.<site>.uploadTimeoutSec` 可逐站放宽上传超时（缺省 120 秒）；POST 网络层超时/断连**不再原样重投**，而是交回“未确认”，按名称+总大小站内核对，避免第一次已建种、第二次回 `existed=1` 把新发误判成旧种（hdfans 288175/288180 现场）；HTTP 200 空正文单独报“站点后端没有返回内容，通常是处理超时或崩溃；本次未确认发布”，不再混成“未识别的返回”。
- **日志口径**：审核待定/审核不通过但 note 明写“已挂回 qB”的，`reseed-log.jsonl` 的 `seeded` 从这次修复后的新记录起记为 true；不再因为格子状态不是 `reseeded` 就写成没做种。`652794` 那行仍是修复前写的 `seeded=false`，属于历史记录，不回改。
- **待跟进**：274GB 合集重试仍会空回包，要发得先拆小或换内容。失败冷却默认关闭，自动发种下一轮仍会再试；不想再等 5 分钟，得把它从本轮候选里摘掉。25GB 的 `652794` 等站点审核，审完由 `bsend followup` 收尾。

### 6.18 2026-11-26 lajidui 选档、图片覆盖与修复回放

- **lajidui 三个下拉不是通用字段**：`processing_sel` 是文件容器（MP4/MKV），`source_sel` 是地区（大陆/香港/台湾/日本/韩国/欧美/Other），`team_sel` 是制作组；通用选档只看标题，三项都会留空。四条种子 [85084](https://pt.lajidui.top/details.php?id=85084)、[85085](https://pt.lajidui.top/details.php?id=85085)、[84999](https://pt.lajidui.top/details.php?id=84999)、[85000](https://pt.lajidui.top/details.php?id=85000) 都出现过三项未选。`reseed.rs` 的 `fill_lajidui_quality_fields` 按简介/名称/MediaInfo 自动填，制作组匹配不到就选 Other；单测 `lajidui_quality_fields_fill_region_container_and_team`、`lajidui_unknown_team_uses_other_and_mkv` 覆盖。
- **已发四条是脚本纠错，不是手点表单**：`edit-seed.py` 先默认演练、核对输出，再 `--apply`；四次 `takeedit` 回包都是 `edited=1`，提交后重新抓编辑页复核。85084 填 MP4/大陆/QHstudIo 并补到 4 图；85085 填 MP4/大陆/Other 并补到 4 图；84999 填 MP4/大陆/Other；85000 把 `S07 Mad Men` 改成 `Mad Men S01-S07`，填 MKV/欧美/FRDS。四条仍是 `pending_review`，页面仍“未审”；没有发复审请求或 PM。
- **同一部剧的多个内容键不能只补一个**：白色巨塔 HDTV 是 `m:5a4dfe1d693cfb1b`，Fod WEB-DL 是 `m:b11ef7224f2fec09`；最初只补一个，`#85` 仍从 11 张剪到 1 张。`seed-images.py` 新增 `--also-content` 和 `--for-name` 后，按版本分别抽 3 张：b11 写 WEB-DL 帧，5a4 写 HDTV 帧；`#85` 变为 `11→4`，伪装者 `#31` 变为 `13→4`。源页 `https://carpt.net/details.php?id=13542`，伪装者源页 `https://hdsky.me/details.php?id=27637&hit=1`。
- **回放是脚本，不是看一遍日志**：`scripts/replay-reseed.py` 实际调用 `bsend reseed --draft <N>`（不传 `--yes`），本轮用它断言 `#56` 的 `source_sel[4]=10`、`processing_sel[4]=11`、`team_sel[4]=5`，`#85` 的 `11→4`，`#31` 的 `13→4`；把 `11→1`、`source_sel[4]=0` 作为 `--reject`。修完先跑回放，再执行 `--apply`。
- **补图都走脚本**：85084、Liar Game、白色巨塔 HDTV、白色巨塔 WEB-DL 的图由 `seed-images.py` 生成/上传；85085 复用 qingwa `208575` 的 4 张 pixhost 图，经 `edit-seed.py --append-image` 追加。本轮新增的 `m:667`、`m:5a4` 也用 `seed-images.py` 重写清单，不再手改 `screenshot-overrides.json`。所有新图 HEAD 200。

### 6.19 2026-11-26 站内信处理：北洋园剧集分类字段与两条上传失败、AGSVPT 标签与剪图、回访跳过非目标站

- **北洋园（tjupt）剧集分类字段：历史上已实现，本轮改成规则驱动**：中文名 `cname`、英文名 `ename`、剧集类型 `specificcat`，还有地区复选框，来自 `showcategorydetail.php?catid=402`，静态 HTML 里不存在。HEAD 版本里这段历史上是写死的 tjupt 特判 `fill_tjupt_series_fields`（`type=402` 时填三个字段）；本轮做的是质量升级，不是从零实现：改成站点规则抽象（`CategoryRule`，配置 `categoryRules` 可覆盖、缺省走内置兜底表），提交前拉分类片段按片段里的真实控件名核对，控件不在就记缺口、不臆造字段；中文名/英文名派生不出时不再静默留空，而是记本地缺口、真提交前硬拦并点名缺哪个；旧特判和旧单测已删除，没有两份重复实现。2026-11-26 只读演练（`gatecheck --sites tjupt`，只 GET 上传页和分类片段、未 POST）构造出的载荷带 `cname=无台标完整版 全41集1080P`、`ename=The.Disguiser.Complete.1080p.HDTV.x264.AAC-JING`、`specificcat=其他`，必填缺失清单为空；当时唯二阻断项都是图片底线（简介 0 张可用图、站点要求 1 张），与分类字段无关。
- **当天北洋园两条“上传失败”不是缺剧集分类字段，原因待查**：`m:0c6a4c72…` Coraline 分类是动漫，`m:2c9c8b01…` Bitter Moon 分类是电影，两条回包正文都是 `上传未成功：上传失败！`。这两条走动漫/电影分类，根本不经过剧集 402 的那三个字段；两条都是非空正文的站点拒绝，不是空回包超时。当时没有保留这两次的回包快照，站点具体拒在哪个字段上离线无法取证，记“原因待查”。对照：同批剧集 `m:5ddeceab…`（波洛合集）连续四次请求层超时、之后两次 HTTP 200 但正文是空壳，这才符合“大种子后端扛不住”的形态，和 274GB 合集 5 分钟空回包是同一类。
- **AGSVPT 方舟标签值是 52，不是 13**：方舟计划标签 value `52`；`13` 是杜比、`51` 是合并。之前代码注释和记录把 13 当方舟，已在代码里改正。[546963](https://www.agsvpt.com/details.php?id=546963) 被拒的原因之一就是方舟计划种子没勾方舟标签。
- **AGSVPT 剪死图（546963）**：简介原来 11 张图——1 张豆瓣、6 张 `img.pterclub.com`、4 张 pixhost；`img.pterclub.com` 在本机 TLS 连不上（和麒麟 479362、luckpt 现场是同一个图床问题），豆瓣裸请求 418 防盗链。剪到 4 张 pixhost 活图：1 张海报 + 3 张截图；其他字段原样保留，只提交一次。**2026-11-29 复核：页面已无“审核不通过 / (禁止)”横幅，显示 `2 个做种者 | 0 个下载者`，`followup --all` 判页面正常并确认做种，覆盖 `reseeded`。** 旧“等管理复审”结论作废；没有重发、没有私信。
- **pterclub 图在本机取不到**：`img.pterclub.com` 本机 TLS 握手失败，不是源站图片本身失效；本地剪图和补图时不能把这类链接当成可达，站审端同样打不开。
- **回访跳过不在配置里的站**：命令是 `bsend followup`，只回访配置里有的站；AGSVPT 不在发布目标里，直接被跳过。这是它被拒后一直没人管、覆盖记录还能错写成 `seeding` 的原因之一。
- **本轮回访判定干净的三条**：藏宝阁 [44189](https://cangbao.ge/details.php?id=44189) 审核通过；优堡 [379934](https://ubits.club/details.php?id=379934) 候选被允许并审核通过；青蛙 [208804](https://qingwapt.com/details.php?id=208804) 标题已是 `BluRay`、Remux 标签已勾。三条页面都无审核标记，覆盖记录 `reseeded`。青蛙同站 [208692](https://qingwapt.com/details.php?id=208692)、[208575](https://qingwapt.com/details.php?id=208575) 仍是审核没过、等站点重审，是历史待跟进。
- **AGSVPT 现状（2026-11-29 已收口）**：`sourceSites` 已 `enabled:true` 并进 `autoReseedSites`；`tags[4][]`、`announceURL`、多选标签自动勾、团队档映射都已补。546963 修海报顺序后页面已无禁止/审核标记、确认 2 个做种者，覆盖 `reseeded`。“方舟计划”的入选条件还没摸清，不是每条种子都该勾 52，仍不写进必勾标签。
- **覆盖记录纠正留痕**：内容键 `m:5826983b00126e58` 的 agsvpt 格子原来写成 `seeding` + 源站 `cyanbug.net` 链接（`https://cyanbug.net/details.php?id=5586`），状态错、链接是源站；已改为 `review_rejected` + `https://www.agsvpt.com/details.php?id=546963`，后来修海报顺序、补标签 52 和 4 张图；2026-11-29 页面已无禁止/审核标记、确认做种，覆盖改为 `reseeded`。内容键 `m:0996dd966965cbb1` 的 tjupt 格子保持 `pending_review`，`note` 改成“2026-11-26 已补海报+截图和 `[mediainfo]`、重新进待审、还差中文名拆分”。

### 6.20 2026-11-26 上传页类型分类器、地区/年代/同名消歧，以及"请求没通"的新坑

- **上传页先分类，再谈字段**：新增 `sites/upload.rs` 的 `UploadPageKind`，把抓到的上传页归成七类——静态表单 / 无权限 / 登录失效 / 2FA 中间页 / 人机验证拦截 / 单页应用走接口 / 无表单。判定顺序是登录墙 → 权限 → 静态表单 → 2FA → 验证拦截 → 单页应用 → 兜底；**静态表单优先**，页面上挂着 WAF 探测脚本但真有表单的站不会被误判。演练落盘 `formcheck.json` 的 `errorKind`，中止报错也带前缀（`[no_permission]`/`[login]`/`[two_fa]`/`[challenge_gate]`/`[spa_api]`/`[no-form]`），人机验证和 2FA 明确写"要前台真实浏览器、标签页不能最小化"，不再统一糊成"没有可解析的静态上传表单"。
- **6 个动态界面站的真实形态**：hddolby 其实是标准静态表单（17 字段 / 9 下拉），只是会话带 2FA；hdcity 是两段式（首段只有文件框 + 5 个隐藏字段，标题/简介/MediaInfo 在上传后的编辑页填）；mypt 是 18:00–07:00 自行禁传 + Cloudflare 挑战页；ptt、ttg 是账号/板块没有发布权限（不是表单问题）；rousi 是 React Router 单页应用，建种接口在懒加载包里。逐站结论见 `SITES.md` 2.7。
- **`formcheck` 现在也应用逐站规则**：以前只有 `gatecheck` 加载 `reseedRules`、跑 `selectPicks`，`formcheck` 不加载，导致同一站两边结论打架（演练说 team 没选、门禁说已选）。现在两条链路共用同一套规则，单测 `formcheck_and_gatecheck_share_rules_and_conclusions` 锁住。
- **地区下拉、年代档、同名候选**：`source_sel` 在部分站是**地区**（不是画质），通用填充按标题/副标题/简介里的地区词配对，配不上落其它；ubits、lajidui 原来写死在站点函数里的地区映射已迁到这一层（行为不变）。`processing_sel` 遇到年份语义（如 2015=19）就从标题→副标题→简介→MediaInfo 抽发行年份，抽不到留空，不拿 REMUX/REPACK 硬填。同名全等选项（muxuege 两个 AAC）按页面文档顺序取首个，不再一律判歧义留空。muxuege 的 6（普通编码组）和 14（与全景声同组）在 HTML 里完全区分不出来，要等能打开已发布种子的编辑页再核对含义。
- **分类联动行不算缺口**：xingtan 这类按分类渲染 `mode_<分类id>` 隐藏行的站，隐藏行的空下拉不再记缺口（实测 326 条不再误报）。但页面带 `type` 分类下拉的站（iloli、muxuege 的 4/6 分支行）不启用这条排除，分支行照常校验。两级分类靠点页面里的树切换，静态 HTTP 驱动不了，仍需浏览器。
- **"请求没通"先看系统代理**：引擎默认直连（`.no_proxy()`，不读系统代理；PT 站 passkey 与账号 IP 绑定，默认不走代理既避免连不上也避免算异常登录）。个别只能过本机代理访问的站，可以在该站配置 `overrides.proxy` 显式开代理（见 `OPERATIONS.md` 7.1），代理只影响这一个站的客户端，qB、CookieCloud 和其他站仍直连。所以浏览器能打开的站、`bsend` 默认可能连不上——gtk 早期就是这样：浏览器登录态正常、上传页 37 字段可用，`bsend` 直连回 `os error 10060/10054`；2026-11-27 已给 gtk 配按站代理，链路可达，见 6.21。遇到这类先分清是"站挂了"还是"只能过代理"，不要把人机验证页或代理问题当成站点关闭。
- **共享 tracker 站的 announce 不在站点页面上**：gtk 用的是 `t.myaltbox.com`，站点个人页/规则页都不印完整 announce，控制台上那一行还被打了模糊；可靠做法是从下载的 `.torrent` 里读 `announce`，或从 qB 现有种子 tracker 抄（该站 qB 里有 170 条，passkey 一致）。按域名过滤 qB 会误判成"0 条、抄不到"。
- **熊猫 141276 的去向已定性**：站上详情页回「错误 没有该ID的种子」，条目已删；qB 里该站 431 条种子全部 100%，另有 1 条 `3f8ed774…` 挂失效 tracker（状态 2、还没收到站点回包，所以没有报错原文），由外部清理工具处理，不手删、不列本项目人工待办。2026-11-24 当时暂停自动发种；2026-11-27 已用 141840 真发一条、上传后立刻下载站点种子、核对 pieces/文件清单、挂回 qB 校验 100%，暂停已撤销（见 `SITES.md` 2.7⑤）。

### 6.21 2026-11-27 五条实发、iloli 浓度门槛查清、三个硬阻塞站二次复核、gtk 与 freefarm 复核

- **五条真发，详情页与 hash 见 `SITES.md` 2.8**：panda 141840、muxuege 59990、fenghuang 39168、xingtan 456304 上传后把站点种子挂回 qB、校验 100%、只挂目标站一个 tracker；haoxue 23943 是走站点接口发的，不是引擎发的，待审期间下载接口回 404，当次没挂回，等审核通过由回访下载挂回。
- **熊猫 141840 是 `descrOrder` 装配能力的首条实测**：站规要求简介按【转载出处】【制作说明】【海报】【简介】【info】【截图】六段排列；历史 141276 那版是发到站上之后手工重排的。本轮引擎在发种前按规则装配，装配后自查段序、图数下限、MediaInfo，缺任一项就阻断不提交。这条 7 张图（1 海报 + 6 截图）逐张 200，简介六段齐全；页面角标 `title="未审"`，progress 1，单 tracker `tracker.pandapt.net`，40,063,028,807 字节 / 13 文件。
- **muxuege 59990**：源简介只剩 1 张豆瓣海报，用抽帧脚本补 3 张 pixhost 截图后满足门禁；hash `76692871e8c0ed233f0d7828e1f6d56a7566ae54`，progress 1，单 tracker `pt.muxuege.org`，128,401,739,986 字节 / 73 文件，页面角标 `title="未审"`。
- **fenghuang 39168**：详情页编号是从站点下载种子的评论字段取到的。
- **haoxue 23943**：接口回包 `code=0`、`approval_status=0`，页面标「审核中」；pieces 指纹与本地副本一致（73 个 mp4 / 128,401,739,986 字节）。上午又查了两次仍是 `approval_status=0`、页面「审核中」，收件箱没有驳回留言；5 张图（海报 1、九宫格 1、截图 3）HEAD/Range 全部 206 存活。已审的 23941、23928 同下载接口 200，未审的 23943 回 404 `{"code":1004,...,"message":"资源不存在"}`。站规明令禁 FRDS 作品，引擎给该站的两条候选都是 MNHD-FRDS 压制，已排除。
- **xingtan 456304（书籍/PDF 类目，手动发）**：影视不收的证据是站内真实种子列表前 30 条全是教材/专著/文档，没有电影/剧集/纪录片；分类树最接近的「戏剧影视」叶子点开只有类型、格式两个下拉。站规原帖这次 404 打不开，不引用没复核过的站规原话。这条「初中英语八年级上册【电子课本】」归到 课程与教学论 / 书籍 / PDF，标签「确认」，进候选区待审核（保留约 1 天 23 小时）。上传用 info hash `7e028f0e3eaf9daf5ee0ea8db4888ed17cf182cf`，pieces 指纹 `608379ab68ae0c441483c264a30f37934f57783f`，`info.source` 是 `[xingtan.one] 杏坛`；站点回传种子与上传种子在 announce、name、source、长度、pieces 指纹、文件清单、info hash 七项上完全一致，已作为独立种子挂回 qB，progress 100%、只挂星潭一个 announce，原 hxpt 源种原样保留。查重双证据：qB 里原种只挂 hxpt、没有星潭 announce；站内检索沪教8A、8A英语、英语课本 八年级、舒白梅、八年级 英语、沪教版 英语 等关键词均 0 条。内容键 `m:a733ec64fdbb4fbd`（沪教8A英语课本.pdf，7,830,090 字节）。
- **iloli 的 tracker 是独立域，旧逻辑认不出已有做种**：announce 主机是 `a.x-anime.cc`，不是站点同域；完整 announce 从站内两条种子（56406、56211）的 .torrent bencode 里取出，两条一致，74 字符；qB 里本来就有 163 条挂这个主机的种子（passkey 一致）。引擎原来按站点域名匹配 tracker，会把这个站的已有做种认不出来，于是把两条本来 100% 在做种的内容（Poirot、周星驰合集）当成缺口；上传守卫又因为配置的 announce 主机不在允许清单里而拒绝上传，客观上挡住了重复上传。**已修**：配置里填了 `overrides.announceURL` 就自动把该主机并入允许清单（和页面 host、内置别名、手写 `announceHosts` 去重合并），识别已有做种和上传守卫两处消费同一份清单；没填 announceURL 的站行为不变。修完后这两条假缺口从草稿里消失。
- **iloli 拒因已查清：账号发布记录的二次元浓度门槛，不是同剧重复**：《知否》两次提交都被站点拒绝、未建种、未挂回，`reseed-log.jsonl` 记 failed。第二次回包正文被留档抓到（`artifacts\iloli-upload-1795736380253.html`），错误框原文：`发布者二次元浓度不足，无法发布该类型资源。当前数量浓度 0.00%（须不低于 50%），体积浓度 0.00%（须不低于 40%）。` 站点上传页规则原文：在种子区发布非二次元时，二次元条数须 ≥50%、体积须 ≥40%；二次元只算漫画/CG杂图/动漫杂志和动画（Animation），非二次元算电视剧、综艺、纪录片、电影，来源写日本（JPN）的不计入。这里的比例按账号的**发布记录**算：该号当前做种 163 条（电影 102、电视剧 39、动画 15 条/232.94GB），但发布记录是 0 条（`type=uploaded` 返回「没有记录」），所以数量/体积都是 0.00%。这是账号级站侧阻塞，不是表单问题；站上虽有同剧另一版本 31565（UBWEB 2160p），但回包没说重复，不按重复下结论。要在这站发非动画内容，得先从这个号发出二次元素材（动画/漫画/CG/动漫杂志），把发布记录里的条数和体积养到门槛以上。《广告狂人》没提交：iloli 的 audiocodec_sel 里 AC3 有多个同名候选（`DD/AC3`、`DD/AC-3`、`AC3` 这类），引擎判歧义留空不猜，被 G2 质量档门禁拦住。
- **三个站点侧硬阻塞，二次真实浏览器复核，不是静态解析失败就放弃**：
  - xingtan：见上条书籍实发；影视仍无处归档。
  - hdu：`/`、`/torrents.php`、`/upload.php`、`/login.php` 都回 200，但都是 253–264 字节自动刷新壳，原文「服务器负载过高，正在重试，请稍后...」，壳里没有真实表单；页面上那个 `[EASY-UPLOAD]` 按钮是本机 PT 助手浏览器扩展注入的，不是站点组件，别当成动态上传界面的证据。
  - aling：首页/登录页/上传页浏览器侧都是 HTTP ERROR 500；只读抓响应头 `cfOrigin;dur` 241/238/234 ms、`cfEdge;dur` 3–8 ms，源站两百多毫秒就报错，不是边缘排队超时，也不是 WAF。
- **gtk 两条候选都停在提交前，没有发布**：《大侦探波洛合集》站内真重复，站上 7696 与本地 pieces 指纹 `c058abaab5de65186b26418911db9d77af1af93e`、155 文件、294,270,271,759 字节三项全一致，2024-05-18 匿名发布、8 人做种；本地 63 条同名副本都 100% 但没挂 `t.myaltbox.com`，不重发。《知否知否》字段缺口已用配置补上：`team_sel` 落 Other=5，标签勾「国语」=5、「中字」=6；表单没有「完结」复选框，只能靠副标题写全 73 集；MediaInfo 只取到单集 E16，2851 字节。回放演练（草稿 17、未提交）字段数 13→15，简介 8663 字节、4 张图逐张 200，预检无阻断。账号是 User 等级，站规写明 User 只能周六 12:00–周日 23:59 发布，本次周五早上不能发，等窗口。gtk 已临时加进 `autoReseedSites`，`overrides.proxy=http://127.0.0.1:7890` 与 `overrides.announceURL` 已配。站内已有 5 个其他版本《知否》（18185 UBWEB、13068 DBTV、9015 QHstudIo、8611 HHWEB、5230 OurTV，都 78 集），本条 73 集 119.58GB，存在审核判重风险。
- **freefarm 两域是镜像，维持 `pt.0ff.cc`**：`pt.0ff.cc` 与 `farmm.cc` 是同一站点的镜像，配置维持 `pt.0ff.cc`，不切 `farmm.cc`，也不为切域补 cookie。两域都已登录 Schalkiii / UID 5481（LV1 User）。上传页两域一致：主表单 POST `takeupload.php`，38 input + 18 select + 2 textarea；另两个搜索表单各 1 input + 1 select，全页 62 个控件；无权限拒绝字样，页面 tracker 提示 `tracker.0ff.cc/announce.php`。仍在 `pausedSites` 里没动。

### 6.22 2026-11-28 “发布成功”却被断种删除：现场和防法

- **先把三件事拆开**：上传成功 = 站点收下种子、生成详情页；审核通过 = 站点允许展示；做种成功 = qB 只挂目标站 tracker、`progress=1`、tracker `status=2`，且站点同伴表能看到自己。前两件都不保证第三件。
- **熊猫 141276**：候选种子 24 小时没人做种，被系统直接删掉；详情页后来回“没有该 ID 的种子”。[141276](https://pandapt.net/details.php?id=141276)
- **麒麟 479362**：站内信 354775 管理员审核通过，354776 同时间编辑，354778 同时间“因断种过久，被系统自动删除”。qB 里同内容 `bd348dfc…` 的 tracker 现在回 `Torrent not exists`，是死条目，不能再记做种。[479362](https://www.hdkyl.in/details.php?id=479362)
- **熊猫 10265 是另一类假成功**：上传成功，但 qB 里同 `info hash` 的种子不是只挂熊猫 tracker，qB 不允许同 hash 存两条，挂回走同 hash 跳过；旧版把非 `Reseeded` 结果包成 `posted`，日志和界面看起来发布完成，实际没做种。[10265](https://pandapt.net/details.php?id=10265)
- **防法**：发布后按三段状态记：`uploaded`（站点已收）、`pending_seed`（已挂回、tracker 未确认或站点未看到）、`seeded_confirmed`（只挂目标站 tracker + `progress=1` + tracker `status=2` + 站点同伴表看到自己）。审核通过后也要立刻下载站点种子、核对 pieces/文件清单、挂回 qB 并保持做种；qB 要长期在线，文件不能移动，磁盘留足空间。
- **站点侧规则表要补**：候选窗口多少小时、多少做种者算合格、断种多久删、审核前是否允许下载、审核通过后是否必须立即挂回。做不到长期在线的站，不进自动发种名单。
- **被删后不要盲目重发**：先查 qB 文件是否完整、目标 tracker 是否还有效；像 479362 这种 tracker 已回 `Torrent not exists` 的死条目，先交给外部清理工具处理，不手删。确认能持续做种再决定是否重发，否则重发还会被删。

### 6.23 2026-11-30 hdwing 源站接入：Turnstile 正常页、详情页大小、标题音频

- **登录态本身没问题**：`cookies.json` 里有 hdwing 的 `cf_clearance`、`hdchina`、`PHPSESSID`，带 Windows Chrome 126 UA 用系统 `curl.exe` 访问首页、`torrents.php?search=…`、详情页都是 200，账号 `Schalkiii`。默认全局 Mac Chrome UA 才会被 Cloudflare 判挑战。
- **三处链路都要走 curl**：只给 `build_adapters` 传站点 UA/useCurl 不够，转种实际走 `reseed::adapter_for`；搜索、详情页、种子下载都要有 curl 分支；否则会出现“搜索能过、详情页又被拦”的半通状态。上传仍走 reqwest multipart，避免把文件重放逻辑换掉。
- **正常页不能当挑战页**：hdwing 每个正常页面都带 `<div id="turnstile_gate">` 和 `challenges.cloudflare.com/turnstile/api.js`；`upload.rs::block_notice` 原来把 `cf-turnstile` 当挑战标记，导致正常页被判限流。现在只认 `<title>Just a moment`、`challenge-platform`、`cf-chl` 等真正挑战标记。
- **详情页大小取错版本**：hdwing 主信息是 `大小：6.26 GB`，旧解析只认“大小标签在单元格开头”，退回相关种子表格抓到 `16.49 GB`，被判 `17706002678 vs 6717295795` 不匹配。现在 `li` 也参与选择，`after_size_label` 在整段文本里找标签，并支持 `6.26 GB制作组：其他` 这种无空格写法。
- **实际结果**：`Resident.Evil.2026.REPACK.1080p.AMZN.WEB-DL.DDP5.1.Atmos.H.264-Kitsune`（6,717,295,795 字节）用 hdwing [837121](https://hdwing.org/details.php?id=837121&hit=1) 作源，info hash `9987d7d1c882…` 与 qB 一致；luckpt 草稿已落，hdfans 站点 502 恢复后草稿也已落盘。
- **同批三条草稿的预审失败不是图片床坏了**：119 空简介是 `strip_mediainfo_block` 把整个未闭合技术块（连注入图）清空；89 的 BDInfo 在 HTML 转 BBCode 后才出现，转完要再剪一次并补回条目链接；120 是标题重排把压制组插到 `MA5.1` 前、`MA5.1` 没拆空格。三条回放均已 100/100，尚未提交。详细字段修复见 `doc/SITES.md` 2.13。

### 6.24 2026-12-01 管理员改动：北洋园国家前缀、杏坛书籍标题与专业

- **北洋园 652794 的 `[其他]` 不是站点自动加的，是我们填的 `specificcat` 兜底**：北洋园剧集表单 `specificcat` 是自由文本输入，旁边只有大陆/港台/美剧/日剧/韩剧/英剧/泰剧快捷按钮，其余国家要求手填。旧逻辑只在标题/副标题/简介里找这几个站点标签，找不到就写“其他”。本条源页 `hdfans 24558` 的简介明确写 `◎产　　地　德国`、`◎上映日期　2013-03-17(德国)`、IMDb 段 `国家: Germany`，却因为“德国”不在 `SERIES_REGIONS` 被漏掉。管理员审核通过时把主标题从 `[其他]` 改成 `[德国]`，不是站点自动纠正。
- **修法**：`apply_category_rule_fields` 的 `SpecificCat` 仍先匹配站点既有标签（保持“美剧/英剧”这类站点习惯），匹配不到再扫描带“产地/国家/地区”字样的行，从 `德国/德國/Germany` 等别名取国家，最后才落“其他”。片名里的地名（如《美国往事》）不算产地，避免把电影名当国家。`first_bracket_name` 同时改成优先取 `【中文名/英文名/别名】` 里含汉字的那一段（没有汉字才取第一段），避免 `cname` 把英文名和别名一起带进主标题。
- **电影分类也有同类必填项**：北洋园电影 `401` 的 `district` 是必填文本控件，页面同样只有快捷复选框。2026-12-01 新增 `CategoryFieldKind::District`，只按简介产地行取值，不先查剧集标签，也不用片名地名顶替；归不出时落“其他”。这样电影和剧集两条上传路径都不会漏国家字段。
- **杏坛 456304 的标题和专业以管理员改动为准**：2026-12-01 管理员 alexk 消息“标题、专业我修改了一下，你参考”。[详情页](https://xingtan.one/details.php?id=456304) 主标题现在是 `义务教育教科书：英语，八年级上册`，保留全角冒号、逗号；专业显示 `专业区:人文教育`，编辑页分类显示“教育学”、勾 `tags[40]=12`（修正）。2026-11-28 按同系列七年级教材选 `高等教育`（`type=947`）是错的，不能再按年级类推。杏坛仍是书籍/PDF 手动发种，页面仍 `title="未审"`，只能记 `pending_review`。
- **覆盖记录已同步**：北洋园 652794 仍 `reseeded`，note 补根因和修法；杏坛 456304 仍 `pending_review`，note 补管理员改动和“高等教育判断错误”。两条都附详情页链接。

## 7. 调试期回归的检查顺序

逐站再发时按这五步走，目的是不漏发，也不把同一条重复发出去：

1. **先看 qB 和账号上传列表**：qB 里有目标站 tracker 就当作已有；没有再看站内搜索或账号的已发布列表。回包超时、200 未识别、空白页都只算“结果未知”，不能直接重发。
2. **发前人工核对五件事**：标题技术参数顺序、简介里的图片和 MediaInfo、分类和下拉选项、站上有没有同名或同分片、站点最近站内信里有没有新规则。
3. **上传后立刻把站点种子下回来挂进 qB**：下载 `.torrent` 后核对分片和 `info.name`；站点刚建种常先回 `torrent not registered`，按程序内置的 4 轮、每轮 15 秒重试，仍拿不到才落待人工。
4. **审核状态按页面明写字样记**：站上已发布但页面还标“未审”记等站点审核；明写“审核不通过”记审核没过；页面说没有这条记站上已找不到。旧拒信不会因为改了简介/标题自动消失，`bsend followup` 继续按页面跟踪，不能把旧文案当新拒绝。
5. **改种子前先读站规和错误框原文**：标题顺序、完结标签、简介是否收 MediaInfo、图片图床黑名单都要按站点原话处理；没有用户明确允许，不给站点管理发站内信。

判断优先级始终是：**站上有没有 → 以 qB 和账号上传列表为准；一条种子只挂一个站；结果未知先核实再决定重发。**

## 8. 相关文档

- 站点总账和白名单：`SITES.md`
- 数据文件和 `formcheck.json` 字段：`OPERATIONS.md`
- 发种流程和单站点规则：`ARCHITECTURE.md`
- 还没做完的事：`ROADMAP.md`
