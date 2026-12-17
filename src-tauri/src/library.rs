use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, HashMap, HashSet};
#[cfg(debug_assertions)]
use std::env;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub id: String,
    pub author_id: String,
    pub author_name: String,
    pub title: String,
    pub caption: String,
    pub date: String,
    pub time: String,
    pub kind: String,
    pub ext: String,
    pub rel: String,
    pub cover_rel: String,
    pub files: Vec<FileInfo>,
    pub file_count: usize,
    pub size: u64,
    pub shelves: Vec<String>,
    pub category: Option<String>,
    pub pinned: bool,
    pub added: Option<f64>,
    /// 作品级置顶时间戳（毫秒）；0/缺失 = 未置顶。写在作品自己的 work.json 的 pinnedAt。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<f64>,
    /// 已永久移除视频音轨，写在 work.json 的 audioRemoved。
    pub audio_removed: bool,
    /// 图文作品目录内的背景音（file/title/kind）。
    #[serde(default)]
    pub audio: Vec<serde_json::Value>,
    #[serde(default)]
    pub audio_count: usize,
    pub in_own_dir: bool,
    pub has_meta: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub id: String,
    pub name: String,
    pub count: usize,
    pub cover_rel: String,
    pub latest_date: String,
    pub pinned: bool,
    pub group: Option<String>,
    /// 来自作品库 `data.json` 的 `profiles[authorId]`；缺失时整个字段不序列化（向后兼容）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub douyin_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub douyin_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub works: usize,
    pub authors: usize,
    pub singles: usize,
    pub multi_authors: usize,
    pub shelves: usize,
    pub total_bytes: u64,
    pub latest_date: String,
    pub by_kind: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub root: String,
    pub media_dir: String,
    pub works: Vec<Work>,
    pub authors: Vec<Author>,
    pub shelves: Vec<Shelf>,
    pub pins: Vec<String>,
    pub stats: Stats,
    pub generated_at: u64,
    pub error: Option<String>,
}

impl Library {
    pub fn empty(error: Option<String>) -> Self {
        Self {
            root: String::new(),
            media_dir: String::new(),
            works: Vec::new(),
            authors: Vec::new(),
            shelves: Vec::new(),
            pins: Vec::new(),
            stats: Stats::default(),
            generated_at: now_ms(),
            error,
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 校验一个作品库根目录：目录必须存在，并且有 `server/` 或媒体目录。
/// `server/data.json` 缺失是允许的（视为空库：无板块 / 无归属 / 无作者资料）；
/// 媒体目录由 `server/config.json` 的 `mediaDir` 决定（默认 `media/`）。
pub fn validate_root(root: &Path) -> Result<(), String> {
    if !root.exists() {
        return Err(format!("目录不存在：{}", root.display()));
    }
    if !root.is_dir() {
        return Err(format!("不是目录：{}", root.display()));
    }
    let media = crate::writes::media_root(root);
    if !media.is_dir() && !root.join("server").is_dir() {
        return Err(format!(
            "该目录里找不到 server/ 或媒体目录（{}）",
            media.display()
        ));
    }
    Ok(())
}

#[cfg(debug_assertions)]
fn looks_like_root(dir: &Path) -> bool {
    dir.join("server").join("data.json").is_file() || dir.join("media").is_dir()
}

/// 允许用户直接选择作品库里的 media 目录：统一提升到它的上级库根目录。
/// 这样复制整份 media 到项目目录后，不必再手动切到上一级。
pub fn normalize_root(path: &Path) -> PathBuf {
    let is_media = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("media"))
        .unwrap_or(false);
    if is_media {
        if let Some(parent) = path.parent() {
            if parent.join("media").is_dir() || parent.join("server").is_dir() {
                return parent.to_path_buf();
            }
        }
    }
    path.to_path_buf()
}

/// 仅做“向上搜索”（不再读环境变量），供 [`resolve_root`] 兜底。
#[cfg(debug_assertions)]
fn search_root() -> Option<PathBuf> {
    let mut seeds: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        seeds.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(p) = exe.parent() {
            seeds.push(p.to_path_buf());
        }
    }
    #[cfg(debug_assertions)]
    seeds.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    for seed in seeds {
        let mut cur = Some(seed.as_path());
        for _ in 0..8 {
            let Some(dir) = cur else { break };
            if looks_like_root(dir) {
                return Some(dir.to_path_buf());
            }
            cur = dir.parent();
        }
    }
    None
}

/// 正式版：作品库固定在程序目录，首次运行自动创建 media/ 与 identities/。
/// 这样安装包 / 绿色版目录本身就是完整作品库，不再从源码树或其他位置索引。
#[cfg(not(debug_assertions))]
fn app_root() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法定位程序路径：{e}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| "无法定位程序所在目录".to_string())?;
    Ok(dir.to_path_buf())
}

/// 确保程序目录下存在作品库骨架。
#[cfg(not(debug_assertions))]
pub fn ensure_library_dirs(root: &Path) -> Result<(), String> {
    for name in ["media", "identities"] {
        std::fs::create_dir_all(root.join(name))
            .map_err(|e| format!("无法在程序目录创建 {name}/：{e}"))?;
    }
    Ok(())
}

/// 启动解析：
/// - 正式版：固定使用程序目录（exe 同级），并创建 media/ 与 identities/；
/// - 开发版：settings → LUMEN_LIBRARY_ROOT → 向上搜索，方便调试。
pub fn resolve_root() -> Result<PathBuf, String> {
    #[cfg(not(debug_assertions))]
    {
        let root = app_root()?;
        ensure_library_dirs(&root)?;
        let want = root.to_string_lossy().to_string();
        let config = crate::config_dir();
        let mut sv = crate::settings::load(&config);
        if sv.library_root.as_deref() != Some(want.as_str()) {
            sv.library_root = Some(want);
            let _ = crate::settings::save(&config, &sv);
        }
        return Ok(root);
    }

    #[cfg(debug_assertions)]
    {
        // 1) 应用内设置（用户显式选择，优先级最高）。
        let settings = crate::settings::load(&crate::config_dir());
        if let Some(root) = settings
            .library_root
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let p = normalize_root(&PathBuf::from(root));
            match validate_root(&p) {
                Ok(()) => return Ok(p),
                Err(e) => eprintln!("[lumen] settings.libraryRoot 无效（{e}），继续尝试环境变量 / 搜索"),
            }
        }

        // 2) 环境变量。
        if let Ok(v) = env::var("LUMEN_LIBRARY_ROOT") {
            if !v.trim().is_empty() {
                let p = normalize_root(&PathBuf::from(&v));
                if validate_root(&p).is_ok() {
                    return Ok(p);
                }
                eprintln!(
                    "[lumen] LUMEN_LIBRARY_ROOT 无效：{}（目录不存在或没有 server/、媒体目录）",
                    p.display()
                );
            }
        }

        // 3) 向上搜索。
        if let Some(p) = search_root() {
            return Ok(p);
        }

        Err(
            "未找到数据目录：请在偏好设置中选择作品库目录，或设置 LUMEN_LIBRARY_ROOT 指向包含 server/ 或 media/ 的项目根目录"
                .into(),
        )
    }
}

#[derive(Deserialize)]
struct Snapshot {
    dir: String,
    plan: Plan,
}

#[derive(Deserialize)]
struct Plan {
    authors: Vec<SnapAuthor>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapAuthor {
    name: String,
    works: Vec<SnapWork>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapWork {
    #[serde(default)]
    core: String,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    files: Vec<SnapFile>,
    #[serde(default)]
    file_count: usize,
    #[serde(default)]
    shelves: Vec<String>,
    #[serde(default)]
    has_meta: bool,
    #[serde(default)]
    meta: Option<Meta>,
    #[serde(default)]
    parsed: Option<Parsed>,
    #[serde(default)]
    in_own_dir: bool,
}

#[derive(Deserialize)]
struct SnapFile {
    name: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Meta {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    caption: String,
    #[serde(default)]
    date: String,
    #[serde(default)]
    time: String,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    pinned_at: Option<f64>,
    #[serde(rename = "audioRemoved", default)]
    audio_removed: bool,
    #[serde(rename = "addedAt", default)]
    added_at: Option<f64>,
    #[serde(default)]
    shelves: Vec<ShelfRef>,
    #[serde(default)]
    module: Option<Module>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum ShelfRef {
    Id(String),
    Obj { id: Option<String> },
}

impl ShelfRef {
    fn key(&self) -> Option<String> {
        match self {
            ShelfRef::Id(s) if !s.is_empty() => Some(s.clone()),
            ShelfRef::Obj { id: Some(s) } if !s.is_empty() => Some(s.clone()),
            _ => None,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Module {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    shelves: Vec<ShelfRef>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Parsed {
    #[serde(default)]
    date: String,
    #[serde(default)]
    time: String,
    #[serde(default)]
    type_tag: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    caption: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Registry {
    #[serde(default)]
    bindings: HashMap<String, Binding>,
    #[serde(default)]
    shelves: Vec<ShelfRec>,
    #[serde(default)]
    pins: Vec<String>,
    #[serde(default)]
    author_group_of: HashMap<String, String>,
    #[serde(default)]
    author_groups: Vec<GroupRec>,
    /// 作者资料：`profiles[authorId] = { douyinId, douyinUrl, note }`。
    /// 用 `Value` 承接，单个字段类型异常时只丢弃该字段，不影响其他解析。
    #[serde(default)]
    profiles: HashMap<String, serde_json::Value>,
}

/// 从作者资料对象里取字符串字段；缺失 / 非字符串 / 空串都返回 None。
fn profile_str(profile: &serde_json::Value, key: &str) -> Option<String> {
    profile
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Binding {
    #[serde(default)]
    category_id: Option<String>,
    #[serde(default)]
    shelves: Vec<String>,
    #[serde(default)]
    added: HashMap<String, f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ShelfRec {
    id: String,
    name: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    color: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GroupRec {
    id: String,
    name: String,
}

fn clean_rel(s: &str) -> String {
    s.replace('\\', "/").trim_start_matches('/').to_string()
}

fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn is_video_ext(ext: &str) -> bool {
    matches!(ext, "mp4" | "mov" | "webm" | "m4v" | "avi" | "mkv")
}

fn is_image_ext(ext: &str) -> bool {
    matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "heic" | "avif")
}

fn infer_date(core: &str) -> String {
    let bytes = core.as_bytes();
    if bytes.len() >= 10 && bytes[4] == b'-' && bytes[7] == b'-' {
        let s = &core[..10];
        if s.chars().all(|c| c.is_ascii_digit() || c == '-') {
            return s.to_string();
        }
    }
    String::new()
}

fn kind_of(parsed: Option<&Parsed>, meta: Option<&Meta>, first_ext: &str, count: usize) -> String {
    let tag = parsed.map(|p| p.type_tag.as_str()).unwrap_or("");
    let meta_kind = meta.map(|m| m.kind.as_str()).unwrap_or("");
    if tag.contains("实况") || meta_kind == "live" {
        return "live".into();
    }
    if is_video_ext(first_ext) {
        return "video".into();
    }
    if matches!(first_ext, "mp3" | "m4a" | "aac" | "wav" | "flac") {
        return "audio".into();
    }
    if is_image_ext(first_ext) {
        return if count > 1 { "gallery".into() } else { "image".into() };
    }
    "other".into()
}

/// 按“设置 → env → 向上搜索”解析根目录后载入。
pub fn load() -> Library {
    match resolve_root() {
        Ok(root) => load_at(&root),
        Err(e) => Library::empty(Some(e)),
    }
}

/// 从指定根目录载入作品库，并合并本地覆盖层（overrides）。
pub fn load_at(root: &Path) -> Library {
    let normalized = normalize_root(root);
    let root = normalized.as_path();
    if let Err(e) = validate_root(root) {
        return Library::empty(Some(e));
    }
    let reg_path = crate::writes::registry_path(root);
    let media = crate::writes::media_root(root);
    // 读取时自愈：给作者/作品目录里缺身份牌的新作品补建 work.json，
    // 并把身份牌 module 里的板块/类别回填到 data.json.bindings（与网页版一致）。
    crate::admin::rehydrate_bindings(root);
    // 作品库扫描完全由 Rust 完成（不再读网页版的 server/lib-snapshot.json）。
    // cached_plan 用磁盘签名判断是否需要重扫；新建 / 删除 / 改身份牌都能识别。
    let plan = crate::plan::cached_plan(&media);
    let snap_value = serde_json::json!({
        "dir": media.to_string_lossy(),
        "plan": plan,
    });
    let snapshot: Snapshot = match serde_json::from_value(snap_value) {
        Ok(v) => v,
        Err(e) => return Library::empty(Some(format!("解析作品库扫描结果失败：{e}"))),
    };
    let registry: Registry = std::fs::read_to_string(&reg_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let pin_set: std::collections::HashSet<String> = registry.pins.iter().cloned().collect();
    let group_names: HashMap<String, String> = registry
        .author_groups
        .iter()
        .map(|g| (g.id.clone(), g.name.clone()))
        .collect();

    let mut works: Vec<Work> = Vec::new();
    // 作品 id 来自 work.json；旧库里存在复制目录复用同一 id 的情况，
    // 重复 id 会让 Vue 列表的 :key 冲突、网格少画卡片，这里做一次去重兜底。
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut author_cover: HashMap<String, String> = HashMap::new();

    for author in &snapshot.plan.authors {
        for w in &author.works {
            let Some(first) = w.files.first() else { continue };
            let dir = clean_rel(&w.dir);
            let rel = if dir.is_empty() {
                clean_rel(&first.name)
            } else {
                format!("{dir}/{}", clean_rel(&first.name))
            };
            if w.files.is_empty() {
                continue;
            }
            let first_ext = ext_of(&first.name);
            let parsed = w.parsed.as_ref();
            let meta = w.meta.as_ref();
            let kind = kind_of(parsed, meta, &first_ext, w.file_count.max(w.files.len()));
            let mut cover_rel = rel.clone();
            for f in &w.files {
                if is_image_ext(&ext_of(&f.name)) {
                    cover_rel = if dir.is_empty() {
                        clean_rel(&f.name)
                    } else {
                        format!("{dir}/{}", clean_rel(&f.name))
                    };
                    break;
                }
            }
            let author_name = parsed
                .map(|p| p.author.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| author.name.clone());
            let title = meta
                .map(|m| {
                    if !m.title.trim().is_empty() {
                        m.title.clone()
                    } else {
                        m.caption.clone()
                    }
                })
                .filter(|s| !s.trim().is_empty())
                .or_else(|| parsed.map(|p| p.caption.clone()).filter(|s| !s.trim().is_empty()))
                .unwrap_or_else(|| w.core.clone());
            let date = parsed
                .map(|p| p.date.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| meta.map(|m| m.date.clone()).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| infer_date(&w.core));
            let time = parsed
                .map(|p| p.time.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| meta.map(|m| m.time.clone()).filter(|s| !s.is_empty()))
                .unwrap_or_default();
            let caption = parsed
                .map(|p| p.caption.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| meta.map(|m| m.caption.clone()).filter(|s| !s.is_empty()))
                .unwrap_or_default();

            let binding = registry.bindings.get(&rel).or_else(|| registry.bindings.get(&clean_rel(&w.core)));
            let mut shelves: Vec<String> = w.shelves.clone();
            if let Some(m) = meta {
                for s in &m.shelves {
                    if let Some(id) = s.key() {
                        if !shelves.contains(&id) { shelves.push(id); }
                    }
                }
                if let Some(md) = &m.module {
                    for s in &md.shelves {
                        if let Some(id) = s.key() {
                            if !shelves.contains(&id) { shelves.push(id); }
                        }
                    }
                }
            }
            if let Some(b) = binding {
                for s in &b.shelves {
                    if !shelves.contains(s) { shelves.push(s.clone()); }
                }
            }
            let category = meta
                .and_then(|m| m.module.as_ref())
                .and_then(|m| m.category.clone())
                .or_else(|| binding.and_then(|b| b.category_id.clone()));
            // 图文作品（图集 / 单图）才能挂背景音；扫描作品目录里附件音频。
            let audio: Vec<serde_json::Value> = if kind == "gallery" || kind == "image" {
                let dir_abs = if w.dir.is_empty() { media.clone() } else { media.join(&w.dir) };
                let body_names: Vec<String> = w.files.iter().map(|f| f.name.clone()).collect();
                crate::plan::scan_attach_audio(&dir_abs, &body_names)
            } else {
                Vec::new()
            };
            let audio_count = audio.len();
            let added = binding
                .and_then(|b| b.added.values().copied().reduce(f64::max))
                .or_else(|| meta.and_then(|m| m.added_at))
                .or_else(|| {
                    // 老作品没有 addedAt：用第一份媒体文件的修改时间近似，
                    // 避免“最近入库”把它们全部排到 0。
                    let f = w.files.first()?;
                    let abs = if w.dir.is_empty() {
                        media.join(&f.name)
                    } else {
                        media.join(&w.dir).join(&f.name)
                    };
                    std::fs::metadata(abs)
                        .ok()?
                        .modified()
                        .ok()?
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_millis() as f64)
                });
            let mut id = meta
                .map(|m| m.id.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    let mut h = Sha1::new();
                    h.update(rel.as_bytes());
                    format!("w_{}", &hex::encode(h.finalize())[..12])
                });
            if !used_ids.insert(id.clone()) {
                let mut h = Sha1::new();
                h.update(rel.as_bytes());
                id = format!("{}_{}", id, &hex::encode(h.finalize())[..8]);
                used_ids.insert(id.clone());
            }
            let files: Vec<FileInfo> = w
                .files
                .iter()
                .map(|f| FileInfo { name: f.name.clone(), size: f.size })
                .collect();
            let size: u64 = files.iter().map(|f| f.size).sum();
            let author_id = format!("name:{author_name}");
            let pinned = pin_set.contains(&author_id);
            works.push(Work {
                id,
                author_id,
                author_name,
                title,
                caption,
                date,
                time,
                kind,
                ext: first_ext,
                rel,
                cover_rel,
                files,
                file_count: w.file_count.max(w.files.len()),
                size,
                shelves,
                category,
                pinned,
                added,
                pinned_at: meta.and_then(|m| m.pinned_at),
                audio_removed: meta.map(|m| m.audio_removed).unwrap_or(false),
                audio,
                audio_count,
                in_own_dir: w.in_own_dir,
                has_meta: w.has_meta,
            });
        }
    }

    works.sort_by(|a, b| {
        b.date
            .cmp(&a.date)
            .then_with(|| b.time.cmp(&a.time))
            .then_with(|| a.title.cmp(&b.title))
    });

    // 作者面板封面取该作者「最新作品」的封面（按作品日期 + 时间），不再取遍历到的第一件。
    // works 已按日期从新到旧排序，所以每位作者第一次出现就是最新作品。
    for w in &works {
        if !w.cover_rel.is_empty() {
            author_cover
                .entry(w.author_name.clone())
                .or_insert_with(|| w.cover_rel.clone());
        }
    }

    let mut author_counts: HashMap<String, usize> = HashMap::new();
    let mut author_latest: HashMap<String, String> = HashMap::new();
    for w in &works {
        *author_counts.entry(w.author_name.clone()).or_insert(0) += 1;
        let cur = author_latest.entry(w.author_name.clone()).or_insert_with(String::new);
        if w.date > *cur {
            *cur = w.date.clone();
        }
    }
    let mut authors: Vec<Author> = author_counts
        .iter()
        .map(|(name, count)| {
            let id = format!("name:{name}");
            let profile = registry.profiles.get(&id);
            Author {
                id: id.clone(),
                name: name.clone(),
                count: *count,
                cover_rel: author_cover.get(name).cloned().unwrap_or_default(),
                latest_date: author_latest.get(name).cloned().unwrap_or_default(),
                pinned: pin_set.contains(&id),
                group: registry
                    .author_group_of
                    .get(&id)
                    .and_then(|gid| group_names.get(gid).cloned()),
                douyin_id: profile.and_then(|p| profile_str(p, "douyinId")),
                douyin_url: profile.and_then(|p| profile_str(p, "douyinUrl")),
                note: profile.and_then(|p| profile_str(p, "note")),
            }
        })
        .collect();
    authors.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.name.cmp(&b.name))
    });

    let mut shelves: Vec<Shelf> = registry
        .shelves
        .iter()
        .map(|s| Shelf {
            id: s.id.clone(),
            name: s.name.clone(),
            icon: s.icon.clone(),
            color: s.color.clone(),
            count: 0,
        })
        .collect();
    for w in &works {
        for s in &w.shelves {
            if let Some(shelf) = shelves.iter_mut().find(|x| &x.id == s) {
                shelf.count += 1;
            }
        }
    }

    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for w in &works {
        *by_kind.entry(w.kind.clone()).or_insert(0) += 1;
    }
    let singles = authors.iter().filter(|a| a.count == 1).count();
    let multi_authors = authors.iter().filter(|a| a.count > 1).count();
    let total_bytes = works.iter().map(|w| w.size).sum();
    let latest_date = works.first().map(|w| w.date.clone()).unwrap_or_default();
    let stats = Stats {
        works: works.len(),
        authors: authors.len(),
        singles,
        multi_authors,
        shelves: shelves.len(),
        total_bytes,
        latest_date,
        by_kind,
    };

    let mut lib = Library {
        root: root.to_string_lossy().to_string(),
        media_dir: snapshot.dir,
        works,
        authors,
        shelves,
        pins: registry.pins,
        stats,
        generated_at: now_ms(),
        error: None,
    };

    // 本地覆盖层：只读合并，绝不改动共享库文件。缺失 / 损坏都按空覆盖层处理。
    let overrides = crate::overlay::load(&crate::config_dir());
    crate::overlay::apply(&mut lib, &overrides);
    lib
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn unique_dir(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("lumen-library-test-{tag}-{nonce}"))
    }

    #[test]
    fn validate_root_accepts_server_or_media_but_rejects_empty_dir() {
        let dir = unique_dir("validate");
        fs::create_dir_all(&dir).unwrap();

        // 空目录：既没有 server/ 也没有 media/ → 拒绝。
        let err = validate_root(&dir).unwrap_err();
        assert!(err.contains("server/"), "错误信息应指出缺少 server/：{err}");

        // 只有 server/（新库、无 data.json）→ 通过；data.json 缺失是允许的。
        fs::create_dir_all(dir.join("server")).unwrap();
        assert!(validate_root(&dir).is_ok());
        assert!(!dir.join("server/data.json").exists());

        // 只有 media/ 也通过。
        let media_only = unique_dir("validate-media");
        fs::create_dir_all(media_only.join("media")).unwrap();
        assert!(validate_root(&media_only).is_ok());

        // 不存在的目录也明确报错。
        assert!(validate_root(&dir.join("nope")).is_err());

        fs::remove_dir_all(&dir).ok();
        fs::remove_dir_all(&media_only).ok();
    }

    #[test]
    fn load_at_scans_media_and_tolerates_missing_data_json() {
        let dir = unique_dir("profiles");
        fs::create_dir_all(dir.join("server")).unwrap();
        let work_dir = dir.join("media").join("Alice");
        fs::create_dir_all(&work_dir).unwrap();

        // 作品本体 = 两页图集，文件名可解析出作者/日期；work.json 带板块归属。
        fs::write(
            work_dir.join("2024-01-01 10.00.00-图集-Alice-作品.jpg"),
            b"0123456789",
        )
        .unwrap();
        fs::write(
            work_dir.join("2024-01-01 10.00.00-图集-Alice-作品_1.png"),
            b"01234567890123456789",
        )
        .unwrap();
        fs::write(
            work_dir.join("work.json"),
            serde_json::json!({
                "schema": 3,
                "id": "w_test",
                "title": "作品",
                "author": "Alice",
                "date": "2024-01-01",
                "time": "10.00.00",
                "type": "图集",
                "caption": "作品",
                "shelves": ["s1"],
                "files": []
            })
            .to_string(),
        )
        .unwrap();

        let data = serde_json::json!({
            "shelves": [{"id": "s1", "name": "喜欢", "icon": "heart", "color": "#fff"}],
            "bindings": {},
            "pins": [],
            "authorGroupOf": {},
            "authorGroups": [],
            "profiles": {
                "name:Alice": {"douyinId": "id123", "douyinUrl": "https://v.douyin.com/x/", "note": "简介"}
            }
        });
        fs::write(dir.join("server/data.json"), data.to_string()).unwrap();

        // 把覆盖层目录指向临时空目录，避免读到真实的 .runtime/overrides.json。
        let runtime = dir.join("runtime");
        std::env::set_var("LUMEN_DATA_DIR", &runtime);
        let lib = load_at(&dir);
        std::env::remove_var("LUMEN_DATA_DIR");

        assert!(lib.error.is_none(), "载入失败：{:?}", lib.error);
        assert_eq!(lib.stats.works, 1);
        assert_eq!(lib.works[0].file_count, 2);
        assert_eq!(lib.shelves.len(), 1);
        let author = &lib.authors[0];
        assert_eq!(author.id, "name:Alice");
        assert_eq!(author.douyin_id.as_deref(), Some("id123"));
        assert_eq!(author.douyin_url.as_deref(), Some("https://v.douyin.com/x/"));
        assert_eq!(author.note.as_deref(), Some("简介"));

        // data.json 缺失 → 视为空库数据，仍然成功载入，作者资料为空。
        fs::remove_file(dir.join("server/data.json")).unwrap();
        std::env::set_var("LUMEN_DATA_DIR", &runtime);
        let lib2 = load_at(&dir);
        std::env::remove_var("LUMEN_DATA_DIR");
        assert!(lib2.error.is_none(), "缺 data.json 不应失败：{:?}", lib2.error);
        assert_eq!(lib2.stats.works, 1);
        assert!(lib2.authors[0].douyin_id.is_none());

        // 解析顺序：settings.libraryRoot 优先于 LUMEN_LIBRARY_ROOT，清空后回退到 env。
        let lib_b = unique_dir("env-lib");
        fs::create_dir_all(lib_b.join("media")).unwrap();

        let mut settings = crate::settings::Settings::default();
        settings.library_root = Some(dir.to_string_lossy().to_string());
        crate::settings::save(&runtime, &settings).unwrap();

        std::env::set_var("LUMEN_DATA_DIR", &runtime);
        std::env::set_var("LUMEN_LIBRARY_ROOT", &lib_b);
        let resolved = resolve_root().unwrap();
        assert_eq!(resolved, dir, "settings.libraryRoot 应优先于环境变量");

        // 清空 settings 后应回退到 env。
        let mut cleared = crate::settings::Settings::default();
        cleared.library_root = None;
        crate::settings::save(&runtime, &cleared).unwrap();
        let resolved_env = resolve_root().unwrap();
        assert_eq!(
            resolved_env, lib_b,
            "无 settings 时应回退到 LUMEN_LIBRARY_ROOT"
        );

        std::env::remove_var("LUMEN_LIBRARY_ROOT");
        std::env::remove_var("LUMEN_DATA_DIR");

        fs::remove_dir_all(&lib_b).ok();
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn author_serializes_optional_profile_fields_as_camel_case() {
        let author = Author {
            id: "name:x".into(),
            name: "x".into(),
            count: 1,
            cover_rel: String::new(),
            latest_date: String::new(),
            pinned: false,
            group: None,
            douyin_id: Some("id-1".into()),
            douyin_url: Some("https://v.douyin.com/x/".into()),
            note: Some("简介".into()),
        };
        let value = serde_json::to_value(&author).unwrap();
        assert_eq!(value["douyinId"], "id-1");
        assert_eq!(value["douyinUrl"], "https://v.douyin.com/x/");
        assert_eq!(value["note"], "简介");

        // 三个字段都为 None 时整体缺省，保证 /api/library 向后兼容。
        let mut bare = author;
        bare.douyin_id = None;
        bare.douyin_url = None;
        bare.note = None;
        let value = serde_json::to_value(&bare).unwrap();
        assert!(value.get("douyinId").is_none());
        assert!(value.get("douyinUrl").is_none());
        assert!(value.get("note").is_none());
    }
}
