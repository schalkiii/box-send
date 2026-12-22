//! 内容索引：辅种去重的核心（方案第四节）。
//! 一段「内容」的身份只认 v1/v2 hash；文件清单摘要用于描述和比对，不能在缺少
//! pieces 指纹时把不同 hash 的种子合并成同一内容。同 hash 成员仍可增量更新。
//!
//! 独立 `coverage.json` 落盘（与 GUI 版 state.json 分开，不互相撑大）；种子从下载器
//! 消失后条目保留 `archiveDays` 再清，保住「已辅/已转」记录——同内容重新入下载器时
//! 不用从头铺。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::manifest::{comparable_key, manifest_digest};
use crate::models::{LocalTorrent, TorrentFingerprint};

/// 内容 × 站点 格子的结论（统一决策表）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageStatus {
    /// 已在做种（tracker hosts 含该站）
    Seeding,
    /// 已辅种成功
    Assisted,
    /// 已转种成功
    Reseeded,
    /// 上一轮推送还没确认做种：校验未完成，或校验到 100% 但目标 tracker 还没回包。
    /// 这是“发布后的做种确认”，不是站点审核。
    #[serde(rename = "published_checking_seed", alias = "verifying")]
    Verifying,
    /// 站内检索命中但清单对不上（C 级），待人工核对。
    /// 这是“本地证据不够、要人看”，不是“站点还在审核”。
    #[serde(rename = "manual_check_pending", alias = "review_pending")]
    ReviewPending,
    /// 目标站已有同片其他版本（pieces 不一致），程序化判定，不再人工确认
    OtherVersion,
    /// 目标种与下载器已有种子 info hash 相同：qB 不允许同 hash 两条，按策略
    /// 不改动原种子。本地已有不等于本站已做种，保守跳过并留人工核验。
    SameHashSkip,
    /// 人工否决（不是同一内容）
    Rejected,
    /// 站内没有（负缓存，missTTL 天内不再重搜）
    Miss,
    /// 站内没有且源站也没定位到源种，进待找源清单
    WaitSource,
    /// 推送/上传失败
    Failed,
    /// 转种臂生成的待发草稿（v1 默认：转种只出报告）
    ReseedDraft,
    /// 命中内容类型黑名单（教育/成人等）等按策略不再自动发的草稿：终态，第二轮起不再入队
    Skipped,
    /// 站点明确要求改走候选入口（NexusPHP 的 offers.php，例如判定种子超过体积上限）。
    /// 这不是“已跳过”，而是要人后续去候选页提交：覆盖记录留着、`status` 单列“待跟进”，
    /// 但程序不自动重试（重试只会再被同一规则挡住）。
    PendingOffers,
    /// 候选已提交，等站点审核（上传页要求候选区、`waitcheck=1` 的真实回包）。
    /// 这不是“已发布”：候选通过前站点不会给正式种子，也不该挂 qB；覆盖记录留着等回访。
    CandidatePending,
    /// 站上已经发布，但站点还没放行：详情页标着未审，或下载种子时回“尚未通过审核，请稍后再试”。
    /// 种子在站上，只是拿不到、挂不了 qB。关注点是站点审核，不是本地做种；
    /// 如果种子已经挂回 qB，做种确认由 `Verifying` 那条线另行核验。
    /// 不算失败（不进失败冷却）、不重发（重发只会得到重复种）；也不做站内检索兜底
    /// （只会命中同名旧种）。等回访（`bsend followup` / 自动发种每轮开头）看到审核标记消失，
    /// 再把站点种子下回来挂进 qB。
    #[serde(rename = "published_awaiting_review", alias = "pending_review")]
    PendingReview,
    /// 站点明写审核不通过（附原因）。种子可能仍在 qB 做种；要人改简介/种子后在站上处理，
    /// 程序不重发、不自动重试。
    #[serde(rename = "published_review_rejected", alias = "review_rejected")]
    ReviewRejected,
    /// 回访时详情页报“没有该ID的种子”（或 HTTP 404）：站上已经没有这条。
    /// qB 里那条种子可能还挂着该站 tracker，但站上没有对应种子了；由人决定删不删、要不要重发。
    /// 这条结论比“qB 里有该站 tracker”更直接，扫描时的做种标记不覆盖它。
    GoneFromSite,
}

impl CoverageStatus {
    pub fn label(&self) -> &'static str {
        match self {
            CoverageStatus::Seeding => "已在做种",
            CoverageStatus::Assisted => "已辅种",
            CoverageStatus::Reseeded => "已转种",
            CoverageStatus::Verifying => "做种待确认",
            CoverageStatus::ReviewPending => "待人工核对",
            CoverageStatus::OtherVersion => "其他版本",
            CoverageStatus::SameHashSkip => "同 hash 跳过",
            CoverageStatus::Rejected => "人工否决",
            CoverageStatus::Miss => "站内没有",
            CoverageStatus::WaitSource => "待找源",
            CoverageStatus::Failed => "失败",
            CoverageStatus::ReseedDraft => "转种草稿",
            CoverageStatus::Skipped => "已跳过",
            CoverageStatus::PendingOffers => "待走候选入口",
            CoverageStatus::CandidatePending => "候选待审",
            CoverageStatus::PendingReview => "等站点审核",
            CoverageStatus::ReviewRejected => "站点审核没过",
            CoverageStatus::GoneFromSite => "站上已找不到",
        }
    }

    /// 零请求跳过的终态/暂态（重跑不重复）。
    /// ReseedDraft 算终态：草稿已生成，人工确认前重复检索只是白花请求
    /// （确认动作会把状态改写成 Reseeded/Rejected）。
    /// OtherVersion 也算终态：站点已有同片其他版本是程序化结论，重查只会再次命中
    /// 同一个目标种；真出现同版本时由人工/其他站点的辅种臂覆盖，不再周期性入队。
    pub fn is_settled(&self) -> bool {
        matches!(
            self,
            CoverageStatus::Seeding
                | CoverageStatus::Assisted
                | CoverageStatus::Reseeded
                | CoverageStatus::Verifying
                | CoverageStatus::Rejected
                | CoverageStatus::ReseedDraft
                | CoverageStatus::OtherVersion
                | CoverageStatus::SameHashSkip
                | CoverageStatus::Skipped
                // 等站点候选入口：程序重试只会再被同一规则挡住，所以不入队；
                // 但它不是“完事”，`status` / `report` 会单列成待跟进。
                | CoverageStatus::PendingOffers
                // 候选已提交：候选通过前不能当正式发布，也不能重投；等回访看候选结论。
                | CoverageStatus::CandidatePending
                // 等站点审核 / 审核没过 / 站上已找不到：都在等站点侧或人来处理，
                // 程序再排一次只会重复上传；同样单列成待跟进，由回访（followup）收尾。
                | CoverageStatus::PendingReview
                | CoverageStatus::ReviewRejected
                | CoverageStatus::GoneFromSite
        )
    }

    /// 站点侧审核相关的四个状态：要回访详情页才能收尾。
    pub fn is_review_related(&self) -> bool {
        matches!(
            self,
            CoverageStatus::PendingReview
                | CoverageStatus::ReviewRejected
                | CoverageStatus::GoneFromSite
                // 候选也要回访：候选页还标“候选种子”就继续等，批准后同一条路挂回 qB。
                | CoverageStatus::CandidatePending
        )
    }
}

/// 内容条目里每个成员种子的记账
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentMeta {
    pub save_path: String,
    pub category: Option<String>,
    pub last_seen: i64,
    /// 该种子自己挂的 tracker host（小写；条目的 trackerHosts 是并集）
    pub tracker_hosts: Vec<String>,
    pub hash_v2: Option<String>,
    /// 进下载器的时间（老索引没有这条，缺省 0）
    #[serde(default)]
    pub added_on: i64,
}

/// 内容 × 站点 的一个格子
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCoverage {
    pub status: CoverageStatus,
    /// 结论时间（unix 秒）；miss 负缓存 TTL 也看它
    pub at: i64,
    /// 命中种子/新发种的详情页
    pub url: Option<String>,
    /// 给人看的备注（判定原因/失败原因）
    pub note: Option<String>,
    /// 校验中格子专属：上一轮推送暂停在下载器里那条种子的 hash（收尾 pass 的凭据）
    #[serde(default)]
    pub verify_hash: Option<String>,
    /// 上一次做种核验的时间（unix 秒）；没有这个字段的旧记录按 0 排，
    /// 让持续核验按最久没看过的顺序轮转，不会老是只查同一批。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seed_check: Option<i64>,
    /// 上一次审核回访的时间（unix 秒）。和做种核验分开记：`followup --all`
    /// 会同时看已发布和待审格子，共用一个时间会让做种核验误以为刚查过。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_review_check: Option<i64>,
    /// 退审后人工改种子并重交的时间（unix 秒）。
    /// 青蛙这类站会把历史退审横幅一直留在详情页，重交后不会立刻换成“待审”；
    /// 回访看到同一段旧文案时，不把 `pending_review` 打回 `review_rejected`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_fixed_at: Option<i64>,
    /// 重交时页面上那条旧退审文案的第一句（和 `Seen::Rejected` 同口径）。
    /// 存了它就能区分“旧横幅还没消失”和“站点又给了一条新退审原因”；
    /// 老记录没有这个字段时退回按时间宽限判断。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_fixed_reason: Option<String>,
}

impl SiteCoverage {
    /// 回访排序用的“上次看过”时间。审核相关的格子优先用 `last_review_check`；
    /// 旧记录只有 `last_seed_check`（修复前两个字段写的是同一个值）时退回它。
    /// 非审核状态不看 `last_seed_check`：那是做种核验的时间，不能当审核回访。
    /// `followup` 的选条排序和 `doctor` 的“下一批回访”都走这里，两边口径才不会分叉。
    pub fn review_check_time(&self) -> Option<i64> {
        self.last_review_check.or_else(|| {
            if self.status.is_review_related() {
                self.last_seed_check
            } else {
                None
            }
        })
    }
}

/// 源种定位结果（方案第五节）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRecord {
    pub site_id: String,
    pub detail_url: String,
    pub resolved_at: i64,
    /// 定位失败的负缓存时间（TTL 更长：源站新发种比目标站慢，没必要常回去问）
    pub miss_at: Option<i64>,
}

impl SourceRecord {
    /// 负缓存记录的哨兵站点名。老账本里 miss 记录的 `siteId` 是空串，
    /// 无法和「旧代码写坏的空 source」区分；空串一律当脏记录重查一次，
    /// 新写的 miss 用哨兵，仍按 TTL 生效。
    pub const MISS_SITE_ID: &'static str = "__miss__";

    /// 定位失败的负缓存记录：detail_url 留空，site_id 用哨兵标记
    pub fn miss(at: i64) -> Self {
        Self {
            site_id: Self::MISS_SITE_ID.to_string(),
            detail_url: String::new(),
            resolved_at: 0,
            miss_at: Some(at),
        }
    }

    /// 是否是本版本写下的、可信任的负缓存记录。
    /// 老记录 `siteId=""` 返回 false，调用方应重新检索，不再被陈旧 miss 钉住。
    pub fn is_clean_miss(&self) -> bool {
        self.miss_at.is_some() && self.site_id == Self::MISS_SITE_ID
    }

    /// 是否已定位到源种（负缓存记录不算）
    pub fn is_resolved(&self) -> bool {
        !self.detail_url.is_empty()
    }
}

/// 一段内容
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentEntry {
    pub name: String,
    pub total_size: i64,
    pub file_count: usize,
    /// 逐文件清单摘要（判同比对时现算，不存逐文件清单本身）
    pub manifest_digest: String,
    /// 成员种子：v1 hash → 记账
    pub torrents: BTreeMap<String, TorrentMeta>,
    /// 各成员种子的 tracker host 并集
    pub tracker_hosts: Vec<String>,
    pub first_seen: i64,
    /// 全部成员种子都从下载器消失的时间（保留 archiveDays 天再归档）
    pub gone_since: Option<i64>,
    /// 内容 × 站点 决策表
    pub coverage: BTreeMap<String, SiteCoverage>,
    pub source: Option<SourceRecord>,
    /// 源种带禁转标记 → 该内容永不进转种臂（辅种不算转载发布，不受影响）
    pub forbid_reseed: bool,
}

impl ContentEntry {
    /// 全部身份 hash（v1 ∪ v2）
    pub fn all_hashes(&self) -> Vec<String> {
        let mut v: Vec<String> = self.torrents.keys().cloned().collect();
        for m in self.torrents.values() {
            if let Some(h2) = &m.hash_v2 {
                v.push(h2.clone());
            }
        }
        v
    }

    /// 任取一条成员种子的记账（代表；检索用名字/路径就从它拿）
    pub fn pick_meta(&self) -> Option<(&String, &TorrentMeta)> {
        self.torrents.iter().next()
    }

    /// 成员种子里最晚进下载器的时间：辅种优先级「新入库优先」用
    pub fn newest_added(&self) -> i64 {
        self.torrents
            .values()
            .map(|m| m.added_on)
            .max()
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanDelta {
    pub new_contents: usize,
    /// 已有内容新并入的成员种子数（共享 v1/v2 hash 身份）
    pub merged: usize,
    pub removed_torrents: usize,
    pub purged_contents: usize,
    /// 跳过的未完成种子（文件不全，不该进索引）
    pub skipped_incomplete: usize,
    /// 索引内容是否真的变了。只是时间往前走不算；空跑扫描靠这个跳过 22 MiB 重写。
    pub changed: bool,
}

#[derive(Serialize, Deserialize)]
struct IndexFile {
    contents: BTreeMap<String, ContentEntry>,
}

/// 落盘用的借用视图：save 不为序列化把整个索引深拷贝一遍
#[derive(Serialize)]
struct IndexFileRef<'a> {
    contents: &'a BTreeMap<String, ContentEntry>,
}

pub struct ContentIndex {
    path: PathBuf,
    pub contents: BTreeMap<String, ContentEntry>,
    /// 读取或解析索引失败。此时内存里只能是空索引，save 必须拒绝；
    /// 即使坏文件已经成功留证，也不能在没有人工恢复的情况下覆盖主账本。
    load_error: Option<String>,
}

/// 把坏索引复制到唯一备份。`create_new` 同时负责避名和防覆盖，避免并发加载
/// 或历史上已有多份损坏证据时把旧备份冲掉。
fn backup_corrupt_index(path: &Path, text: &str) -> std::io::Result<PathBuf> {
    let mut suffix = 0usize;
    loop {
        let extension = if suffix == 0 {
            "json.corrupt".to_string()
        } else {
            format!("json.corrupt.{suffix}")
        };
        let backup = path.with_extension(extension);
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&backup)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix += 1;
                continue;
            }
            Err(error) => return Err(error),
        };
        if let Err(error) = std::io::Write::write_all(&mut file, text.as_bytes()) {
            drop(file);
            let _ = std::fs::remove_file(&backup);
            return Err(error);
        }
        return Ok(backup);
    }
}

impl ContentIndex {
    /// 纯内存索引（测试/报告计算用，不落盘）
    pub fn in_memory() -> Self {
        Self {
            path: PathBuf::new(),
            contents: BTreeMap::new(),
            load_error: None,
        }
    }

    pub fn load(path: &Path) -> Self {
        let (contents, load_error) = match std::fs::read_to_string(path) {
            // 没有文件 = 初次运行，正常给空索引
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (BTreeMap::new(), None),
            // 权限/磁盘错误不是“没有记录”；先空着，但 save 要拒绝覆盖
            Err(e) => (
                BTreeMap::new(),
                Some(format!("读取覆盖记录失败（{}）：{e}", path.display())),
            ),
            Ok(text) => match serde_json::from_str::<IndexFile>(&text) {
                Ok(f) => (f.contents, None),
                // 损坏（半截写入一类）：原文件留证并拒绝后续覆盖。备份成功只说明
                // 证据还在，不代表空索引可以接管主账本；「已辅/已转」记录要先人工恢复。
                Err(error) => {
                    let load_error = match backup_corrupt_index(path, &text) {
                        Ok(backup) => format!(
                            "覆盖记录解析失败（{error}），已备份到 {}；需人工恢复后再保存",
                            backup.display()
                        ),
                        Err(backup_error) => {
                            format!("覆盖记录解析失败（{error}），备份也失败：{backup_error}")
                        }
                    };
                    (BTreeMap::new(), Some(load_error))
                }
            },
        };
        Self {
            path: path.to_path_buf(),
            contents,
            load_error,
        }
    }

    /// 上一次 load 是否因为读取或解析失败没读到索引。
    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    /// 任何会读取下载器、请求站点或写账本的入口都必须先调用：
    /// 坏账本的内存视图只能是空索引，不能拿它继续做业务判断。
    pub fn ensure_loaded(&self) -> Result<()> {
        if let Some(err) = &self.load_error {
            anyhow::bail!("{err}；拒绝用空索引覆盖原文件，也拒绝继续扫描、发布或回访，请先人工恢复或修复读取问题");
        }
        Ok(())
    }

    /// 原子落盘（先写 tmp 再 rename）
    pub fn save(&self) -> Result<()> {
        self.ensure_loaded()?;
        if !self.path.as_os_str().is_empty() {
            let dir = self
                .path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            crate::lock::ensure_state_lock_owned(dir)?;
        }
        // 落盘用紧凑 JSON：字段名和值仍是明文，Python/手工工具照常用 json.loads 读；
        // 23.6 MB 的缩进格式去掉空白后约 15.4 MB，少占磁盘也少一次整份写盘。
        let body = serde_json::to_vec(&IndexFileRef {
            contents: &self.contents,
        })
        .context("索引序列化失败")?;
        // 统一走 lib::atomic_write（tmp + rename），与报告/配置/缓存同一套实现
        crate::atomic_write(&self.path, &body)
    }

    /// v1/v2 hash → contentKey 的映射（检索命中后反查内容用）
    pub fn hash_to_key(&self) -> HashMap<String, String> {
        let mut m = HashMap::new();
        for (key, e) in &self.contents {
            for h in e.all_hashes() {
                m.entry(h).or_insert_with(|| key.clone());
            }
        }
        m
    }

    pub fn digest_to_key(&self) -> HashMap<String, String> {
        self.contents
            .iter()
            .filter(|(_, e)| !e.manifest_digest.is_empty())
            .map(|(k, e)| (e.manifest_digest.clone(), k.clone()))
            .collect()
    }

    /// 同名内容在目标站已经有“站上已存在”的结论时，返回那个内容键和格子。
    /// 只认已做种、已辅种、已转种、发布后待确认、待审、候选待审、审核没过；
    /// 待人工核对、失败、草稿、站内没有都不算。
    /// “已做种但没有详情页 URL”仍然是站上已发布：qB 里挂着该站 tracker 就说明
    /// 这条种子来自该站，只是历史记录没存详情页。不能因为缺 URL 就再投一遍，
    /// 否则只会拿到 existed。详情页链接由 `pull` 回填。
    /// 用途：上传前先认领本地旧记录，避免同一内容换个内容键又投一遍。
    pub fn same_name_site_coverage(
        &self,
        content_key: &str,
        site: &str,
    ) -> Option<(&str, &SiteCoverage)> {
        let name = self.contents.get(content_key)?.name.trim();
        if name.is_empty() {
            return None;
        }
        self.contents
            .iter()
            .filter(|(key, _)| key.as_str() != content_key)
            .filter(|(_, entry)| entry.name.trim() == name)
            .filter_map(|(key, entry)| entry.coverage.get(site).map(|cell| (key.as_str(), cell)))
            .find(|(_, cell)| {
                matches!(
                    cell.status,
                    CoverageStatus::Seeding
                        | CoverageStatus::Assisted
                        | CoverageStatus::Reseeded
                        | CoverageStatus::Verifying
                        | CoverageStatus::PendingReview
                        | CoverageStatus::CandidatePending
                        | CoverageStatus::ReviewRejected
                )
            })
    }

    /// 只在成员元数据真的变了时返回 true。`last_seen` 是历史字段，当前没有读取点，
    /// 每天最多刷一次；每次扫描都刷会让 4 万条成员整份重写 22 MiB，白花磁盘和时间。
    fn refresh_member(meta: &mut TorrentMeta, t: &LocalTorrent, now: i64) -> bool {
        const TOUCH_INTERVAL_SECS: i64 = 86_400;
        let mut changed = false;
        if meta.save_path != t.save_path {
            meta.save_path = t.save_path.clone();
            changed = true;
        }
        if meta.category != t.category {
            meta.category = t.category.clone();
            changed = true;
        }
        if meta.tracker_hosts != t.tracker_hosts {
            meta.tracker_hosts = t.tracker_hosts.clone();
            changed = true;
        }
        if meta.hash_v2 != t.hash_v2 {
            meta.hash_v2 = t.hash_v2.clone();
            changed = true;
        }
        if meta.added_on != t.added_on {
            meta.added_on = t.added_on;
            changed = true;
        }
        if now.saturating_sub(meta.last_seen) >= TOUCH_INTERVAL_SECS {
            meta.last_seen = now;
            changed = true;
        }
        changed
    }

    /// 增量合并一次扫描。`files_of` 只对「新出现的 hash」或「还没算过摘要的条目」调用
    /// （qB 的 torrents/files 是逐种一次请求，增量只花在新种子上）。
    pub fn merge_scan(
        &mut self,
        torrents: &[LocalTorrent],
        mut files_of: impl FnMut(&LocalTorrent) -> Option<Vec<(String, i64)>>,
        now: i64,
        archive_days: i64,
    ) -> ScanDelta {
        let mut delta = ScanDelta::default();
        let mut current: HashSet<String> = HashSet::new();
        // 身份映射本地维护：扫内新建/并入的 hash 立刻可查，不用每条种子重建全表
        let mut h2k = self.hash_to_key();

        for t in torrents {
            let hashes = t.all_hashes();
            let mut target_key = hashes.iter().find_map(|h| h2k.get(h).cloned());
            if t.progress < 1.0 && target_key.is_none() {
                // 新种子文件不全，不进索引；已有 hash 身份仍要更新，避免重新校验被误判成消失。
                delta.skipped_incomplete += 1;
                continue;
            }
            current.insert(t.hash.clone());
            let mut created = false;
            let mut files = None;
            // 本轮内 files_of 已对该种子失败过就别再问（qB API 抖动时请求会翻倍）
            let mut files_failed = false;

            if target_key.is_none() {
                // hash 查不到就建新条目。文件清单只用于描述内容，不能证明 pieces 一致。
                match files_of(t) {
                    Some(fetched) => {
                        // 先用取到的清单算指纹，再把清单移进 files；避免刚赋值就
                        // 从 Option 里 unwrap，后续调整分支顺序时也不会变成 panic。
                        let fp = TorrentFingerprint::from_local_files(&fetched);
                        files = Some(fetched);
                        let digest = manifest_digest(&comparable_key(&fp));
                        let digest_key = format!("m:{digest}");
                        // 不同 hash 可能算出同一清单摘要；摘要是描述，不是身份，碰撞时保留分离。
                        // 只有完全空白的旧条目可复用，避免把新内容接到旧覆盖结论上。
                        let can_reuse_empty = self.contents.get(&digest_key).is_some_and(|entry| {
                            entry.torrents.is_empty()
                                && entry.coverage.is_empty()
                                && entry.source.is_none()
                        });
                        let key = if self.contents.contains_key(&digest_key) && !can_reuse_empty {
                            format!("h:{}", t.hash)
                        } else {
                            digest_key
                        };
                        if !can_reuse_empty {
                            self.contents
                                .insert(key.clone(), Self::new_entry(t, &fp, &digest, now));
                            delta.new_contents += 1;
                            delta.changed = true;
                            created = true;
                        }
                        target_key = Some(key);
                    }
                    None => {
                        // 拿不到文件清单（下载器 API 出问题）：退回 hash-only 条目，摘要下次扫描补
                        files_failed = true;
                        let key = format!("h:{}", t.hash);
                        let placeholder = TorrentFingerprint::new(String::new(), Vec::new());
                        self.contents
                            .insert(key.clone(), Self::new_entry(t, &placeholder, "", now));
                        delta.new_contents += 1;
                        created = true;
                        target_key = Some(key);
                    }
                }
            }
            let Some(key) = target_key else { continue };
            if files.is_none()
                && !files_failed
                && self
                    .contents
                    .get(&key)
                    .is_some_and(|entry| entry.manifest_digest.is_empty())
            {
                files = files_of(t);
                files_failed = files.is_none();
            }
            let already_member;
            {
                let Some(entry) = self.contents.get_mut(&key) else {
                    continue;
                };
                already_member = entry.torrents.contains_key(&t.hash);
                if entry.gone_since.is_some() {
                    entry.gone_since = None;
                    delta.changed = true;
                }
                if entry.name.is_empty() {
                    entry.name = t.name.clone();
                    delta.changed = true;
                }
                // 老条目还没有摘要（hash-only 建的）而这次拿到了文件清单 → 补上。
                if entry.manifest_digest.is_empty() && !files_failed {
                    if let Some(files) = &files {
                        let fp = TorrentFingerprint::from_local_files(files);
                        entry.manifest_digest = manifest_digest(&comparable_key(&fp));
                        entry.total_size = fp.total_size;
                        entry.file_count = fp.file_count();
                        delta.changed = true;
                    }
                }
                // 记账/更新（savePath、分类变化直接覆盖）；没有变化时保留旧值，
                // 避免空跑扫描把 4 万条成员的时间戳全刷新。
                if let Some(meta) = entry.torrents.get_mut(&t.hash) {
                    if Self::refresh_member(meta, t, now) {
                        delta.changed = true;
                    }
                } else {
                    entry.torrents.insert(
                        t.hash.clone(),
                        TorrentMeta {
                            save_path: t.save_path.clone(),
                            category: t.category.clone(),
                            last_seen: now,
                            tracker_hosts: t.tracker_hosts.clone(),
                            hash_v2: t.hash_v2.clone(),
                            added_on: t.added_on,
                        },
                    );
                    delta.changed = true;
                }
            }
            if !created && !already_member {
                delta.merged += 1;
            }
            for h in &hashes {
                h2k.insert(h.clone(), key.clone());
            }
        }

        // 种子消失：从条目里摘除；条目空了标 gone_since，过期归档
        for entry in self.contents.values_mut() {
            let vanished: Vec<String> = entry
                .torrents
                .keys()
                .filter(|h| !current.contains(*h))
                .cloned()
                .collect();
            if !vanished.is_empty() {
                delta.removed_torrents += vanished.len();
                delta.changed = true;
                for h in &vanished {
                    entry.torrents.remove(h);
                }
            }
            if entry.torrents.is_empty() && entry.gone_since.is_none() {
                entry.gone_since = Some(now);
                delta.changed = true;
            }
            // tracker host 并集重算
            let hosts: HashSet<String> = entry
                .torrents
                .values()
                .flat_map(|m| m.tracker_hosts.iter().cloned())
                .collect();
            let mut v: Vec<String> = hosts.into_iter().collect();
            v.sort();
            if entry.tracker_hosts != v {
                entry.tracker_hosts = v;
                delta.changed = true;
            }
        }
        let cutoff = now - archive_days * 86_400;
        let before_purge = self.contents.len();
        self.contents
            .retain(|_, e| e.gone_since.map(|g| g >= cutoff).unwrap_or(true));
        delta.purged_contents = before_purge - self.contents.len();
        if delta.purged_contents > 0 {
            delta.changed = true;
        }
        delta
    }

    fn new_entry(
        t: &LocalTorrent,
        fp: &TorrentFingerprint,
        digest: &str,
        now: i64,
    ) -> ContentEntry {
        ContentEntry {
            name: t.name.clone(),
            total_size: if fp.total_size > 0 {
                fp.total_size
            } else {
                t.total_size
            },
            file_count: fp.file_count(),
            manifest_digest: digest.to_string(),
            torrents: BTreeMap::new(),
            tracker_hosts: Vec::new(),
            first_seen: now,
            gone_since: None,
            coverage: BTreeMap::new(),
            source: None,
            forbid_reseed: false,
        }
    }
}

/// 合并已经由调用方证明同一内容（例如 pieces 一致）的两个条目。成员和站点结论都保留；
/// 普通冲突按证据等级和结论时间取舍，直接反证按业务时间参与胜负。
#[cfg(test)]
fn merge_content_entry(target: &mut ContentEntry, source: ContentEntry) {
    target.torrents.extend(source.torrents);
    for (site, incoming) in source.coverage {
        match target.coverage.get_mut(&site) {
            Some(current) if merge_prefers_incoming(current, &incoming) => *current = incoming,
            Some(_) => {}
            None => {
                target.coverage.insert(site, incoming);
            }
        }
    }
    if target.source.is_none()
        || (source
            .source
            .as_ref()
            .is_some_and(SourceRecord::is_resolved)
            && target
                .source
                .as_ref()
                .is_none_or(|current| !current.is_resolved()))
    {
        target.source = source.source;
    }
    target.forbid_reseed |= source.forbid_reseed;
    target.first_seen = target.first_seen.min(source.first_seen);
    if target.name.is_empty() {
        target.name = source.name;
    }
    target.gone_since = None;
}

#[cfg(test)]
fn merge_prefers_incoming(current: &SiteCoverage, incoming: &SiteCoverage) -> bool {
    let positive = |status| {
        matches!(
            status,
            CoverageStatus::Seeding
                | CoverageStatus::Assisted
                | CoverageStatus::Reseeded
                | CoverageStatus::Verifying
        )
    };
    let negative_cache =
        |status| matches!(status, CoverageStatus::Miss | CoverageStatus::WaitSource);
    let direct_counterevidence = |status| {
        matches!(
            status,
            CoverageStatus::GoneFromSite | CoverageStatus::ReviewRejected
        )
    };
    let evidence_rank = |status| match status {
        CoverageStatus::Assisted | CoverageStatus::Reseeded => 2,
        CoverageStatus::Seeding | CoverageStatus::Verifying => 1,
        _ => 0,
    };

    if positive(current.status) && negative_cache(incoming.status) {
        return false;
    }
    if negative_cache(current.status) && positive(incoming.status) {
        return true;
    }
    if direct_counterevidence(current.status) && negative_cache(incoming.status) {
        return false;
    }
    if negative_cache(current.status) && direct_counterevidence(incoming.status) {
        return true;
    }
    if direct_counterevidence(current.status) || direct_counterevidence(incoming.status) {
        return incoming.at > current.at;
    }
    match evidence_rank(incoming.status).cmp(&evidence_rank(current.status)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => incoming.at > current.at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn torrent(hash: &str, hash_v2: Option<&str>, size: i64, hosts: &[&str]) -> LocalTorrent {
        LocalTorrent::new(
            hash,
            hash_v2,
            &format!("Show.{hash}"),
            "/data/",
            None,
            vec![],
            size,
            1.0,
            hosts.iter().map(|h| h.to_string()).collect(),
            1000,
        )
    }

    fn files_of(
        files: Vec<(String, i64)>,
    ) -> impl FnMut(&LocalTorrent) -> Option<Vec<(String, i64)>> {
        move |_| Some(files.clone())
    }

    #[test]
    fn coverage_status_json_names_keep_review_and_seed_check_apart() {
        // 站点审核和本地做种确认是两条线，落盘名必须一眼能分开。
        assert_eq!(
            serde_json::to_string(&CoverageStatus::PendingReview).unwrap(),
            "\"published_awaiting_review\""
        );
        assert_eq!(
            serde_json::to_string(&CoverageStatus::Verifying).unwrap(),
            "\"published_checking_seed\""
        );
        assert_eq!(
            serde_json::to_string(&CoverageStatus::ReviewPending).unwrap(),
            "\"manual_check_pending\""
        );
        assert_eq!(
            serde_json::to_string(&CoverageStatus::ReviewRejected).unwrap(),
            "\"published_review_rejected\""
        );
        assert_eq!(
            serde_json::to_string(&CoverageStatus::CandidatePending).unwrap(),
            "\"candidate_pending\""
        );
        // 旧 coverage.json 里的名字继续能读，升级不用改历史账本。
        for (old, want) in [
            ("\"pending_review\"", CoverageStatus::PendingReview),
            ("\"verifying\"", CoverageStatus::Verifying),
            ("\"review_pending\"", CoverageStatus::ReviewPending),
            ("\"review_rejected\"", CoverageStatus::ReviewRejected),
        ] {
            assert_eq!(serde_json::from_str::<CoverageStatus>(old).unwrap(), want);
        }
    }

    #[test]
    fn other_version_is_terminal() {
        // 「目标站已有其他版本」是程序化结论：重复入队只会再命中同一个目标种
        assert!(CoverageStatus::OtherVersion.is_settled());
        assert!(!CoverageStatus::ReviewPending.is_settled());
        assert!(!CoverageStatus::Failed.is_settled());
        // 等站点候选入口：不入队重试，但也不算“完事”（`status` 单列待跟进）
        assert!(CoverageStatus::PendingOffers.is_settled());
        // 候选已提交：等的是站点候选审核，不是正式发布；不自动重发。
        assert!(CoverageStatus::CandidatePending.is_settled());
        assert!(CoverageStatus::CandidatePending.is_review_related());
        // 等站点审核 / 审核没过 / 站上已找不到：都不入队重发，由回访收尾
        for s in [
            CoverageStatus::PendingReview,
            CoverageStatus::ReviewRejected,
            CoverageStatus::GoneFromSite,
        ] {
            assert!(s.is_settled(), "{s:?} 应该是不入队重发的状态");
            assert!(s.is_review_related());
        }
        assert!(!CoverageStatus::PendingOffers.is_review_related());
        assert!(!CoverageStatus::Reseeded.is_review_related());
    }

    #[test]
    fn same_files_different_pieces_stay_apart_without_pieces_evidence() {
        let mut idx = ContentIndex {
            path: PathBuf::from("/dev/null"),
            contents: BTreeMap::new(),
            load_error: None,
        };
        // 清单相同只说明路径和大小相同；pieces 不同仍可能是不同压制，索引层没拿到 pieces 就不能合并。
        let files = vec![
            ("Pack/a.mkv".to_string(), 100),
            ("Pack/s/ch.srt".to_string(), 5),
        ];
        let d = idx.merge_scan(
            &[
                torrent("aaaa", None, 105, &["hdsky.me"]),
                torrent("bbbb", None, 105, &["pterclub.net"]),
            ],
            files_of(files),
            1000,
            30,
        );
        assert_eq!(d.new_contents, 2);
        assert_eq!(d.merged, 0);
        assert_eq!(idx.contents.len(), 2);
        assert!(idx.contents.values().all(|entry| entry.torrents.len() == 1));
        assert!(idx
            .contents
            .values()
            .all(|entry| !entry.manifest_digest.is_empty()));
        let hosts: HashSet<String> = idx
            .contents
            .values()
            .flat_map(|entry| entry.tracker_hosts.iter().cloned())
            .collect();
        assert_eq!(
            hosts,
            HashSet::from(["hdsky.me".into(), "pterclub.net".into()])
        );
    }

    #[test]
    fn v2_hash_union() {
        let mut idx = ContentIndex {
            path: PathBuf::from("/dev/null"),
            contents: BTreeMap::new(),
            load_error: None,
        };
        // 一条 v1/v2 混合、一条 v2 相同（qB 换了代表种子）→ 并查集合上
        let d = idx.merge_scan(
            &[
                torrent("aaaa", Some("v2hash"), 100, &[]),
                torrent("bbbb", Some("v2hash"), 100, &[]),
            ],
            files_of(vec![("Pack/a.mkv".to_string(), 100)]),
            1000,
            30,
        );
        assert_eq!(d.new_contents, 1);
        assert_eq!(d.merged, 1);
        assert_eq!(idx.contents.len(), 1);
        assert_eq!(idx.contents.values().next().unwrap().torrents.len(), 2);
    }

    #[test]
    fn different_content_stays_apart() {
        let mut idx = ContentIndex {
            path: PathBuf::from("/dev/null"),
            contents: BTreeMap::new(),
            load_error: None,
        };
        let d = idx.merge_scan(
            &[
                torrent("aaaa", None, 100, &[]),
                torrent("bbbb", None, 90, &[]),
            ],
            |t| {
                Some(vec![(
                    "Pack/a.mkv".to_string(),
                    if t.hash == "aaaa" { 100 } else { 90 },
                )])
            },
            1000,
            30,
        );
        assert_eq!(d.new_contents, 2);
        assert_eq!(idx.contents.len(), 2, "大小不同 → manifest 不同 → 两个内容");
    }

    #[test]
    fn rescan_is_incremental_and_handles_disappearance() {
        let mut idx = ContentIndex {
            path: PathBuf::from("/dev/null"),
            contents: BTreeMap::new(),
            load_error: None,
        };
        let files = vec![("Pack/a.mkv".to_string(), 100)];
        idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            files_of(files.clone()),
            1000,
            30,
        );
        // 重扫同一条：无新内容，不调文件清单（用计数器证明）
        let mut calls = 0;
        let d = idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            |_| {
                calls += 1;
                Some(files.clone())
            },
            2000,
            30,
        );
        assert_eq!(d.new_contents, 0);
        assert_eq!(d.merged, 0);
        assert!(!d.changed, "成员没变化时不能标记索引已变");
        assert_eq!(
            idx.contents.values().next().unwrap().torrents["aaaa"].last_seen,
            1000,
            "1000 秒内空跑不能刷新 last_seen"
        );
        assert_eq!(calls, 0, "已知 hash 不再调文件清单");
        // 种子消失：条目保留（gone_since），不立刻删
        let d = idx.merge_scan(&[], |_| None, 3000, 30);
        assert_eq!(d.removed_torrents, 1);
        assert!(d.changed);
        assert_eq!(idx.contents.len(), 1);
        assert_eq!(idx.contents.values().next().unwrap().gone_since, Some(3000));
        // 超过归档期（30 天）→ 清掉
        let d = idx.merge_scan(&[], |_| None, 3000 + 31 * 86_400, 30);
        assert_eq!(d.purged_contents, 1);
        assert!(d.changed);
        assert!(idx.contents.is_empty());
    }

    #[test]
    fn idle_scan_only_touches_last_seen_once_a_day() {
        let mut idx = ContentIndex::in_memory();
        let files = vec![("Pack/a.mkv".to_string(), 100)];
        let d = idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            files_of(files.clone()),
            1000,
            30,
        );
        assert!(d.changed);
        let d = idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            files_of(files.clone()),
            1000 + 86_399,
            30,
        );
        assert!(!d.changed, "不到一天不能因为时间戳重写索引");
        let d = idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            files_of(files),
            1000 + 86_400,
            30,
        );
        assert!(d.changed, "满一天刷新一次 last_seen");
        assert_eq!(
            idx.contents.values().next().unwrap().torrents["aaaa"].last_seen,
            1000 + 86_400
        );
    }

    #[test]
    fn member_metadata_change_marks_index_changed() {
        let mut idx = ContentIndex::in_memory();
        let files = vec![("Pack/a.mkv".to_string(), 100)];
        idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            files_of(files.clone()),
            1000,
            30,
        );
        let mut moved = torrent("aaaa", None, 100, &[]);
        moved.save_path = "/new/data/".to_string();
        let d = idx.merge_scan(&[moved], files_of(files), 1001, 30);
        assert!(d.changed, "savePath 变了必须落盘");
        assert_eq!(
            idx.contents.values().next().unwrap().torrents["aaaa"].save_path,
            "/new/data/"
        );
    }

    #[test]
    fn hash_only_entry_gets_digest_later() {
        let mut idx = ContentIndex {
            path: PathBuf::from("/dev/null"),
            contents: BTreeMap::new(),
            load_error: None,
        };
        // 第一轮拿不到文件清单：hash-only 条目
        idx.merge_scan(&[torrent("aaaa", None, 100, &[])], |_| None, 1000, 30);
        let (k, e) = idx.contents.iter().next().unwrap();
        assert!(k.starts_with("h:"));
        assert!(e.manifest_digest.is_empty());
        // 第二轮拿到了：补摘要（条目还是那个，不重建）
        idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            files_of(vec![("Pack/a.mkv".to_string(), 100)]),
            2000,
            30,
        );
        assert_eq!(idx.contents.len(), 1);
        let e = idx.contents.values().next().unwrap();
        assert!(!e.manifest_digest.is_empty());
        assert_eq!(e.file_count, 1);
        // 第三轮另一站种子进来：即使清单相同，没有 pieces 证据也必须另建内容。
        let d = idx.merge_scan(
            &[
                torrent("aaaa", None, 100, &[]),
                torrent("bbbb", None, 100, &[]),
            ],
            files_of(vec![("OtherPack/a.mkv".to_string(), 100)]),
            3000,
            30,
        );
        assert_eq!(d.new_contents, 1);
        assert_eq!(d.merged, 0);
        assert_eq!(idx.contents.len(), 2);
        assert_ne!(idx.hash_to_key()["aaaa"], idx.hash_to_key()["bbbb"]);
        assert!(idx.contents.values().all(|entry| entry.torrents.len() == 1));
    }

    #[test]
    fn same_scan_placeholder_digest_does_not_merge_unproven_pieces() {
        let mut idx = ContentIndex::in_memory();
        idx.merge_scan(
            &[torrent("aaaa", None, 100, &["hdsky.me"])],
            |_| None,
            1000,
            30,
        );
        idx.contents.get_mut("h:aaaa").unwrap().coverage.insert(
            "hdsky".to_string(),
            SiteCoverage {
                status: CoverageStatus::Assisted,
                at: 1000,
                url: Some("https://hdsky.me/details.php?id=1".into()),
                note: Some("占位条目已有的辅种结论".into()),
                verify_hash: Some("aaaa".into()),
                last_seed_check: Some(1000),
                last_review_check: None,
                review_fixed_at: None,
                review_fixed_reason: None,
            },
        );

        // 同一轮先给占位条目补摘要，再遇到根目录不同、清单相同的异 hash。
        let delta = idx.merge_scan(
            &[
                torrent("aaaa", None, 100, &["hdsky.me"]),
                torrent("bbbb", None, 100, &["pterclub.net"]),
            ],
            |t| {
                Some(vec![(
                    if t.hash == "aaaa" {
                        "Pack/a.mkv".to_string()
                    } else {
                        "OtherPack/a.mkv".to_string()
                    },
                    100,
                )])
            },
            2000,
            30,
        );

        assert_eq!(idx.contents.len(), 2, "没有 pieces 证据不能按清单合并");
        assert_eq!(delta.new_contents, 1, "只有异 hash 的 bbbb 算新内容");
        assert_eq!(delta.merged, 0);
        assert_eq!(idx.contents["h:aaaa"].torrents.len(), 1);
        assert_eq!(
            idx.contents["h:aaaa"].coverage["hdsky"].status,
            CoverageStatus::Assisted
        );
        assert_eq!(
            idx.contents["h:aaaa"].coverage["hdsky"]
                .verify_hash
                .as_deref(),
            Some("aaaa")
        );
        assert!(idx.contents["h:aaaa"]
            .tracker_hosts
            .contains(&"hdsky.me".to_string()));
        let other = idx
            .contents
            .values()
            .find(|entry| entry.torrents.contains_key("bbbb"))
            .unwrap();
        assert_eq!(other.torrents.len(), 1);
        assert!(other.tracker_hosts.contains(&"pterclub.net".to_string()));
        assert!(!other.manifest_digest.is_empty());
    }

    #[test]
    fn placeholder_with_existing_digest_keeps_unproven_pieces_separate() {
        let mut idx = ContentIndex::in_memory();
        let files = vec![("Pack/a.mkv".to_string(), 100)];
        idx.merge_scan(
            &[torrent("cccc", None, 100, &["pterclub.net"])],
            files_of(files.clone()),
            1000,
            30,
        );
        idx.merge_scan(
            &[torrent("aaaa", None, 100, &["hdsky.me"])],
            |_| None,
            1000,
            30,
        );
        idx.contents.get_mut("h:aaaa").unwrap().coverage.insert(
            "hdsky".to_string(),
            SiteCoverage {
                status: CoverageStatus::Assisted,
                at: 1000,
                url: Some("https://hdsky.me/details.php?id=1".into()),
                note: Some("占位条目的结论".into()),
                verify_hash: Some("aaaa".into()),
                last_seed_check: None,
                last_review_check: None,
                review_fixed_at: None,
                review_fixed_reason: None,
            },
        );

        let delta = idx.merge_scan(
            &[
                torrent("aaaa", None, 100, &["hdsky.me"]),
                torrent("bbbb", None, 100, &[]),
                torrent("cccc", None, 100, &["pterclub.net"]),
            ],
            files_of(files),
            2000,
            30,
        );

        assert_eq!(
            idx.contents.len(),
            3,
            "三个异 hash 即使清单相同也各自保留：{:?}",
            idx.contents.keys().collect::<Vec<_>>()
        );
        assert_eq!(delta.new_contents, 1, "只有 bbbb 是新内容");
        assert_eq!(
            delta.merged, 1,
            "重新出现的 cccc 复用空白条目并计为成员恢复"
        );
        assert!(idx.contents.values().all(|entry| entry.torrents.len() == 1));
        assert_eq!(
            idx.contents["h:aaaa"].coverage["hdsky"].status,
            CoverageStatus::Assisted
        );
        assert_eq!(
            idx.contents["h:aaaa"].coverage["hdsky"]
                .verify_hash
                .as_deref(),
            Some("aaaa")
        );
        assert_ne!(idx.hash_to_key()["aaaa"], idx.hash_to_key()["cccc"]);
        assert_ne!(idx.hash_to_key()["bbbb"], idx.hash_to_key()["cccc"]);
    }

    fn coverage(status: CoverageStatus, at: i64) -> SiteCoverage {
        SiteCoverage {
            status,
            at,
            url: Some(format!("https://example.test/details.php?id={at}")),
            note: Some(format!("{status:?}@{at}")),
            verify_hash: Some(format!("hash-{at}")),
            last_seed_check: Some(at),
            last_review_check: None,
            review_fixed_at: None,
            review_fixed_reason: None,
        }
    }

    fn merge_statuses(
        current_status: CoverageStatus,
        current_at: i64,
        incoming_status: CoverageStatus,
        incoming_at: i64,
    ) -> SiteCoverage {
        let torrent = torrent("aaaa", None, 100, &[]);
        let fingerprint = TorrentFingerprint::new("Pack".into(), vec![("a.mkv".into(), 100)]);
        let mut target = ContentIndex::new_entry(&torrent, &fingerprint, "digest", 0);
        let mut source = ContentIndex::new_entry(&torrent, &fingerprint, "digest", 0);
        target
            .coverage
            .insert("site".into(), coverage(current_status, current_at));
        source
            .coverage
            .insert("site".into(), coverage(incoming_status, incoming_at));
        merge_content_entry(&mut target, source);
        target.coverage.remove("site").unwrap()
    }

    #[test]
    fn review_check_time_falls_back_to_seed_check_only_for_review_statuses() {
        // 旧记录只有 last_seed_check（修复前两字段同值）：审核相关状态要认它，
        // 否则 doctor 会把刚回访过的格子又列成“还没回访”，followup 也排到队尾。
        let waiting = coverage(CoverageStatus::PendingReview, 1000);
        assert_eq!(waiting.review_check_time(), Some(1000));
        let candidate = coverage(CoverageStatus::CandidatePending, 2000);
        assert_eq!(candidate.review_check_time(), Some(2000));
        // 做种核验的时间不能当审核回访：已转种的格子没回访过就是 None。
        let seeded = coverage(CoverageStatus::Reseeded, 3000);
        assert_eq!(seeded.review_check_time(), None);
        // 新字段有值时以它为准，不被更旧的 last_seed_check 顶掉。
        let mut both = coverage(CoverageStatus::PendingReview, 1000);
        both.last_review_check = Some(4000);
        assert_eq!(both.review_check_time(), Some(4000));
    }

    #[test]
    fn legacy_empty_miss_is_not_trusted_negative_cache() {
        let fresh = SourceRecord::miss(200);
        assert!(fresh.is_clean_miss());
        assert_eq!(fresh.site_id, SourceRecord::MISS_SITE_ID);

        let legacy: SourceRecord =
            serde_json::from_str(r#"{"siteId":"","detailUrl":"","resolvedAt":0,"missAt":200}"#)
                .unwrap();
        assert!(
            !legacy.is_clean_miss(),
            "老账本空 siteId 的 miss 必须重查，不能继续当负缓存"
        );
        assert!(!legacy.is_resolved());
    }

    #[test]
    fn merge_source_resolved_beats_miss_regardless_of_direction() {
        let torrent = torrent("aaaa", None, 100, &[]);
        let fingerprint = TorrentFingerprint::new("Pack".into(), vec![("a.mkv".into(), 100)]);
        let resolved = SourceRecord {
            site_id: "source".into(),
            detail_url: "https://source.example/details.php?id=1".into(),
            resolved_at: 100,
            miss_at: None,
        };
        let miss = SourceRecord::miss(200);

        for (target_source, incoming_source) in [
            (Some(miss.clone()), Some(resolved.clone())),
            (Some(resolved.clone()), Some(miss.clone())),
        ] {
            let mut target = ContentIndex::new_entry(&torrent, &fingerprint, "digest", 0);
            let mut source = ContentIndex::new_entry(&torrent, &fingerprint, "digest", 0);
            target.source = target_source;
            source.source = incoming_source;
            merge_content_entry(&mut target, source);
            let merged = target.source.as_ref().unwrap();
            assert!(merged.is_resolved(), "resolved 必须优先于 miss：{merged:?}");
            assert_eq!(merged.detail_url, resolved.detail_url);
        }
    }

    #[test]
    fn merge_positive_evidence_is_not_overwritten_by_later_negative_cache() {
        for positive in [
            CoverageStatus::Seeding,
            CoverageStatus::Assisted,
            CoverageStatus::Reseeded,
            CoverageStatus::Verifying,
        ] {
            for negative in [CoverageStatus::Miss, CoverageStatus::WaitSource] {
                let merged = merge_statuses(positive, 100, negative, 200);
                assert_eq!(merged.status, positive, "{positive:?} vs {negative:?}");
                assert_eq!(merged.at, 100, "保留原证据时间");
                assert_eq!(merged.verify_hash.as_deref(), Some("hash-100"));
                assert_eq!(
                    merged.url.as_deref(),
                    Some("https://example.test/details.php?id=100")
                );

                let reversed = merge_statuses(negative, 200, positive, 100);
                assert_eq!(reversed.status, positive, "合并方向不能改变证据优先级");
            }
        }
    }

    #[test]
    fn merge_confirmed_evidence_beats_newer_provisional_evidence() {
        for confirmed in [CoverageStatus::Assisted, CoverageStatus::Reseeded] {
            for provisional in [CoverageStatus::Verifying, CoverageStatus::Seeding] {
                let merged = merge_statuses(confirmed, 100, provisional, 200);
                assert_eq!(merged.status, confirmed, "{confirmed:?} vs {provisional:?}");
                assert_eq!(merged.at, 100, "强证据不能被较新暂态覆盖");
                assert_eq!(merged.verify_hash.as_deref(), Some("hash-100"));

                let reversed = merge_statuses(provisional, 200, confirmed, 100);
                assert_eq!(reversed.status, confirmed, "合并方向不能改变证据等级");
            }
        }
        assert_eq!(
            merge_statuses(CoverageStatus::Assisted, 100, CoverageStatus::Reseeded, 200).status,
            CoverageStatus::Reseeded,
            "同一强证据等级再按时间取新"
        );
        assert_eq!(
            merge_statuses(CoverageStatus::Verifying, 100, CoverageStatus::Seeding, 200).status,
            CoverageStatus::Seeding,
            "同一暂态等级再按时间取新"
        );
    }

    #[test]
    fn merge_direct_site_counterevidence_follows_business_time_rules() {
        assert_eq!(
            merge_statuses(
                CoverageStatus::Assisted,
                100,
                CoverageStatus::GoneFromSite,
                200
            )
            .status,
            CoverageStatus::GoneFromSite,
            "较晚的站上已找不到是直接反证"
        );
        assert_eq!(
            merge_statuses(
                CoverageStatus::Reseeded,
                100,
                CoverageStatus::ReviewRejected,
                200
            )
            .status,
            CoverageStatus::ReviewRejected,
            "较晚的审核不通过是直接反证"
        );
        assert_eq!(
            merge_statuses(
                CoverageStatus::GoneFromSite,
                200,
                CoverageStatus::Assisted,
                300
            )
            .status,
            CoverageStatus::Assisted,
            "删除后重新发布成功，较新的正面证据可恢复"
        );
        assert_eq!(
            merge_statuses(CoverageStatus::GoneFromSite, 200, CoverageStatus::Miss, 300).status,
            CoverageStatus::GoneFromSite,
            "弱负缓存不能覆盖直接反证"
        );
        assert_eq!(
            merge_statuses(
                CoverageStatus::ReviewRejected,
                200,
                CoverageStatus::WaitSource,
                300
            )
            .status,
            CoverageStatus::ReviewRejected,
            "待找源不能覆盖审核反证"
        );
    }

    #[test]
    fn incomplete_torrents_skipped() {
        let mut idx = ContentIndex {
            path: PathBuf::from("/dev/null"),
            contents: BTreeMap::new(),
            load_error: None,
        };
        let mut t = torrent("aaaa", None, 100, &[]);
        t.progress = 0.5;
        let d = idx.merge_scan(&[t], files_of(vec![]), 1000, 30);
        assert_eq!(d.skipped_incomplete, 1);
        assert!(idx.contents.is_empty());
    }

    #[test]
    fn incomplete_existing_member_is_current_and_not_archived() {
        let mut idx = ContentIndex::in_memory();
        let files = vec![("Pack/a.mkv".to_string(), 100)];
        idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            files_of(files),
            1000,
            30,
        );
        let mut checking = torrent("aaaa", None, 100, &[]);
        checking.progress = 0.5;
        let delta = idx.merge_scan(&[checking], |_| None, 2000, 30);

        assert_eq!(delta.skipped_incomplete, 0, "已有成员不算新的未完成种子");
        assert_eq!(delta.removed_torrents, 0, "重新校验不能把成员摘掉");
        assert!(!delta.changed, "成员还在、元数据没变，不用重写索引");
        let entry = idx.contents.values().next().unwrap();
        assert!(entry.torrents.contains_key("aaaa"));
        assert_eq!(entry.gone_since, None);
        assert_eq!(entry.torrents["aaaa"].last_seen, 1000);
    }

    #[test]
    fn unreadable_index_is_not_overwritten_by_empty_save() {
        let dir = std::env::temp_dir().join(format!("bsend-idx-unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 用目录冒充索引文件：读会报“拒绝访问/是目录”，但不是 NotFound。
        let path = dir.join("coverage.json");
        std::fs::create_dir_all(&path).unwrap();

        let idx = ContentIndex::load(&path);
        assert!(idx.contents.is_empty());
        assert!(
            idx.load_error()
                .is_some_and(|e| e.contains("读取覆盖记录失败")),
            "读失败要留下错误，不能当成初次运行：{:?}",
            idx.load_error()
        );
        let err = idx.save().unwrap_err().to_string();
        assert!(
            err.contains("拒绝用空索引覆盖"),
            "读失败后 save 必须拒绝：{err}"
        );
        assert!(path.is_dir(), "原路径不能被空索引替换成文件");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persistence_roundtrip() {
        let dir = std::env::temp_dir().join(format!("bsend-idx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("coverage.json");
        let _ = std::fs::remove_file(&path);
        {
            let mut idx = ContentIndex::load(&path);
            idx.merge_scan(
                &[torrent("aaaa", None, 100, &["hdsky.me"])],
                files_of(vec![("Pack/a.mkv".to_string(), 100)]),
                1000,
                30,
            );
            let e = idx.contents.values_mut().next().unwrap();
            e.coverage.insert(
                "hdsky".to_string(),
                SiteCoverage {
                    status: CoverageStatus::Assisted,
                    at: 1234,
                    url: Some("https://hdsky.me/details.php?id=1".to_string()),
                    note: Some("info hash 一致".to_string()),
                    verify_hash: None,
                    last_seed_check: None,
                    last_review_check: None,
                    review_fixed_at: None,
                    review_fixed_reason: None,
                },
            );
            idx.save().unwrap();
        }
        let idx2 = ContentIndex::load(&path);
        assert_eq!(idx2.contents.len(), 1);
        let e = idx2.contents.values().next().unwrap();
        assert_eq!(e.coverage["hdsky"].status, CoverageStatus::Assisted);
        assert_eq!(e.tracker_hosts, vec!["hdsky.me"]);
        // 落盘是紧凑明文 JSON 且字段名是驼峰（方案文档的格式，人也要能直接看）
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"assisted\""),
            "text head: {}",
            &text[..text.len().min(200)]
        );
        assert!(text.contains("\"manifestDigest\""));
        assert!(
            !text.contains('\n'),
            "紧凑 JSON 不应带缩进换行，避免整份写盘多出无用空白"
        );
        // 坏文件容错（不炸，给空索引；复制成 .corrupt 留证，主文件仍留在原处等人工恢复）
        std::fs::write(&path, b"not json").unwrap();
        let corrupt = ContentIndex::load(&path);
        assert!(corrupt.contents.is_empty());
        assert!(corrupt.load_error().is_some());
        let backup = dir.join("coverage.json.corrupt");
        assert_eq!(
            std::fs::read_to_string(&backup).unwrap(),
            "not json",
            "坏文件要留备份"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&backup);
    }

    #[test]
    fn corrupt_index_with_backup_is_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("bsend-idx-corrupt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("coverage.json");
        std::fs::write(&path, b"not json").unwrap();

        let idx = ContentIndex::load(&path);
        assert!(idx.contents.is_empty());
        assert!(
            idx.load_error()
                .is_some_and(|e| e.contains("解析失败") && e.contains("已备份")),
            "备份成功也要留下错误：{:?}",
            idx.load_error()
        );
        let err = idx.save().unwrap_err().to_string();
        assert!(
            err.contains("拒绝用空索引覆盖"),
            "坏文件即使备份成功也不能覆盖：{err}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
        assert_eq!(
            std::fs::read_to_string(dir.join("coverage.json.corrupt")).unwrap(),
            "not json"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_index_backup_conflict_keeps_existing_and_creates_unique_copy() {
        let dir =
            std::env::temp_dir().join(format!("bsend-idx-corrupt-conflict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("coverage.json");
        let first_backup = dir.join("coverage.json.corrupt");
        std::fs::write(&path, b"new corrupt evidence").unwrap();
        std::fs::write(&first_backup, b"older corrupt evidence").unwrap();

        let idx = ContentIndex::load(&path);
        assert_eq!(
            std::fs::read_to_string(&first_backup).unwrap(),
            "older corrupt evidence",
            "已有唯一备份不能被覆盖"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("coverage.json.corrupt.1")).unwrap(),
            "new corrupt evidence"
        );
        assert!(idx
            .load_error()
            .is_some_and(|e| e.contains("json.corrupt.1")));
        assert!(idx.save().is_err(), "唯一备份成功后仍必须拒绝覆盖主账本");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_name_site_coverage_claims_existing_seed_and_ignores_other_names() {
        let mut idx = ContentIndex::in_memory();
        let t = torrent("aaaa", None, 100, &["pthome.net"]);
        let fp = TorrentFingerprint::new("Same.Release".into(), vec![("a.mkv".into(), 100)]);
        let mut current = ContentIndex::new_entry(&t, &fp, "d1", 0);
        current.name = "Same.Release".into();
        let mut old = ContentIndex::new_entry(&t, &fp, "d2", 0);
        old.name = "Same.Release".into();
        old.coverage.insert(
            "pthome".to_string(),
            SiteCoverage {
                status: CoverageStatus::Seeding,
                at: 1000,
                url: Some("https://www.pthome.net/details.php?id=1".into()),
                note: Some("本地旧种已在站上做种".into()),
                verify_hash: None,
                last_seed_check: None,
                last_review_check: None,
                review_fixed_at: None,
                review_fixed_reason: None,
            },
        );
        idx.contents.insert("h:aaaa".into(), current);
        idx.contents.insert("m:old".into(), old);

        let (key, cell) = idx
            .same_name_site_coverage("h:aaaa", "pthome")
            .expect("同名且 pthome 已做种，应命中旧内容");
        assert_eq!(key, "m:old");
        assert_eq!(
            cell.url.as_deref(),
            Some("https://www.pthome.net/details.php?id=1")
        );
        assert!(idx.same_name_site_coverage("h:aaaa", "ptfans").is_none());

        // 只有 tracker 痕迹、没有详情页 URL 的“已做种”仍然算站上已发布：
        // qB 里挂着该站 tracker 就说明种子来自该站。缺 URL 不能成为重投的理由，
        // 详情页链接由 pull 回填。
        idx.contents
            .get_mut("m:old")
            .unwrap()
            .coverage
            .get_mut("pthome")
            .unwrap()
            .url = None;
        let (key, cell) = idx
            .same_name_site_coverage("h:aaaa", "pthome")
            .expect("没有详情页 URL 也要认领旧种");
        assert_eq!(key, "m:old");
        assert!(cell.url.is_none());
        idx.contents
            .get_mut("m:old")
            .unwrap()
            .coverage
            .get_mut("pthome")
            .unwrap()
            .url = Some("https://www.pthome.net/details.php?id=1".into());

        // 人工待核对不是“站上已经有”，不能拿来阻止上传。
        idx.contents
            .get_mut("m:old")
            .unwrap()
            .coverage
            .get_mut("pthome")
            .unwrap()
            .status = CoverageStatus::ReviewPending;
        assert!(idx.same_name_site_coverage("h:aaaa", "pthome").is_none());
        idx.contents
            .get_mut("m:old")
            .unwrap()
            .coverage
            .get_mut("pthome")
            .unwrap()
            .status = CoverageStatus::Seeding;

        // 名称不同不能认领，避免同名不同版本互相覆盖。
        idx.contents.get_mut("m:old").unwrap().name = "Other.Release".into();
        assert!(idx.same_name_site_coverage("h:aaaa", "pthome").is_none());

        // 当前内容键自己不算“另一条旧种”。
        idx.contents.get_mut("m:old").unwrap().name = "Same.Release".into();
        idx.contents.remove("m:old");
        assert!(idx.same_name_site_coverage("h:aaaa", "pthome").is_none());
    }

    #[test]
    fn files_of_failure_is_called_once_per_torrent() {
        let mut idx = ContentIndex {
            path: PathBuf::from("/dev/null"),
            contents: BTreeMap::new(),
            load_error: None,
        };
        // 下载器 API 出问题（拿不到文件清单）：同一次扫描里对同一条种子只许问一次
        let mut calls = 0;
        idx.merge_scan(
            &[torrent("aaaa", None, 100, &[])],
            |_| {
                calls += 1;
                None
            },
            1000,
            30,
        );
        assert_eq!(calls, 1, "hash-only 失败路径不该二次调 files_of");
        assert!(idx.contents.contains_key("h:aaaa"));
    }
}
