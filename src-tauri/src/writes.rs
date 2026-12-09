//! 作品库写接口（第一批）：板块、置顶、作品归属、作者资料、大小号别名。
//!
//! 字段口径、状态码、响应结构与网页版 旧实现 实现保持一致，便于共享同一份
//! `data.json` / `work.json`；实现完全在 Rust 内完成，运行时不依赖 旧实现。
//!
//! 兼容性约定（与 `D:/Project Collection/douyin-offline-preview/server` 对齐）：
//! - `data.json`：保留未知顶层字段；已知字段按 旧实现 `loadRegistry()` 的口径清洗，
//!   键顺序与 旧实现 的保存顺序一致（`preserve_order`）。
//! - `work.json` / `author.json`：合并式写入，保留已有字段；`updatedAt` 等时间戳沿用
//!   旧实现 的格式（ISO 8601 带毫秒 / 毫秒数字），不改变文件布局。
//! - 原子写：临时文件与目标文件**同目录**，写完 `sync_all` 再 rename；Windows 上
//!   共享冲突会短暂重试，失败时保留原文件、删除临时文件，绝不先删目标再改名。
//! - 读 `data.json` 失败（损坏 / 被占用）时直接报错，绝不按空表覆盖。
//!
//! 并发：进程内所有写操作经 `WRITE_LOCK` 串行化；`server.rs` 的异步写锁再把
//! 本批接口与 `admin.rs` 的其余管理接口串起来。跨进程以最后一次原子替换为准。

use serde_json::{json, Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const WORK_META_FILE: &str = "work.json";
pub(crate) const AUTHOR_META_FILE: &str = "author.json";
pub(crate) const WORK_META_SCHEMA: i64 = 3;
pub(crate) const AUTHOR_META_SCHEMA: i64 = 1;

pub(crate) const SHELF_ICONS: &[&str] = &[
    "fa-bookmark", "fa-heart", "fa-star", "fa-fire", "fa-gem", "fa-crown", "fa-bolt", "fa-clock",
    "fa-eye", "fa-thumbs-up", "fa-folder", "fa-feather", "fa-music", "fa-film", "fa-image", "fa-camera",
    "fa-video", "fa-umbrella-beach", "fa-moon", "fa-sun", "fa-coffee", "fa-paw", "fa-plane", "fa-house",
    "fa-cart-shopping", "fa-tv", "fa-guitar", "fa-dice", "fa-gift", "fa-rocket", "fa-leaf", "fa-cat",
    "fa-dog", "fa-gamepad", "fa-trophy", "fa-dumbbell", "fa-book-open", "fa-graduation-cap", "fa-atom", "fa-plane-departure",
    "fa-car", "fa-ship", "fa-mountain", "fa-city", "fa-building-columns", "fa-burger", "fa-mug-hot", "fa-cake",
    "fa-cookie", "fa-ice-cream", "fa-wine-bottle", "fa-beer", "fa-paintbrush", "fa-palette", "fa-heart-pulse", "fa-compass",
    "fa-star-of-life", "fa-crosshairs", "fa-compact-disc", "fa-laptop", "fa-headphones", "fa-microphone", "fa-podcast", "fa-satellite",
    "fa-cloud-sun", "fa-cloud-moon", "fa-snowflake", "fa-broom", "fa-images", "fa-folder-open", "fa-hashtag", "fa-arrows-rotate",
    "fa-wand-magic-sparkles", "fa-layer-group", "fa-play", "fa-circle-play", "fa-circle-check", "fa-square-check", "fa-folder-tree", "fa-sliders",
    "fa-medal", "fa-ribbon", "fa-award", "fa-photo-film", "fa-record-vinyl", "fa-drum", "fa-tower-broadcast", "fa-satellite-dish",
    "fa-clapperboard", "fa-ticket", "fa-user", "fa-user-group", "fa-users", "fa-person", "fa-child", "fa-user-astronaut",
    "fa-user-ninja", "fa-user-secret", "fa-ghost", "fa-robot", "fa-tree", "fa-water", "fa-cloud", "fa-seedling",
    "fa-fish", "fa-dragon", "fa-horse", "fa-dove", "fa-otter", "fa-train", "fa-bus", "fa-truck",
    "fa-motorcycle", "fa-bicycle", "fa-map", "fa-location-dot", "fa-suitcase", "fa-pizza-slice", "fa-lemon", "fa-apple-whole",
    "fa-carrot", "fa-pepper-hot", "fa-utensils", "fa-desktop", "fa-mobile", "fa-tablet", "fa-keyboard", "fa-mouse",
    "fa-headset", "fa-microchip", "fa-wifi", "fa-battery-full", "fa-plug", "fa-bell", "fa-flag", "fa-key",
    "fa-lock", "fa-unlock", "fa-scissors", "fa-hammer", "fa-wrench", "fa-screwdriver", "fa-gears", "fa-lightbulb",
    "fa-book", "fa-flask", "fa-hourglass", "fa-calendar", "fa-calendar-days", "fa-stopwatch", "fa-at", "fa-check",
    "fa-bars", "fa-list", "fa-inbox", "fa-box", "fa-archive", "fa-database", "fa-filter", "fa-shuffle",
    "fa-repeat", "fa-share-nodes", "fa-link", "fa-paperclip", "fa-magnet", "fa-chess-knight", "fa-puzzle-piece", "fa-baseball",
    "fa-futbol", "fa-shirt", "fa-glasses", "fa-mug-saucer", "fa-anchor", "fa-binoculars", "fa-compass-drafting", "fa-pen-nib",
    "fa-highlighter", "fa-eraser", "fa-zap",
];
pub(crate) const SHELF_COLORS: &[&str] = &[
    "#fe2c55", "#f43f5e", "#ec4899", "#d946ef", "#a855f7", "#8b5cf6", "#6366f1", "#3b82f6",
    "#0ea5e9", "#06b6d4", "#14b8a6", "#10b981", "#22c55e", "#84cc16", "#eab308", "#f97316",
];
pub(crate) const ATTACH_AUDIO_EXTS: &[&str] = &[
    "mp3", "wav", "m4a", "flac", "aac", "ogg", "opus", "aiff", "wma", "weba", "ape", "wv", "ra",
    "amr", "mid", "midi",
];

static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// 写请求处理结果。`Fallback` = 不是本模块负责的路径，继续交给 `admin.rs` 或 404。
pub enum Outcome {
    Handled(u16, Value),
    Fallback,
}

pub fn handle(root: &Path, method: &str, path: &str, body: &[u8]) -> Outcome {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let path_only = path.split('?').next().unwrap_or(path);
    match (method, path_only) {
        ("POST", "/api/pins") => post_pins(root, body),
        ("POST", "/api/shelves") => post_shelf(root, body),
        ("POST", "/api/shelves/order") => post_shelf_order(root, body),
        ("PATCH", p) if p.starts_with("/api/shelves/") => patch_shelf(root, p, body),
        ("POST", "/api/bindings") => post_binding(root, body),
        ("POST", "/api/bindings/bulk") => post_bindings_bulk(root, body),
        ("POST", "/api/profiles") => post_profile(root, body),
        ("POST", "/api/aliases") => post_alias(root, body),
        ("POST", "/api/aliases/switch-main") => post_alias_switch_main(root, body),
        ("DELETE", p) if p.starts_with("/api/aliases/") => delete_alias(root, p),
        ("POST", "/api/work/pin") => post_work_pin(root, body),
        _ => Outcome::Fallback,
    }
}

// ---------------------------------------------------------------------------
// 基础工具
// ---------------------------------------------------------------------------

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `new Date().toISOString()` 的等价实现（UTC、毫秒、固定 3 位）。
pub(crate) fn iso_now() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let millis = d.subsec_millis();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, day) = civil_from_days(days);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    format!("{y:04}-{m:02}-{day:02}T{h:02}:{mi:02}:{s:02}.{millis:03}Z")
}

/// Howard Hinnant 的 days-from-civil 逆算法。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub(crate) fn base36(mut n: u64) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(ALPHABET[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// 与 旧实现 `genId(prefix)` 同形（前缀 + `_` + 毫秒 base36 + 4 位随机 base36）。
/// id 只作为键使用，具体字符不参与兼容性；格式保持一致便于排查。
pub(crate) fn gen_id(prefix: &str) -> String {
    let ms = now_ms();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let mut x = ms ^ ((std::process::id() as u64) << 32) ^ nanos ^ 0x9e37_79b9_7f4a_7c15;
    if x == 0 {
        x = 1;
    }
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut tail = String::new();
    for _ in 0..4 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        tail.push(ALPHABET[(x % 36) as usize] as char);
    }
    format!("{prefix}_{}{}", base36(ms), tail)
}

/// JS 真值语义（用于复刻 `body.x || default`、`!!value` 等写法）。
pub(crate) fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS `String(value)` 的近似实现（只用于模型里的字符串字段）。
pub(crate) fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a.iter().map(js_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `String(value || '')`。
pub(crate) fn js_str_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(v) if js_truthy(v) => js_string(v),
        _ => String::new(),
    }
}

pub(crate) fn js_trim(s: &str) -> String {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').to_string()
}

pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

pub(crate) fn parse(body: &[u8]) -> Result<Map<String, Value>, (u16, Value)> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err((400, json!({ "ok": false, "reason": "请求体不是 JSON 对象" }))),
        Err(e) => Err((400, json!({ "ok": false, "reason": format!("请求体不是合法 JSON：{e}") }))),
    }
}

pub(crate) fn as_array(v: Option<&Value>) -> Option<&Vec<Value>> {
    v.and_then(Value::as_array)
}

pub(crate) fn as_object(v: Option<&Value>) -> Option<&Map<String, Value>> {
    v.and_then(Value::as_object)
}

// ---------------------------------------------------------------------------
// 路径 / 媒体目录
// ---------------------------------------------------------------------------

pub(crate) fn registry_path(root: &Path) -> PathBuf {
    let managed = root.join("identities").join("registry.json");
    let legacy = root.join("server").join("data.json");
    if managed.is_file() || !legacy.is_file() { managed } else { legacy }
}

/// 旧实现 侧 `PROJECT_ROOT` = 作品库根目录；`mediaDir` 相对它解析。
pub(crate) fn media_root(root: &Path) -> PathBuf {
    #[cfg(not(debug_assertions))]
    {
        root.join("media")
    }
    #[cfg(debug_assertions)]
    {
        let cfg = root.join("server").join("config.json");
        let raw = fs::read_to_string(cfg)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|v| v.get("mediaDir").and_then(Value::as_str).map(str::to_string))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "media".to_string());
        let p = Path::new(&raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            root.join(p)
        }
    }
}

pub(crate) fn is_configured_dir(p: &Path) -> bool {
    p.is_dir()
}

/// 作者目录（媒体根/<安全化作者名>），不存在时返回 None（资料只写登记表）。
pub(crate) fn author_dir_of(root: &Path, name: &str) -> Option<PathBuf> {
    let media = media_root(root);
    if !is_configured_dir(&media) {
        return None;
    }
    let nm = js_trim(name);
    if nm.is_empty() {
        return None;
    }
    let abs = media.join(safe_name(&nm, Some(100)));
    abs.is_dir().then_some(abs)
}

pub(crate) fn safe_rel(rel: &str) -> Option<PathBuf> {
    if rel.is_empty() {
        return None;
    }
    let p = Path::new(rel);
    if p.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_))) {
        return None;
    }
    Some(p.to_path_buf())
}

// ---------------------------------------------------------------------------
// 文件名工具（与 server/lib/media-name.js 对齐）
// ---------------------------------------------------------------------------

pub(crate) fn get_core_name(filename: &str) -> String {
    let stem = match filename.rfind('.') {
        Some(i) if i + 1 < filename.len() && !filename[i + 1..].contains('/') => &filename[..i],
        _ => filename,
    };
    let mut core = stem;
    if let Some(i) = stem.rfind('_') {
        let tail = &stem[i + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            core = &stem[..i];
        }
    }
    let trimmed = core.trim_end_matches(|c: char| c == '-' || c == '_' || c.is_whitespace());
    if trimmed.is_empty() {
        core.to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn is_attach_audio(name: &str) -> bool {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .map(|e| ATTACH_AUDIO_EXTS.contains(&e.as_str()))
        .unwrap_or(false)
}

/// `xxx (2).ext` 且同目录存在 `xxx.ext` → 复制副本。
pub(crate) fn is_duplicate_copy(name: &str, names: &std::collections::HashSet<String>) -> bool {
    // ^(.*) \((\d+)\)(\.[^.]+)$
    let Some(dot) = name.rfind('.') else { return false };
    let (stem, ext) = name.split_at(dot);
    if ext.len() <= 1 || ext[1..].contains('.') {
        return false;
    }
    let Some(paren) = stem.rfind(" (") else { return false };
    let inner = &stem[paren + 2..];
    if !inner.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let digits = &inner[..inner.find(')').unwrap_or(0)];
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if !inner[digits.len()..].starts_with(')') || inner.len() != digits.len() + 1 {
        return false;
    }
    let base = format!("{}{}", &stem[..paren], ext);
    names.contains(&base)
}

/// Windows 文件名净化；长度按 UTF-16 计（与 JS `String.length` 一致）。
pub(crate) fn safe_name(raw: &str, max_len: Option<usize>) -> String {
    let filtered: String = raw
        .chars()
        .filter(|c| {
            !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                && !(*c as u32 <= 0x1f)
        })
        .collect();
    let mut s = filtered
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
        .trim()
        .to_string();
    if s.is_empty() {
        s = "_".into();
    }
    if let Some(max) = max_len {
        let units: Vec<u16> = s.encode_utf16().collect();
        if units.len() > max {
            let keep = max.saturating_sub(9);
            let mut h: u32 = 0;
            for c in s.chars() {
                let mut buf = [0u16; 2];
                let first = c.encode_utf16(&mut buf)[0] as u32;
                h = h.wrapping_mul(31).wrapping_add(first);
            }
            let head = String::from_utf16_lossy(&units[..keep.min(units.len())]);
            s = format!("{head}_{h:08x}");
        }
    }
    s
}

// ---------------------------------------------------------------------------
// 文件读写（原子）
// ---------------------------------------------------------------------------

pub(crate) fn unique_tmp(dir: &Path, target_name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    dir.join(format!(".{target_name}.{}.{}.tmp", std::process::id(), nanos))
}

/// 同目录临时文件 + sync_all + rename；Windows 共享冲突短暂重试。
/// 失败时删除临时文件并保留目标原文件（绝不先删目标）。
pub(crate) fn write_atomic(dir: &Path, target: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建目录 {} 失败：{e}", dir.display()))?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "data".into());
    let tmp = unique_tmp(dir, &name);
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("创建临时文件 {} 失败：{e}", tmp.display()))?;
        f.write_all(bytes).map_err(|e| format!("写入临时文件 {} 失败：{e}", tmp.display()))?;
        f.sync_all().map_err(|e| format!("刷新临时文件 {} 失败：{e}", tmp.display()))?;
    }
    let mut last_err = None;
    for attempt in 0..8 {
        match fs::rename(&tmp, target) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 7 {
                    std::thread::sleep(Duration::from_millis(15 + attempt as u64 * 25));
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(format!(
        "替换 {} 失败（文件可能被占用）：{}",
        target.display(),
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

pub(crate) fn write_json_pretty(dir: &Path, target: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| format!("序列化 JSON 失败：{e}"))?;
    write_atomic(dir, target, text.as_bytes())
}

// ---------------------------------------------------------------------------
// 注册表（data.json）
// ---------------------------------------------------------------------------

pub(crate) fn normalize_registry(mut raw: Map<String, Value>) -> Map<String, Value> {
    let take_array = |raw: &mut Map<String, Value>, key: &str| -> Value {
        match raw.remove(key) {
            Some(Value::Array(a)) => Value::Array(a),
            _ => json!([]),
        }
    };
    let take_object = |raw: &mut Map<String, Value>, key: &str| -> Value {
        match raw.remove(key) {
            Some(Value::Object(o)) => Value::Object(o),
            _ => json!({}),
        }
    };

    let authors = take_array(&mut raw, "authors");
    let categories = take_array(&mut raw, "categories");
    let bindings = take_object(&mut raw, "bindings");
    let profiles = take_object(&mut raw, "profiles");
    let shelves = take_array(&mut raw, "shelves");
    let aliases = take_array(&mut raw, "aliases");
    let pins = match raw.remove("pins") {
        Some(Value::Array(a)) => Value::Array(
            a.into_iter()
                .filter(|v| v.as_str().map(|s| !s.is_empty()).unwrap_or(false))
                .collect(),
        ),
        _ => json!([]),
    };
    let author_groups = match raw.remove("authorGroups") {
        Some(Value::Array(a)) => Value::Array(
            a.into_iter()
                .filter_map(|g| {
                    let o = g.as_object()?;
                    let id = o.get("id")?.as_str()?;
                    let name = o.get("name")?.as_str()?;
                    if id.is_empty() || name.is_empty() {
                        return None;
                    }
                    let created = o
                        .get("createdAt")
                        .filter(|v| js_truthy(v))
                        .cloned()
                        .unwrap_or_else(|| json!(0));
                    Some(json!({ "id": id, "name": name, "createdAt": created }))
                })
                .collect(),
        ),
        _ => json!([]),
    };
    let author_group_of = match raw.remove("authorGroupOf") {
        Some(Value::Object(o)) => Value::Object(o),
        _ => json!({}),
    };

    let mut out = Map::new();
    out.insert("authors".into(), authors);
    out.insert("categories".into(), categories);
    out.insert("bindings".into(), bindings);
    out.insert("profiles".into(), profiles);
    out.insert("shelves".into(), shelves);
    out.insert("aliases".into(), aliases);
    out.insert("pins".into(), pins);
    out.insert("authorGroups".into(), author_groups);
    out.insert("authorGroupOf".into(), author_group_of);
    // 未知顶层字段原样保留：旧实现 会丢弃，这里只做“新增能力”，不制造数据损失。
    for (k, v) in raw {
        out.insert(k, v);
    }
    out
}

/// 读取并规范化注册表。文件不存在视为空库；**存在但读/解析失败时返回错误**，
/// 避免把损坏或被占用的 data.json 当成空表覆盖。
pub(crate) fn load_registry(root: &Path) -> Result<Map<String, Value>, String> {
    let path = registry_path(root);
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => Ok(normalize_registry(map)),
            Ok(_) => Err("data.json 顶层不是 JSON 对象，已中止写入以免覆盖".into()),
            Err(e) => Err(format!("data.json 解析失败，已中止写入：{e}")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(normalize_registry(Map::new())),
        Err(e) => Err(format!("读取 data.json 失败：{e}")),
    }
}

pub(crate) fn save_registry(root: &Path, reg: &Map<String, Value>) -> Result<(), String> {
    let path = registry_path(root);
    let parent = path.parent().unwrap_or(root);
    write_json_pretty(parent, &path, &Value::Object(reg.clone()))
}

// ---------------------------------------------------------------------------
// 身份牌 / 作者资料
// ---------------------------------------------------------------------------

pub(crate) fn read_json_object(path: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str::<Value>(&text).ok()? {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

// 身份牌统一存放在 <库根>/identities/<分类>/<作者>/{author.json, works/<作品>/work.json}。
// 按媒体目录反查身份目录；首次读取时把旧 work.json / author.json 迁移走。
static IDENTITY_AUTHORS: OnceLock<Mutex<Option<std::collections::HashMap<String, PathBuf>>>> = OnceLock::new();

pub(crate) fn invalidate_identity_cache() {
    if let Some(cache) = IDENTITY_AUTHORS.get() {
        if let Ok(mut guard) = cache.lock() { *guard = None; }
    }
}

fn identity_cache() -> &'static Mutex<Option<std::collections::HashMap<String, PathBuf>>> {
    IDENTITY_AUTHORS.get_or_init(|| Mutex::new(None))
}

fn media_context(dir: &Path) -> Option<(PathBuf, String, String)> {
    let comps: Vec<String> = dir.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    let media_at = comps.iter().rposition(|c| c.eq_ignore_ascii_case("media"))?;
    if comps.len() <= media_at + 1 { return None; }
    let root = PathBuf::from(comps[..media_at].join(std::path::MAIN_SEPARATOR_STR));
    let author = comps.get(media_at + 1)?.clone();
    let work = comps.get(media_at + 2).cloned().unwrap_or_default();
    Some((root, author, work))
}

fn scan_identity_authors(root: &Path) -> std::collections::HashMap<String, PathBuf> {
    let mut map = std::collections::HashMap::new();
    let Ok(categories) = fs::read_dir(root.join("identities")) else { return map };
    for category in categories.flatten() {
        if !category.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
        let Ok(authors) = fs::read_dir(category.path()) else { continue };
        for author in authors.flatten() {
            if !author.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
            let path = author.path();
            let folder = author.file_name().to_string_lossy().to_string();
            map.entry(folder.clone()).or_insert(path.clone());
            if let Some(meta) = read_json_object(&path.join(AUTHOR_META_FILE)) {
                if let Some(name) = meta.get("name").and_then(Value::as_str) {
                    map.entry(name.trim().to_string()).or_insert(path.clone());
                }
            }
        }
    }
    map
}

fn identity_author_dir(dir: &Path) -> Option<PathBuf> {
    let (root, author, _) = media_context(dir)?;
    {
        let mut guard = identity_cache().lock().ok()?;
        if guard.is_none() { *guard = Some(scan_identity_authors(&root)); }
        if let Some(path) = guard.as_ref().and_then(|m| m.get(&author)) { return Some(path.clone()); }
    }
    let path = root.join("identities").join("未分类").join(&author);
    let _ = fs::create_dir_all(&path);
    if let Ok(mut guard) = identity_cache().lock() {
        if let Some(map) = guard.as_mut() { map.insert(author, path.clone()); }
    }
    Some(path)
}

fn migrate_meta(old: &Path, new: &Path) {
    if new.is_file() || !old.is_file() { return; }
    if let Some(parent) = new.parent() { let _ = fs::create_dir_all(parent); }
    if fs::copy(old, new).is_ok() { let _ = fs::remove_file(old); }
}

fn read_meta(dir: &Path, filename: &str) -> Option<Map<String, Value>> {
    let target = identity_author_dir(dir)?;
    let new = if filename == AUTHOR_META_FILE {
        target.join(AUTHOR_META_FILE)
    } else {
        let (_, _, work) = media_context(dir)?;
        target.join("works").join(&work).join(WORK_META_FILE)
    };
    migrate_meta(&dir.join(filename), &new);
    read_json_object(&new)
}

pub(crate) fn read_work_meta(dir: &Path) -> Option<Map<String, Value>> {
    read_meta(dir, WORK_META_FILE)
}

pub(crate) fn write_work_meta(dir: &Path, meta: &Map<String, Value>) -> Result<(), String> {
    let mut out = Map::new();
    out.insert("schema".into(), meta.get("schema").cloned().unwrap_or_else(|| json!(WORK_META_SCHEMA)));
    for (k, v) in meta { if k != "schema" { out.insert(k.clone(), v.clone()); } }
    if !out.contains_key("createdAt") { out.insert("createdAt".into(), json!(iso_now())); }
    let target = identity_author_dir(dir)
        .map(|a| {
            let work = media_context(dir).map(|(_, _, w)| w).unwrap_or_default();
            a.join("works").join(work).join(WORK_META_FILE)
        })
        .unwrap_or_else(|| dir.join(WORK_META_FILE));
    if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| format!("创建身份目录失败：{e}"))?; }
    let _ = fs::remove_file(dir.join(WORK_META_FILE));
    write_json_pretty(target.parent().unwrap_or(dir), &target, &Value::Object(out))
}

pub(crate) fn read_author_meta(dir: &Path) -> Option<Map<String, Value>> {
    read_meta(dir, AUTHOR_META_FILE)
}

pub(crate) fn write_author_meta(dir: &Path, patch: &Map<String, Value>) -> Result<(), String> {
    let cur = read_author_meta(dir).unwrap_or_default();
    let mut out = Map::new();
    out.insert("schema".into(), cur.get("schema").cloned().unwrap_or_else(|| json!(AUTHOR_META_SCHEMA)));
    for (k, v) in &cur { if k != "schema" { out.insert(k.clone(), v.clone()); } }
    for (k, v) in patch { out.insert(k.clone(), v.clone()); }
    let name_missing = out.get("name").map(|v| !js_truthy(v)).unwrap_or(true);
    if name_missing {
        let base = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        out.insert("name".into(), json!(base));
    }
    out.insert("updatedAt".into(), json!(iso_now()));
    let target = identity_author_dir(dir)
        .map(|a| a.join(AUTHOR_META_FILE))
        .unwrap_or_else(|| dir.join(AUTHOR_META_FILE));
    if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| format!("创建作者身份目录失败：{e}"))?; }
    let _ = fs::remove_file(dir.join(AUTHOR_META_FILE));
    write_json_pretty(target.parent().unwrap_or(dir), &target, &Value::Object(out))
}

pub(crate) fn module_meta_of(reg: &Map<String, Value>, rel: &str) -> Value {
    let binding = as_object(reg.get("bindings"))
        .and_then(|b| b.get(rel))
        .and_then(Value::as_object);
    let shelf_list = as_array(reg.get("shelves")).cloned().unwrap_or_default();

    let mut shelves = Vec::new();
    if let Some(ids) = binding.and_then(|b| b.get("shelves")).and_then(Value::as_array) {
        for sid in ids {
            if let Some(shelf) = shelf_list.iter().find(|s| s.get("id") == Some(sid)) {
                shelves.push(json!({
                    "id": shelf.get("id").cloned().unwrap_or(Value::Null),
                    "name": shelf.get("name").cloned().unwrap_or(Value::Null),
                }));
            }
        }
    }
    let cat = binding
        .and_then(|b| b.get("categoryId"))
        .filter(|v| js_truthy(v))
        .and_then(|cid| {
            as_array(reg.get("categories"))
                .and_then(|list| list.iter().find(|c| c.get("id") == Some(cid)))
        })
        .map(|c| {
            json!({
                "id": c.get("id").cloned().unwrap_or(Value::Null),
                "name": c.get("name").cloned().unwrap_or(Value::Null),
            })
        });
    let classified = !shelves.is_empty() || cat.is_some();
    json!({
        "classified": classified,
        "shelves": shelves,
        "category": cat,
        "updatedAt": now_ms(),
    })
}

pub(crate) fn author_name_of(reg: &Map<String, Value>, author_id: Option<&Value>) -> Option<String> {
    let id = author_id.filter(|v| js_truthy(v))?;
    let ent = as_array(reg.get("authors"))?.iter().find(|a| a.get("id") == Some(id))?;
    let name = ent.get("name")?;
    js_truthy(name).then(|| js_string(name))
}

/// 作品目录缺 `work.json` 时补建基础身份牌（旧实现 的 createBaseWorkMeta）。
fn ensure_base_meta(root: &Path, rel: &str) -> Result<(), String> {
    let media = media_root(root);
    let Some(rel_path) = safe_rel(rel) else { return Ok(()) };
    let abs = media.join(rel_path);
    if !abs.exists() {
        return Ok(());
    }
    let Some(dir) = abs.parent() else { return Ok(()) };
    if dir.join(WORK_META_FILE).exists() {
        return Ok(());
    }
    let base = Path::new(rel)
        .file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| {
            dir.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        });
    crate::admin::create_base_work_meta(dir, &base, crate::admin::neutral_module(), "")
}

/// 复刻 旧实现 `syncModuleMeta`。返回值参与前端展示/统计，需与 旧实现 同形。
pub(crate) fn sync_module_meta(root: &Path, reg: &Map<String, Value>, rel: &str) -> String {
    if rel.is_empty() {
        return "skipped:无路径".into();
    }
    let media = media_root(root);
    let Some(rel_path) = safe_rel(rel) else {
        return "skipped:越界".into();
    };
    let abs = media.join(&rel_path);
    if abs == media || !abs.starts_with(&media) {
        return "skipped:越界".into();
    }
    if !abs.exists() {
        return "skipped:文件不存在".into();
    }
    let Some(dir) = abs.parent() else {
        return "skipped:越界".into();
    };
    let binding = as_object(reg.get("bindings")).and_then(|b| b.get(rel));
    let author_name = author_name_of(
        reg,
        binding
            .and_then(Value::as_object)
            .and_then(|b| b.get("authorId")),
    );
    let mod_value = module_meta_of(reg, rel);

    let old = match read_work_meta(dir) {
        Some(v) => v,
        None => {
            let base = Path::new(rel)
                .file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| {
                    dir.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                });
            if let Err(e) = crate::admin::create_base_work_meta(
                dir,
                &base,
                crate::admin::neutral_module(),
                "",
            ) {
                return format!("error:{e}");
            }
            match read_work_meta(dir) {
                Some(v) => v,
                None => return "skipped:缺少身份牌".into(),
            }
        }
    };
    let prev = old.get("module").and_then(Value::as_object);
    let prev_classified = prev.and_then(|m| m.get("classified"));
    let same_classified = match prev_classified {
        Some(v) => v == &json!(mod_value.get("classified").cloned().unwrap_or(json!(false))),
        None => false,
    };
    let prev_shelves = prev
        .and_then(|m| m.get("shelves"))
        .filter(|v| js_truthy(v))
        .cloned()
        .unwrap_or_else(|| json!([]));
    let prev_category = prev
        .and_then(|m| m.get("category"))
        .filter(|v| js_truthy(v))
        .cloned()
        .unwrap_or(Value::Null);
    let mod_shelves = mod_value.get("shelves").cloned().unwrap_or_else(|| json!([]));
    let mod_category = mod_value.get("category").cloned().unwrap_or(Value::Null);
    let author_same = match &author_name {
        Some(name) => old.get("author").and_then(Value::as_str) == Some(name.as_str()),
        None => true,
    };
    let same = same_classified
        && serde_json::to_string(&prev_shelves).ok() == serde_json::to_string(&mod_shelves).ok()
        && serde_json::to_string(&prev_category).ok() == serde_json::to_string(&mod_category).ok()
        && author_same;
    if same {
        return "unchanged".into();
    }

    let mut patch = old;
    patch.insert("schema".into(), json!(WORK_META_SCHEMA));
    patch.insert("module".into(), mod_value);
    if let Some(name) = author_name {
        if patch.get("author").and_then(Value::as_str) != Some(name.as_str()) {
            patch.insert("author".into(), json!(name));
        }
    }
    match write_work_meta(dir, &patch) {
        Ok(()) => "updated".into(),
        Err(e) => format!("error:{e}"),
    }
}

/// 复刻 旧实现 `syncAllModuleMeta`：板块改名/删除后把每份 work.json 的 module 对齐。
pub(crate) fn sync_all_module_meta(root: &Path, reg: &Map<String, Value>) -> usize {
    let media = media_root(root);
    if !is_configured_dir(&media) {
        return 0;
    }
    let mut updated = 0usize;
    walk_module_meta(&media, "", reg, &mut updated);
    updated
}

pub(crate) fn walk_module_meta(dir: &Path, rel: &str, reg: &Map<String, Value>, updated: &mut usize) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e.filter_map(Result::ok).collect::<Vec<_>>(),
        Err(_) => return,
    };
    if let Some(meta) = read_work_meta(dir) {
        if let Some(module) = meta.get("module").and_then(Value::as_object) {
            let shelf_list = as_array(reg.get("shelves")).cloned().unwrap_or_default();
            let cat_list = as_array(reg.get("categories")).cloned().unwrap_or_default();

            let files = as_array(meta.get("files")).cloned().unwrap_or_default();
            let file_rel = files
                .first()
                .filter(|v| js_truthy(v))
                .map(|v| {
                    let name = js_string(v);
                    if rel.is_empty() {
                        name
                    } else {
                        format!("{rel}/{name}")
                    }
                })
                .unwrap_or_default();
            let binding = if file_rel.is_empty() {
                None
            } else {
                as_object(reg.get("bindings")).and_then(|b| b.get(&file_rel))
            };

            let mut in_shelves = Vec::new();
            if let Some(raw) = module.get("shelves").and_then(Value::as_array) {
                for s in raw {
                    let by_id = s.get("id").and_then(|id| shelf_list.iter().find(|x| x.get("id") == Some(id)));
                    let by_name = s
                        .get("name")
                        .and_then(|name| shelf_list.iter().find(|x| x.get("name") == Some(name)));
                    if let Some(shelf) = by_id.or(by_name) {
                        in_shelves.push(json!({
                            "id": shelf.get("id").cloned().unwrap_or(Value::Null),
                            "name": shelf.get("name").cloned().unwrap_or(Value::Null),
                        }));
                    }
                }
            }
            let cat = module
                .get("category")
                .filter(|v| js_truthy(v))
                .and_then(|c| {
                    let by_id = c
                        .get("id")
                        .and_then(|id| cat_list.iter().find(|x| x.get("id") == Some(id)));
                    let by_name = c
                        .get("name")
                        .and_then(|name| cat_list.iter().find(|x| x.get("name") == Some(name)));
                    by_id.or(by_name)
                })
                .map(|c| {
                    json!({
                        "id": c.get("id").cloned().unwrap_or(Value::Null),
                        "name": c.get("name").cloned().unwrap_or(Value::Null),
                    })
                });
            let mod_value = json!({
                "classified": !in_shelves.is_empty() || cat.is_some(),
                "shelves": in_shelves,
                "category": cat,
                "updatedAt": now_ms(),
            });

            let raw_shelves = module
                .get("shelves")
                .filter(|v| js_truthy(v))
                .cloned()
                .unwrap_or_else(|| json!([]));
            let raw_category = module
                .get("category")
                .filter(|v| js_truthy(v))
                .cloned()
                .unwrap_or(Value::Null);
            let before = json!({
                "c": module.get("classified").map(js_truthy).unwrap_or(false),
                "s": raw_shelves,
                "k": raw_category,
            });
            let after = json!({
                "c": mod_value.get("classified").cloned().unwrap_or(json!(false)),
                "s": mod_value.get("shelves").cloned().unwrap_or_else(|| json!([])),
                "k": mod_value.get("category").cloned().unwrap_or(Value::Null),
            });
            let changed = serde_json::to_string(&before).ok() != serde_json::to_string(&after).ok();

            let author_name = author_name_of(
                reg,
                binding
                    .and_then(Value::as_object)
                    .and_then(|b| b.get("authorId")),
            );
            let author_changed = author_name
                .as_ref()
                .map(|name| meta.get("author").and_then(Value::as_str) != Some(name.as_str()))
                .unwrap_or(false);

            if changed || author_changed {
                let mut patch = meta;
                patch.insert("schema".into(), json!(WORK_META_SCHEMA));
                patch.insert("module".into(), mod_value);
                if let Some(name) = author_name {
                    patch.insert("author".into(), json!(name));
                }
                if write_work_meta(dir, &patch).is_ok() {
                    *updated += 1;
                }
            }
        }
    }
    for entry in entries {
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        walk_module_meta(&entry.path(), &child_rel, reg, updated);
    }
}

pub(crate) fn write_alias_meta_for(root: &Path, reg: &Map<String, Value>, names: &[String]) {
    let list = as_array(reg.get("aliases")).cloned().unwrap_or_default();
    let mut seen = Vec::new();
    for nm in names.iter().filter(|n| !n.is_empty()) {
        if seen.contains(nm) {
            continue;
        }
        seen.push(nm.clone());
        let Some(dir) = author_dir_of(root, nm) else { continue };
        let main_of = list
            .iter()
            .find(|a| a.get("alt").and_then(Value::as_str) == Some(nm.as_str()))
            .and_then(|a| a.get("main"))
            .filter(|v| js_truthy(v))
            .map(js_string)
            .unwrap_or_default();
        let aliases: Vec<Value> = list
            .iter()
            .filter(|a| a.get("main").and_then(Value::as_str) == Some(nm.as_str()))
            .map(|a| {
                json!({
                    "name": a.get("alt").cloned().unwrap_or(Value::Null),
                    "since": a.get("createdAt").filter(|v| js_truthy(v)).cloned().unwrap_or(json!(0)),
                })
            })
            .collect();
        let patch = json!({
            "name": nm,
            "main": main_of,
            "aliases": aliases,
        });
        if let Value::Object(patch) = patch {
            let _ = write_author_meta(&dir, &patch);
        }
    }
}

// ---------------------------------------------------------------------------
// 路由：作者置顶
// ---------------------------------------------------------------------------

fn post_pins(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let id = js_trim(&js_str_or_empty(b.get("id")));
    if id.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "缺少作者标识" }));
    }
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let mut pins: Vec<String> = as_array(reg.get("pins"))
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let at = pins.iter().position(|x| x == &id);
    let want = match b.get("pinned") {
        None => at.is_none(),
        Some(Value::Bool(true)) => true,
        Some(_) => false,
    };
    if want && at.is_none() {
        pins.push(id);
    } else if !want {
        if let Some(i) = at {
            pins.remove(i);
        }
    }
    reg.insert("pins".into(), json!(pins));
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    Outcome::Handled(200, json!({ "ok": true, "pins": pins }))
}

// ---------------------------------------------------------------------------
// 路由：板块
// ---------------------------------------------------------------------------

const SHELF_NAME_RULE: &str = "板块名不能为空且不超过 40 字符";

fn post_shelf(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let name = js_trim(&js_str_or_empty(b.get("name")));
    if name.is_empty() || utf16_len(&name) > 40 {
        return Outcome::Handled(400, json!({ "ok": false, "reason": SHELF_NAME_RULE }));
    }
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let shelves = as_array(reg.get("shelves")).cloned().unwrap_or_default();
    if shelves
        .iter()
        .any(|s| s.get("name").and_then(Value::as_str) == Some(name.as_str()))
    {
        return Outcome::Handled(
            400,
            json!({ "ok": false, "reason": format!("已存在同名板块：{name}") }),
        );
    }
    let icon = b
        .get("icon")
        .and_then(Value::as_str)
        .filter(|s| SHELF_ICONS.contains(s))
        .unwrap_or(SHELF_ICONS[0]);
    let color = b
        .get("color")
        .and_then(Value::as_str)
        .filter(|s| SHELF_COLORS.contains(s))
        .unwrap_or(SHELF_COLORS[0]);
    let entity = json!({ "id": gen_id("sh"), "name": name, "icon": icon, "color": color });
    if let Some(arr) = reg.get_mut("shelves").and_then(Value::as_array_mut) {
        arr.push(entity.clone());
    }
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    Outcome::Handled(200, json!({ "ok": true, "entity": entity }))
}

fn post_shelf_order(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let ids: Vec<String> = b
        .get("ids")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(js_string).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "缺少顺序清单" }));
    }
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let shelves = as_array(reg.get("shelves")).cloned().unwrap_or_default();
    let mut next: Vec<Value> = Vec::new();
    for id in &ids {
        if let Some(s) = shelves.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str())) {
            if !next.iter().any(|n| n.get("id") == s.get("id")) {
                next.push(s.clone());
            }
        }
    }
    for s in &shelves {
        if !next.iter().any(|n| n.get("id") == s.get("id")) {
            next.push(s.clone());
        }
    }
    reg.insert("shelves".into(), Value::Array(next.clone()));
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    Outcome::Handled(200, json!({ "ok": true, "shelves": next }))
}

fn patch_shelf(root: &Path, path: &str, body: &[u8]) -> Outcome {
    let raw_id = path.rsplit('/').next().unwrap_or("");
    let id = if raw_id.contains('%') {
        percent_encoding::percent_decode_str(raw_id).decode_utf8_lossy().into_owned()
    } else {
        raw_id.to_string()
    };
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let shelves = match reg.get_mut("shelves").and_then(Value::as_array_mut) {
        Some(v) => v,
        None => return Outcome::Handled(400, json!({ "ok": false, "reason": "板块不存在" })),
    };
    let Some(idx) = shelves
        .iter()
        .position(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str()))
    else {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "板块不存在" }));
    };

    let name = js_trim(&js_str_or_empty(b.get("name")));
    if name.is_empty() || utf16_len(&name) > 40 {
        return Outcome::Handled(400, json!({ "ok": false, "reason": SHELF_NAME_RULE }));
    }
    if let Some(obj) = shelves[idx].as_object_mut() {
        obj.remove("auto");
    }
    if shelves.iter().enumerate().any(|(i, s)| {
        i != idx && s.get("name").and_then(Value::as_str) == Some(name.as_str())
    }) {
        return Outcome::Handled(
            400,
            json!({ "ok": false, "reason": format!("已存在同名板块：{name}") }),
        );
    }
    let icon = b
        .get("icon")
        .and_then(Value::as_str)
        .filter(|s| SHELF_ICONS.contains(s));
    let color = b
        .get("color")
        .and_then(Value::as_str)
        .filter(|s| SHELF_COLORS.contains(s));
    if let Some(obj) = shelves[idx].as_object_mut() {
        obj.insert("name".into(), json!(name));
        if let Some(icon) = icon {
            obj.insert("icon".into(), json!(icon));
        }
        if let Some(color) = color {
            obj.insert("color".into(), json!(color));
        }
    }
    let entity = shelves[idx].clone();
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    // 与 旧实现 一致：同步失败不阻断改名，也不把失败错误码回给前端。
    let _ = sync_all_module_meta(root, &reg);
    Outcome::Handled(200, json!({ "ok": true, "entity": entity }))
}

// ---------------------------------------------------------------------------
// 路由：作品归属
// ---------------------------------------------------------------------------

pub(crate) fn binding_of<'a>(reg: &'a Map<String, Value>, rel: &str) -> Option<&'a Map<String, Value>> {
    as_object(reg.get("bindings"))
        .and_then(|b| b.get(rel))
        .and_then(Value::as_object)
}

pub(crate) fn truthy_field(obj: Option<&Map<String, Value>>, key: &str) -> Option<Value> {
    obj.and_then(|o| o.get(key)).filter(|v| js_truthy(v)).cloned()
}

fn post_binding(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let rel = js_str_or_empty(b.get("rel"));
    if rel.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "缺少文件路径" }));
    }
    // 作品缺身份牌时先补建（旧实现 会在这里创建基础身份牌）。
    if let Err(e) = ensure_base_meta(root, &rel) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": format!("补建身份牌失败：{e}") }));
    }
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let prev = binding_of(&reg, &rel).cloned().unwrap_or_default();

    let author_id = if b.contains_key("authorId") {
        truthy_field(Some(&b), "authorId")
    } else {
        truthy_field(Some(&prev), "authorId")
    };
    let category_id = if b.contains_key("categoryId") {
        truthy_field(Some(&b), "categoryId")
    } else {
        truthy_field(Some(&prev), "categoryId")
    };

    let shelves: Vec<Value> = if b.contains_key("shelves") {
        let Some(raw) = b.get("shelves").and_then(Value::as_array) else {
            return Outcome::Handled(400, json!({ "ok": false, "reason": "板块参数格式错误" }));
        };
        let mut want: Vec<Value> = raw
            .iter()
            .filter(|v| js_truthy(v))
            .map(|v| json!(js_string(v)))
            .collect();
        for sid in &want {
            let known = as_array(reg.get("shelves"))
                .map(|list| list.iter().any(|s| s.get("id") == Some(sid)))
                .unwrap_or(false);
            if !known {
                return Outcome::Handled(400, json!({ "ok": false, "reason": "板块不存在" }));
            }
        }
        let mut dedup: Vec<Value> = Vec::new();
        for sid in want.drain(..) {
            if !dedup.contains(&sid) {
                dedup.push(sid);
            }
        }
        dedup
    } else {
        prev.get("shelves")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };

    if let Some(v) = &author_id {
        let exists = as_array(reg.get("authors"))
            .map(|list| list.iter().any(|a| a.get("id") == Some(v)))
            .unwrap_or(false);
        if !exists {
            return Outcome::Handled(400, json!({ "ok": false, "reason": "作者不存在" }));
        }
    }
    if let Some(v) = &category_id {
        let exists = as_array(reg.get("categories"))
            .map(|list| list.iter().any(|c| c.get("id") == Some(v)))
            .unwrap_or(false);
        if !exists {
            return Outcome::Handled(400, json!({ "ok": false, "reason": "类别不存在" }));
        }
    }

    let mut next = Map::new();
    next.insert("authorId".into(), author_id.clone().unwrap_or(Value::Null));
    next.insert("categoryId".into(), category_id.clone().unwrap_or(Value::Null));
    if !shelves.is_empty() {
        next.insert("shelves".into(), Value::Array(shelves.clone()));
        let prev_added = prev.get("added").and_then(Value::as_object).cloned().unwrap_or_default();
        let now = now_ms();
        let mut added = Map::new();
        for sid in &shelves {
            let key = js_string(sid);
            let value = match prev_added.get(&key) {
                Some(v) if v.is_number() => v.clone(),
                _ => json!(now),
            };
            added.insert(key, value);
        }
        next.insert("added".into(), Value::Object(added));
    }

    if next.get("authorId").map(|v| !js_truthy(v)).unwrap_or(true)
        && next.get("categoryId").map(|v| !js_truthy(v)).unwrap_or(true)
        && !next.contains_key("shelves")
    {
        if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
            bindings.remove(&rel);
        }
    } else if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
        bindings.insert(rel.clone(), Value::Object(next));
    }
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    let meta_synced = sync_module_meta(root, &reg, &rel);
    let saved = match load_registry(root) {
        Ok(fresh) => binding_of(&fresh, &rel).cloned(),
        Err(_) => binding_of(&reg, &rel).cloned(),
    };
    Outcome::Handled(
        200,
        json!({
            "ok": true,
            "metaSynced": meta_synced,
            "binding": saved.map(Value::Object).unwrap_or(Value::Null),
            "savedAt": now_ms(),
        }),
    )
}

fn post_bindings_bulk(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let items = b.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    if items.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "没有要更新的作品" }));
    }
    // 任一作品缺身份牌时先补建（旧实现 会补建，字段口径一致）。
    for it in &items {
        let rel = js_str_or_empty(it.get("rel"));
        if !rel.is_empty() {
            if let Err(e) = ensure_base_meta(root, &rel) {
                return Outcome::Handled(500, json!({ "ok": false, "reason": format!("补建身份牌失败：{e}") }));
            }
        }
    }
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let known: Vec<String> = as_array(reg.get("shelves"))
        .map(|list| {
            list.iter()
                .filter_map(|s| s.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let now = now_ms();
    let mut updated = 0usize;
    let mut skipped = 0usize;

    for it in &items {
        let Some(obj) = it.as_object() else {
            skipped += 1;
            continue;
        };
        let rel = js_str_or_empty(obj.get("rel"));
        if rel.is_empty() {
            skipped += 1;
            continue;
        }
        let wanted: Vec<String> = obj
            .get("shelves")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter(|v| js_truthy(v)).map(js_string).collect())
            .unwrap_or_default();
        if wanted.iter().any(|sid| !known.contains(sid)) {
            skipped += 1;
            continue;
        }
        let mut shelves: Vec<String> = Vec::new();
        for sid in wanted {
            if !shelves.contains(&sid) {
                shelves.push(sid);
            }
        }
        let prev = binding_of(&reg, &rel).cloned().unwrap_or_default();
        let prev_added = prev.get("added").and_then(Value::as_object).cloned().unwrap_or_default();
        let author_id = truthy_field(Some(&prev), "authorId");
        let category_id = truthy_field(Some(&prev), "categoryId");
        let mut next = Map::new();
        next.insert("authorId".into(), author_id.unwrap_or(Value::Null));
        next.insert("categoryId".into(), category_id.unwrap_or(Value::Null));
        if !shelves.is_empty() {
            next.insert("shelves".into(), json!(shelves.clone()));
            let mut added = Map::new();
            for sid in &shelves {
                let value = match prev_added.get(sid) {
                    Some(v) if v.is_number() => v.clone(),
                    _ => json!(now),
                };
                added.insert(sid.clone(), value);
            }
            next.insert("added".into(), Value::Object(added));
        }
        let empty = next.get("authorId").map(|v| !js_truthy(v)).unwrap_or(true)
            && next.get("categoryId").map(|v| !js_truthy(v)).unwrap_or(true)
            && !next.contains_key("shelves");
        if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
            if empty {
                bindings.remove(&rel);
            } else {
                bindings.insert(rel, Value::Object(next));
            }
        }
        updated += 1;
    }
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    // 旧实现 对 items 里每个非空 rel 都调用 syncModuleMeta（含被跳过的条目）。
    let mut meta_synced = 0usize;
    for it in &items {
        let rel = js_str_or_empty(it.get("rel"));
        if rel.is_empty() {
            continue;
        }
        if !sync_module_meta(root, &reg, &rel).is_empty() {
            meta_synced += 1;
        }
    }
    let bindings = reg.get("bindings").cloned().unwrap_or_else(|| json!({}));
    Outcome::Handled(
        200,
        json!({
            "ok": true,
            "updated": updated,
            "metaSynced": meta_synced,
            "skipped": skipped,
            "bindings": bindings,
            "savedAt": now_ms(),
        }),
    )
}

// ---------------------------------------------------------------------------
// 路由：作者资料
// ---------------------------------------------------------------------------

fn post_profile(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let key = js_str_or_empty(b.get("key"));
    if key.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "缺少作者标识" }));
    }
    let profile = json!({
        "douyinId": js_trim(&js_str_or_empty(b.get("douyinId"))),
        "douyinUrl": js_trim(&js_str_or_empty(b.get("douyinUrl"))),
        "note": js_trim(&js_str_or_empty(b.get("note"))),
    });
    let empty = ["douyinId", "douyinUrl", "note"]
        .iter()
        .all(|k| profile.get(k).and_then(Value::as_str).unwrap_or("").is_empty());
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    if let Some(profiles) = reg.get_mut("profiles").and_then(Value::as_object_mut) {
        if empty {
            profiles.remove(&key);
        } else {
            profiles.insert(key.clone(), profile.clone());
        }
    }
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }

    // 11-11：资料同时写进作者目录的 author.json（目录不存在时只存登记表）。
    let mut meta_saved = false;
    if let Some(name) = key.strip_prefix("name:") {
        if let Some(dir) = author_dir_of(root, name) {
            let patch = json!({
                "name": name,
                "douyinId": profile.get("douyinId").cloned().unwrap_or(json!("")),
                "douyinUrl": profile.get("douyinUrl").cloned().unwrap_or(json!("")),
                "note": profile.get("note").cloned().unwrap_or(json!("")),
            });
            if let Value::Object(patch) = patch {
                if write_author_meta(&dir, &patch).is_ok() {
                    meta_saved = true;
                }
            }
        }
    }
    Outcome::Handled(
        200,
        json!({ "ok": true, "profile": profile, "metaSaved": meta_saved }),
    )
}

// ---------------------------------------------------------------------------
// 路由：大小号别名
// ---------------------------------------------------------------------------

fn post_alias(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let main = js_trim(&js_str_or_empty(b.get("main")));
    let alt = js_trim(&js_str_or_empty(b.get("alt")));
    if main.is_empty() || alt.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "主号与小号都要填" }));
    }
    if main == alt {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "主号与小号不能是同一个" }));
    }
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let mut list = as_array(reg.get("aliases")).cloned().unwrap_or_default();
    let has = |m: &str, a: &str| {
        list.iter().any(|x| {
            x.get("main").and_then(Value::as_str) == Some(m)
                && x.get("alt").and_then(Value::as_str) == Some(a)
        })
    };
    if has(&main, &alt) {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "这两个账号已经关联过了" }));
    }
    if list.iter().any(|x| x.get("alt").and_then(Value::as_str) == Some(alt.as_str())) {
        return Outcome::Handled(
            400,
            json!({ "ok": false, "reason": format!("「{alt}」已经关联到别的账号上了，请先解除") }),
        );
    }
    if list.iter().any(|x| x.get("alt").and_then(Value::as_str) == Some(main.as_str())) {
        return Outcome::Handled(
            400,
            json!({ "ok": false, "reason": format!("「{main}」自己是别人的小号，不能当主号") }),
        );
    }
    let entity = json!({
        "id": gen_id("al"),
        "main": main.clone(),
        "alt": alt.clone(),
        "createdAt": now_ms(),
    });
    list.push(entity.clone());
    reg.insert("aliases".into(), Value::Array(list.clone()));
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    write_alias_meta_for(root, &reg, &[main, alt]);
    Outcome::Handled(200, json!({ "ok": true, "alias": entity, "aliases": list }))
}

fn delete_alias(root: &Path, path: &str) -> Outcome {
    let raw_id = path.rsplit('/').next().unwrap_or("");
    let id = if raw_id.contains('%') {
        percent_encoding::percent_decode_str(raw_id).decode_utf8_lossy().into_owned()
    } else {
        raw_id.to_string()
    };
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let mut list = as_array(reg.get("aliases")).cloned().unwrap_or_default();
    let Some(idx) = list
        .iter()
        .position(|a| a.get("id").and_then(Value::as_str) == Some(id.as_str()))
    else {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "关联不存在" }));
    };
    let removed = list.remove(idx);
    reg.insert("aliases".into(), Value::Array(list.clone()));
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    let names: Vec<String> = ["main", "alt"]
        .iter()
        .filter_map(|k| removed.get(*k).and_then(Value::as_str).map(str::to_string))
        .collect();
    write_alias_meta_for(root, &reg, &names);
    Outcome::Handled(200, json!({ "ok": true, "aliases": list }))
}

fn post_alias_switch_main(root: &Path, body: &[u8]) -> Outcome {
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let main = js_trim(&js_str_or_empty(b.get("main")));
    let alt = js_trim(&js_str_or_empty(b.get("alt")));
    if main.is_empty() || alt.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "主号与小号都要填" }));
    }
    if main == alt {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "不能和自己换主次" }));
    }
    let mut reg = match load_registry(root) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(500, json!({ "ok": false, "reason": e })),
    };
    let list = as_array(reg.get("aliases")).cloned().unwrap_or_default();
    let linked = list.iter().any(|a| {
        a.get("main").and_then(Value::as_str) == Some(main.as_str())
            && a.get("alt").and_then(Value::as_str) == Some(alt.as_str())
    });
    if !linked {
        return Outcome::Handled(
            400,
            json!({ "ok": false, "reason": "这两个账号还没有关联，先关联再换主次" }),
        );
    }
    let others: Vec<String> = list
        .iter()
        .filter(|a| {
            a.get("main").and_then(Value::as_str) == Some(main.as_str())
                && a.get("alt").and_then(Value::as_str) != Some(alt.as_str())
        })
        .filter_map(|a| a.get("alt").and_then(Value::as_str).map(str::to_string))
        .collect();
    let mut next: Vec<Value> = list
        .iter()
        .filter(|a| a.get("main").and_then(Value::as_str) != Some(main.as_str()))
        .cloned()
        .collect();
    next.push(json!({
        "id": gen_id("al"),
        "main": alt.clone(),
        "alt": main.clone(),
        "createdAt": now_ms(),
    }));
    for n in others {
        next.push(json!({
            "id": gen_id("al"),
            "main": alt.clone(),
            "alt": n,
            "createdAt": now_ms(),
        }));
    }
    reg.insert("aliases".into(), Value::Array(next.clone()));
    if let Err(e) = save_registry(root, &reg) {
        return Outcome::Handled(500, json!({ "ok": false, "reason": e }));
    }
    let mut names = Vec::new();
    for a in &next {
        for k in ["main", "alt"] {
            if let Some(s) = a.get(k).and_then(Value::as_str) {
                names.push(s.to_string());
            }
        }
    }
    write_alias_meta_for(root, &reg, &names);
    Outcome::Handled(200, json!({ "ok": true, "aliases": next }))
}

// ---------------------------------------------------------------------------
// 路由：作品置顶（写 work.json 的 pinnedAt）
// ---------------------------------------------------------------------------

fn post_work_pin(root: &Path, body: &[u8]) -> Outcome {
    let media = media_root(root);
    if !is_configured_dir(&media) {
        return Outcome::Handled(
            400,
            json!({ "ok": false, "reason": "未配置有效的媒体目录" }),
        );
    }
    let b = match parse(body) {
        Ok(v) => v,
        Err(e) => return Outcome::Handled(e.0, e.1),
    };
    let rel = js_str_or_empty(b.get("rel"));
    let want = !matches!(b.get("pinned"), Some(Value::Bool(false)));
    if rel.is_empty() {
        return Outcome::Handled(400, json!({ "ok": false, "reason": "缺少作品路径" }));
    }
    let norm = rel.replace('\\', "/");
    let Some(cut) = norm.rfind('/') else {
        return Outcome::Handled(
            400,
            json!({
                "ok": false,
                "reason": "这件作品直接放在媒体根，没有独立目录；先用「整理文件」归档再置顶",
            }),
        );
    };
    let dir_rel = &norm[..cut];
    let base = &norm[cut + 1..];
    let Some(rel_path) = safe_rel(dir_rel) else {
        return Outcome::Handled(
            404,
            json!({ "ok": false, "reason": "找不到这件作品（请重新扫描后再试）" }),
        );
    };
    let dir_abs = media.join(&rel_path);
    if dir_abs != media && !dir_abs.starts_with(&media) {
        return Outcome::Handled(
            404,
            json!({ "ok": false, "reason": "找不到这件作品（请重新扫描后再试）" }),
        );
    }
    let entries = match fs::read_dir(&dir_abs) {
        Ok(e) => e.filter_map(Result::ok).collect::<Vec<_>>(),
        Err(_) => {
            return Outcome::Handled(
                404,
                json!({ "ok": false, "reason": "找不到这件作品（请重新扫描后再试）" }),
            )
        }
    };
    let mut names = std::collections::HashSet::new();
    let mut files = Vec::new();
    for entry in &entries {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == WORK_META_FILE {
            continue;
        }
        names.insert(name.clone());
        files.push(name);
    }
    if is_duplicate_copy(base, &names) {
        return Outcome::Handled(
            404,
            json!({ "ok": false, "reason": "找不到这件作品（请重新扫描后再试）" }),
        );
    }
    let mut cores = std::collections::HashSet::new();
    for name in &files {
        if is_attach_audio(name) || is_duplicate_copy(name, &names) {
            continue;
        }
        cores.insert(get_core_name(name));
    }
    if cores.len() != 1 {
        return Outcome::Handled(
            400,
            json!({
                "ok": false,
                "reason": "这个目录里还有别的作品（散装），置顶会把它们一起钉上来；先用「整理文件」归档再置顶",
            }),
        );
    }
    if !dir_abs.is_dir() {
        return Outcome::Handled(
            400,
            json!({ "ok": false, "reason": format!("作品目录不存在：{dir_rel}") }),
        );
    }
    let pinned_at = if want { now_ms() } else { 0 };
    let mut meta = read_work_meta(&dir_abs).unwrap_or_default();
    meta.insert("schema".into(), json!(WORK_META_SCHEMA));
    meta.insert("pinnedAt".into(), json!(pinned_at));
    meta.insert("updatedAt".into(), json!(now_ms()));
    if let Err(e) = write_work_meta(&dir_abs, &meta) {
        return Outcome::Handled(
            500,
            json!({ "ok": false, "reason": format!("写入身份牌失败：{e}") }),
        );
    }
    Outcome::Handled(200, json!({ "ok": true, "pinnedAt": pinned_at, "rel": rel }))
}

// ---------------------------------------------------------------------------
// 测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("lumen-writes-{tag}-{}-{nonce}", std::process::id()))
    }

    fn fixture(tag: &str) -> PathBuf {
        let root = unique_dir(tag);
        std::fs::create_dir_all(root.join("server")).unwrap();
        std::fs::create_dir_all(root.join("media")).unwrap();
        std::fs::write(
            root.join("server").join("config.json"),
            r#"{"port":8765,"mediaDir":"media","openBrowser":false}"#,
        )
        .unwrap();
        let shelf = json!({"id":"sh_test","name":"测试板块","icon":"fa-heart","color":"#fe2c55"});
        std::fs::write(
            root.join("server").join("data.json"),
            serde_json::to_string_pretty(&json!({
                "authors": [{"id":"name:Alice","name":"Alice"}],
                "categories": [],
                "bindings": {},
                "profiles": {},
                "shelves": [shelf],
                "aliases": [],
                "pins": [],
                "authorGroups": [],
                "authorGroupOf": {}
            }))
            .unwrap(),
        )
        .unwrap();
        // 作者目录 + 作品目录 + 身份牌
        let author_dir = root.join("media").join("Alice");
        let work_dir = author_dir.join("2026-01-01 10.00.00-视频-Alice-测试作品");
        std::fs::create_dir_all(&work_dir).unwrap();
        std::fs::write(work_dir.join("2026-01-01 10.00.00-视频-Alice-测试作品.mp4"), b"x").unwrap();
        std::fs::write(
            work_dir.join(WORK_META_FILE),
            serde_json::to_string_pretty(&json!({
                "schema": 3,
                "id": "w_test",
                "title": "测试作品",
                "author": "Alice",
                "files": ["2026-01-01 10.00.00-视频-Alice-测试作品.mp4"],
                "shelves": [],
                "module": {"classified": false, "shelves": [], "category": null, "updatedAt": 1}
            }))
            .unwrap(),
        )
        .unwrap();
        root
    }

    fn read_reg(root: &Path) -> Map<String, Value> {
        load_registry(root).unwrap()
    }

    fn handled(o: Outcome) -> (u16, Value) {
        match o {
            Outcome::Handled(s, v) => (s, v),
            Outcome::Fallback => panic!("unexpected fallback"),
        }
    }

    #[test]
    fn core_name_matches_legacy() {
        assert_eq!(get_core_name("2026-01-01 10.00.00-视频-Alice-作品_1.mp4"), "2026-01-01 10.00.00-视频-Alice-作品");
        assert_eq!(get_core_name("2026-09-26 20.23.09-实况-小蜜-_1.mp4"), "2026-09-26 20.23.09-实况-小蜜");
        assert_eq!(get_core_name("no-ext"), "no-ext");
    }

    #[test]
    fn safe_name_matches_legacy_rules() {
        assert_eq!(safe_name("a/b:c*?", None), "abc");
        assert_eq!(safe_name("  .x.  ", None), ".x");
        assert_eq!(safe_name("", None), "_");
        let long = "作".repeat(120);
        let s = safe_name(&long, Some(100));
        assert_eq!(utf16_len(&s), 100);
        assert!(s.contains('_'));
    }

    #[test]
    fn shelf_create_update_and_order() {
        let root = fixture("shelves");
        let (status, body) = handled(post_shelf(&root, r##"{"name":"新板块","icon":"fa-heart","color":"#fe2c55"}"##.as_bytes()));
        assert_eq!(status, 200);
        let new_id = body.get("entity").and_then(|e| e.get("id")).and_then(Value::as_str).unwrap().to_string();
        assert!(new_id.starts_with("sh_"));

        let (status, _) = handled(post_shelf(&root, r#"{"name":"新板块"}"#.as_bytes()));
        assert_eq!(status, 400);

        let path = format!("/api/shelves/{new_id}");
        let (status, body) = handled(patch_shelf(&root, &path, r#"{"name":"改名板块","icon":"fa-moon"}"#.as_bytes()));
        assert_eq!(status, 200);
        assert_eq!(body.get("entity").and_then(|e| e.get("name")).and_then(Value::as_str), Some("改名板块"));

        let ids = format!(r#"{{"ids":["{new_id}","sh_test"]}}"#);
        let (status, body) = handled(post_shelf_order(&root, ids.as_bytes()));
        assert_eq!(status, 200);
        assert_eq!(
            body.get("shelves").and_then(Value::as_array).and_then(|a| a.first()).and_then(|s| s.get("id")).and_then(Value::as_str),
            Some(new_id.as_str())
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn binding_writes_registry_and_work_meta() {
        let root = fixture("binding");
        let rel = "Alice/2026-01-01 10.00.00-视频-Alice-测试作品/2026-01-01 10.00.00-视频-Alice-测试作品.mp4";
        let payload = format!(r#"{{"rel":"{}","shelves":["sh_test"]}}"#, rel);
        let (status, body) = handled(post_binding(&root, payload.as_bytes()));
        assert_eq!(status, 200);
        assert_eq!(body.get("metaSynced").and_then(Value::as_str), Some("updated"));
        let reg = read_reg(&root);
        let b = reg.get("bindings").and_then(|v| v.get(rel)).and_then(Value::as_object).unwrap();
        assert_eq!(b.get("shelves").unwrap(), &json!(["sh_test"]));
        let work_dir = root.join("media/Alice/2026-01-01 10.00.00-视频-Alice-测试作品");
        let meta = read_work_meta(&work_dir).unwrap();
        let shelves = meta.get("module").and_then(|m| m.get("shelves")).and_then(Value::as_array).unwrap();
        assert_eq!(shelves.first().and_then(|s| s.get("name")).and_then(Value::as_str), Some("测试板块"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn aliases_write_author_meta_and_switch_main() {
        let root = fixture("alias");
        let (status, _) = handled(post_alias(&root, br#"{"main":"Alice","alt":"AliceAlt"}"#));
        assert_eq!(status, 200);
        let alice = read_author_meta(&root.join("media/Alice")).unwrap();
        assert_eq!(alice.get("aliases").and_then(Value::as_array).map(|a| a.len()), Some(1));
        let (status, body) = handled(post_alias_switch_main(&root, br#"{"main":"Alice","alt":"AliceAlt"}"#));
        assert_eq!(status, 200);
        let aliases = body.get("aliases").and_then(Value::as_array).unwrap();
        assert_eq!(aliases[0].get("main").and_then(Value::as_str), Some("AliceAlt"));
        let (status, body) = handled(delete_alias(
            &root,
            aliases[0].get("id").and_then(Value::as_str).map(|id| format!("/api/aliases/{id}")).unwrap().as_str(),
        ));
        assert_eq!(status, 200);
        assert_eq!(body.get("aliases").and_then(Value::as_array).map(|a| a.len()), Some(0));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn work_pin_requires_exclusive_dir() {
        let root = fixture("workpin");
        let rel = "Alice/2026-01-01 10.00.00-视频-Alice-测试作品/2026-01-01 10.00.00-视频-Alice-测试作品.mp4";
        let payload = format!(r#"{{"rel":"{}","pinned":true}}"#, rel);
        let (status, body) = handled(post_work_pin(&root, payload.as_bytes()));
        assert_eq!(status, 200);
        assert!(body.get("pinnedAt").and_then(Value::as_u64).unwrap() > 0);
        let meta = read_work_meta(&root.join("media/Alice/2026-01-01 10.00.00-视频-Alice-测试作品")).unwrap();
        assert!(meta.get("pinnedAt").and_then(Value::as_u64).unwrap() > 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn corrupt_registry_is_not_overwritten() {
        let root = fixture("corrupt");
        std::fs::write(registry_path(&root), "{ not json").unwrap();
        let (status, body) = handled(post_pins(&root, br#"{"id":"name:Alice"}"#));
        assert_eq!(status, 500);
        assert!(body.get("reason").and_then(Value::as_str).unwrap().contains("解析失败"));
        assert_eq!(std::fs::read_to_string(registry_path(&root)).unwrap(), "{ not json");
        let _ = std::fs::remove_dir_all(root);
    }
}
