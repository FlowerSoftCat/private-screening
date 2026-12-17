//! 作品库扫描：归档计划、单作品定位、重复文件清单、文件归类分组。
//!
//! 逐字对齐网页版 `server/server.js` 的 `buildArchivePlan` / `locateWorkByRel` /
//! `collectLibrary` / `findClassifyGroups`（包括字段名、默认值与排序口径），
//! 这样 Rust 接管后 `data.json`、`work.json` 与前端拿到的数据结构都不变。
//!
//! 这里只做**只读扫描**；任何写盘动作都在 `writes.rs` / `admin.rs` 里。

use crate::writes::{
    get_core_name, is_attach_audio, is_duplicate_copy, js_string, js_trim, js_truthy,
    read_work_meta, safe_name,
};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "jfif", "png", "webp", "gif", "bmp", "heic", "avif"];
const VIDEO_EXTS: &[&str] = &["mp4", "mov", "m4v", "webm", "mkv", "avi", "flv", "wmv", "ts", "3gp"];

pub fn is_media_ext(ext: &str) -> bool {
    let e = ext.to_ascii_lowercase();
    IMAGE_EXTS.contains(&e.as_str()) || VIDEO_EXTS.contains(&e.as_str())
}

fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn file_size(md: &fs::Metadata) -> u64 {
    md.len()
}

fn mtime_ms(md: &fs::Metadata) -> u64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn birth_ms(md: &fs::Metadata) -> u64 {
    md.created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dir_of_rel(rel: &str) -> String {
    rel.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// 抖音文件名解析（与 server/lib/media-name.js 一致）
// ---------------------------------------------------------------------------

pub fn parse_media_name(filename: &str) -> Option<Value> {
    parse_core_name(&get_core_name(filename))
}

/// 解析已经是「核心名」的输入（不含扩展名）。
///
/// `get_core_name` 会按最后一个点剥扩展名；核心名里的时间 `12.00.00` 也带点，
/// 若对核心名再调一次 `parse_media_name`，会从 `12.00` 处截断、连带丢掉作者。
/// 建牌/归档拿到的正是这种核心名，所以这里只收尾（图册序号与末尾分隔符），
/// 不再剥扩展名。
fn is_media_type_tag(tag: &str) -> bool {
    matches!(
        tag.to_lowercase().as_str(),
        "视频" | "图集" | "实况" | "音频" | "图片" | "图文" | "video" | "photo" | "live" | "image"
    )
}

pub(crate) fn parse_core_name(name: &str) -> Option<Value> {
    let mut core = name;
    if let Some(i) = name.rfind('_') {
        let tail = &name[i + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            core = &name[..i];
        }
    }
    let trimmed = core.trim_end_matches(|c: char| c == '-' || c == '_' || c.is_whitespace());
    let core = if trimmed.is_empty() { core } else { trimmed };
    // ^(\d{4}-\d{2}-\d{2}) (\d{2}\.\d{2}\.\d{2})-([^-]+)-([^-]+)(?:-(.*))?$
    let (date, rest) = core.split_once(' ')?;
    let db = date.as_bytes();
    if db.len() != 10
        || db[4] != b'-'
        || db[7] != b'-'
        || !db.iter().enumerate().all(|(i, b)| matches!(i, 4 | 7) || b.is_ascii_digit())
    {
        return None;
    }
    let (time, rest) = rest.split_once('-')?;
    let tb = time.as_bytes();
    if tb.len() != 8
        || tb[2] != b'.'
        || tb[5] != b'.'
        || !tb.iter().enumerate().all(|(i, b)| matches!(i, 2 | 5) || b.is_ascii_digit())
    {
        return None;
    }
    let (first, after_first) = rest.split_once('-')?;
    // 抖音文件名不一定有「视频/图集/实况」类型段；不能把任意第一段都当类型，
    // 否则 2026-12-09 10.00.00-陈述-作品 会把作者识别成「作品」。
    let type_tag = if is_media_type_tag(first.trim()) { first.trim() } else { "" };
    let author_part = if type_tag.is_empty() { rest } else { after_first };
    // 连续分隔符：2026-12-08 11.08.34-视频---187-回复@某人...
    let author_part = author_part.trim_start_matches('-');
    if author_part.is_empty() {
        return None;
    }
    let (author, caption) = match author_part.split_once('-') {
        Some((a, c)) => (a, Some(c)),
        None => (author_part, None),
    };
    if author.trim().is_empty() {
        return None;
    }
    Some(json!({
        "date": date,
        "time": time,
        "typeTag": type_tag.trim(),
        "author": author.trim(),
        "caption": caption.unwrap_or("").trim(),
    }))
}

/// 作品名：优先文案；没有文案时退回「日期 时间-类型」。
#[cfg(test)]
mod tests {
    use super::parse_media_name;

    #[test]
    fn parses_repeated_separator_author() {
        let parsed = parse_media_name(
            "2026-12-08 11.08.34-视频---187-回复@财神孙女儿的评论 很多宝宝.mp4",
        )
        .expect("filename should parse");
        assert_eq!(parsed.get("author").and_then(|v| v.as_str()), Some("187"));
        assert!(parsed
            .get("caption")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .starts_with("回复@"));
    }

    #[test]
    fn parses_author_without_type_tag() {
        let parsed = parse_media_name("2026-12-09 10.00.00-陈述-新作品.mp4").unwrap();
        assert_eq!(parsed.get("author").and_then(|v| v.as_str()), Some("陈述"));
        assert_eq!(parsed.get("typeTag").and_then(|v| v.as_str()), Some(""));
        assert_eq!(parsed.get("caption").and_then(|v| v.as_str()), Some("新作品"));
    }

    #[test]
    fn keeps_normal_filename_parsing() {
        let parsed = parse_media_name("2026-12-09 14.00.00-视频-Alice-测试作品.mp4").unwrap();
        assert_eq!(parsed.get("author").and_then(|v| v.as_str()), Some("Alice"));
        assert_eq!(parsed.get("caption").and_then(|v| v.as_str()), Some("测试作品"));
    }
}

pub fn work_name_of(parsed: &Value) -> String {
    let cap = parsed
        .get("caption")
        .and_then(Value::as_str)
        .map(|s| {
            let mut s = s.to_string();
            if let Some(i) = s.rfind('_') {
                if s[i + 1..].chars().all(|c| c.is_ascii_digit()) && i + 1 < s.len() {
                    s.truncate(i);
                }
            }
            s.trim().to_string()
        })
        .unwrap_or_default();
    if !cap.is_empty() {
        return cap;
    }
    let stamp = [parsed.get("date"), parsed.get("time")]
        .iter()
        .filter_map(|v| v.and_then(Value::as_str).filter(|s| !s.is_empty()))
        .collect::<Vec<_>>()
        .join(" ");
    let typ = parsed.get("typeTag").and_then(Value::as_str).unwrap_or("");
    let out = if typ.is_empty() { stamp } else { format!("{stamp}-{typ}") };
    let out = out.trim().to_string();
    if out.is_empty() {
        parsed.get("author").and_then(Value::as_str).unwrap_or("").trim().to_string()
    } else {
        out
    }
}

// ---------------------------------------------------------------------------
// 附属音频（BGM）
// ---------------------------------------------------------------------------

/// 扫描作品文件夹里的附属音频（排除作品本体文件名）。
pub fn scan_attach_audio(dir: &Path, exclude: &[String]) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else { return out };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == crate::writes::WORK_META_FILE {
            continue;
        }
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        if exclude.iter().any(|x| x == &name) {
            continue;
        }
        if !is_attach_audio(&name) {
            continue;
        }
        let stem = Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| name.clone());
        out.push(json!({ "file": name, "title": stem, "kind": "bgm" }));
    }
    out.sort_by(|a, b| {
        a.get("file").and_then(Value::as_str).unwrap_or("")
            .cmp(b.get("file").and_then(Value::as_str).unwrap_or(""))
    });
    out
}

fn is_lib_audio(a: &Value) -> bool {
    a.get("lib").map(js_truthy).unwrap_or(false) || a.get("ref").map(js_truthy).unwrap_or(false)
}

fn audio_key(a: &Value) -> String {
    if is_lib_audio(a) {
        format!(
            "ref:{}",
            a.get("ref")
                .or_else(|| a.get("file"))
                .and_then(Value::as_str)
                .unwrap_or("")
        )
    } else {
        format!("file:{}", a.get("file").and_then(Value::as_str).unwrap_or(""))
    }
}

/// 合并已有 audio[] 与扫描结果：库引用无条件保留，本地条目按 alive 过滤。
pub fn merge_audio<F>(existing: Option<&Value>, scanned: &[Value], alive: Option<F>) -> Vec<Value>
where
    F: Fn(&Value) -> bool,
{
    let mut map: Vec<(String, Value)> = Vec::new();
    if let Some(arr) = existing.and_then(Value::as_array) {
        for a in arr {
            if a.is_null() {
                continue;
            }
            if is_lib_audio(a) {
                if a.get("ref").map(js_truthy).unwrap_or(false)
                    || a.get("file").map(js_truthy).unwrap_or(false)
                {
                    map.push((audio_key(a), a.clone()));
                }
                continue;
            }
            if !a.get("file").map(js_truthy).unwrap_or(false) {
                continue;
            }
            if alive.as_ref().map(|f| f(a)).unwrap_or(true) {
                map.push((audio_key(a), a.clone()));
            }
        }
    }
    for a in scanned {
        if is_lib_audio(a) || !a.get("file").map(js_truthy).unwrap_or(false) {
            continue;
        }
        let key = audio_key(a);
        if !map.iter().any(|(k, _)| k == &key) {
            map.push((key, a.clone()));
        }
    }
    map.into_iter().map(|(_, v)| v).collect()
}

// ---------------------------------------------------------------------------
// 文件改名规则
// ---------------------------------------------------------------------------

/// `assignFileNames(title, names)`：多文件时 `作品名_1.ext`、`作品名_2.ext`…
pub fn assign_file_names(title: &str, names: &[String]) -> Vec<(String, String)> {
    let multi = names.len() > 1;
    let base = title.trim();
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let ext = Path::new(name)
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            let stem = if multi {
                format!("{base}_{}", i + 1)
            } else {
                base.to_string()
            };
            (name.clone(), format!("{}{}", safe_name(&stem, Some(150)), ext))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 归档计划
// ---------------------------------------------------------------------------

struct WorkAcc {
    core: String,
    dir: String,
    files: Vec<Value>,
    parsed: Option<Value>,
    meta: Option<Map<String, Value>>,
    shelves: Vec<String>,
}

struct AuthorAcc {
    name: String,
    works: Vec<WorkAcc>,
    index: HashMap<String, usize>,
}

fn read_dir_sorted(dir: &Path) -> Vec<fs::DirEntry> {
    match fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(Result::ok).collect(),
        Err(_) => Vec::new(),
    }
}

fn file_infos(dir: &Path) -> (HashMap<String, u64>, Option<fs::Metadata>) {
    let mut sizes = HashMap::new();
    let mut meta_md = None;
    for entry in read_dir_sorted(dir) {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_file() {
            continue;
        }
        let Ok(md) = entry.metadata() else { continue };
        if name == crate::writes::WORK_META_FILE {
            meta_md = Some(md);
        } else {
            sizes.insert(name, file_size(&md));
        }
    }
    (sizes, meta_md)
}

/// 构建归档计划（作者 → 作品 → 文件），字段与 旧实现 `buildArchivePlan` 对齐。
pub fn build_plan(media: &Path) -> Value {
    let media_root = media.to_path_buf();
    let mut authors: Vec<AuthorAcc> = Vec::new();
    let mut author_index: HashMap<String, usize> = HashMap::new();
    let mut candidate_dirs: Vec<String> = Vec::new();
    let mut unknown_files: Vec<Value> = Vec::new();
    let mut duplicate_count = 0usize;

    if let Ok(rd) = fs::read_dir(&media_root) {
        for entry in rd.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                candidate_dirs.push(name);
            }
        }
    }

    fn walk(
        dir: &Path,
        rel: &str,
        media: &Path,
        authors: &mut Vec<AuthorAcc>,
        author_index: &mut HashMap<String, usize>,
        unknown: &mut Vec<Value>,
        duplicate_count: &mut usize,
    ) {
        let entries = read_dir_sorted(dir);
        let (sizes, meta_md) = file_infos(dir);
        let dir_meta = read_work_meta(dir);
        let names_set: HashSet<String> = sizes.keys().cloned().collect();
        // 与 旧实现 一致：身份牌缓存以 size+mtime 为键；这里直接读文件，行为等价。
        let _ = meta_md;
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            let abs = entry.path();
            if ft.is_dir() {
                let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                walk(&abs, &child, media, authors, author_index, unknown, duplicate_count);
                continue;
            }
            if !ft.is_file() || name == crate::writes::WORK_META_FILE {
                continue;
            }
            let ext = ext_of(&name);
            if is_attach_audio(&name) {
                continue;
            }
            let own_size = sizes.get(&name).copied().unwrap_or(0);
            if is_duplicate_copy(&name, &names_set) {
                *duplicate_count += 1;
                continue;
            }
            let parsed = parse_media_name(&name);
            let author = match dir_meta
                .as_ref()
                .and_then(|m| m.get("author"))
                .filter(|v| js_truthy(v))
            {
                Some(v) => js_trim(&js_string(v)),
                None => parsed
                    .as_ref()
                    .and_then(|p| p.get("author"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            };
            if author.is_empty() {
                if is_media_ext(&ext) {
                    let rel_file = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                    let stem = Path::new(&name)
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| name.clone());
                    unknown.push(json!({
                        "dir": rel,
                        "name": name,
                        "rel": rel_file,
                        "core": get_core_name(&name),
                        "stem": stem,
                        "ext": ext,
                        "size": own_size,
                    }));
                }
                continue;
            }
            let core = get_core_name(&name);
            let first_seg = rel.split('/').next().unwrap_or("");
            let top_is_shelf = !first_seg.is_empty() && first_seg != author && first_seg != core;

            let ai = match author_index.get(&author) {
                Some(&i) => i,
                None => {
                    let i = authors.len();
                    author_index.insert(author.clone(), i);
                    authors.push(AuthorAcc { name: author.clone(), works: Vec::new(), index: HashMap::new() });
                    i
                }
            };
            let acc = &mut authors[ai];
            let wi = match acc.index.get(&core) {
                Some(&i) => i,
                None => {
                    let i = acc.works.len();
                    acc.index.insert(core.clone(), i);
                    acc.works.push(WorkAcc {
                        core: core.clone(),
                        dir: rel.to_string(),
                        files: Vec::new(),
                        parsed: parsed.clone(),
                        meta: dir_meta.clone(),
                        shelves: Vec::new(),
                    });
                    i
                }
            };
            let work = &mut acc.works[wi];
            work.files.push(json!({ "name": name, "size": own_size }));
            if top_is_shelf && !work.shelves.iter().any(|s| s == first_seg) {
                work.shelves.push(first_seg.to_string());
            }
            if let Some(meta) = dir_meta.as_ref() {
                if let Some(arr) = meta.get("shelves").and_then(Value::as_array) {
                    for s in arr {
                        if let Some(s) = s.as_str() {
                            if !work.shelves.iter().any(|x| x == s) {
                                work.shelves.push(s.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    walk(
        &media_root,
        "",
        &media_root,
        &mut authors,
        &mut author_index,
        &mut unknown_files,
        &mut duplicate_count,
    );

    let mut out_authors: Vec<Value> = Vec::new();
    for author in authors {
        let mut works: Vec<Value> = Vec::new();
        let mut audio_total = 0usize;
        for w in author.works {
            let WorkAcc { core, dir, files: body_files, parsed, meta, shelves } = w;
            let base = dir.rsplit('/').next().unwrap_or("");
            let in_own_dir = !base.is_empty() && base == safe_name(&core, Some(120));
            let dir_abs = if dir.is_empty() { media_root.clone() } else { media_root.join(&dir) };
            let body_names: Vec<String> = body_files
                .iter()
                .filter_map(|f| f.get("name").and_then(Value::as_str).map(str::to_string))
                .collect();
            let mut audio = Vec::new();
            if in_own_dir {
                let scanned = scan_attach_audio(&dir_abs, &body_names);
                let prev = meta.as_ref().and_then(|m| m.get("audio"));
                audio = merge_audio(prev, &scanned, None::<fn(&Value) -> bool>);
            }
            let audio_count = audio.len();
            audio_total += audio_count;
            let file_count = body_files.len();
            let has_meta = meta.is_some();
            works.push(json!({
                "core": core,
                "dir": dir,
                "inOwnDir": in_own_dir,
                "files": body_files,
                "fileCount": file_count,
                "shelves": shelves,
                "hasMeta": has_meta,
                "meta": meta,
                "parsed": parsed,
                "audio": audio,
                "audioCount": audio_count,
            }));
        }
        let work_count = works.len();
        let file_count: usize = works
            .iter()
            .map(|w| w.get("fileCount").and_then(Value::as_u64).unwrap_or(0) as usize)
            .sum();
        out_authors.push(json!({
            "name": author.name,
            "workCount": work_count,
            "fileCount": file_count,
            "audioCount": audio_total,
            "works": works,
        }));
    }
    out_authors.sort_by(|a, b| {
        let ca = a.get("workCount").and_then(Value::as_u64).unwrap_or(0);
        let cb = b.get("workCount").and_then(Value::as_u64).unwrap_or(0);
        cb.cmp(&ca).then_with(|| {
            a.get("name").and_then(Value::as_str).unwrap_or("")
                .cmp(b.get("name").and_then(Value::as_str).unwrap_or(""))
        })
    });

    let mut used_shelves: Vec<String> = Vec::new();
    let mut missing_meta = 0usize;
    let mut total_audio = 0usize;
    for a in &out_authors {
        for w in a.get("works").and_then(Value::as_array).into_iter().flatten() {
            if let Some(arr) = w.get("shelves").and_then(Value::as_array) {
                for s in arr {
                    if let Some(s) = s.as_str() {
                        if !used_shelves.iter().any(|x| x == s) {
                            used_shelves.push(s.to_string());
                        }
                    }
                }
            }
            if !w.get("hasMeta").map(js_truthy).unwrap_or(false) {
                missing_meta += 1;
            }
            total_audio += w.get("audioCount").and_then(Value::as_u64).unwrap_or(0) as usize;
        }
    }
    used_shelves.sort();

    let total_works: usize = out_authors
        .iter()
        .map(|a| a.get("workCount").and_then(Value::as_u64).unwrap_or(0) as usize)
        .sum();
    let total_files: usize = out_authors
        .iter()
        .map(|a| a.get("fileCount").and_then(Value::as_u64).unwrap_or(0) as usize)
        .sum();

    let mut needs_archive = 0usize;
    let mut needs_samples: Vec<Value> = Vec::new();
    for a in out_authors.iter_mut() {
        let author_name = a.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let author_dir = safe_name(&author_name, Some(100));
        if let Some(works) = a.get_mut("works").and_then(Value::as_array_mut) {
            for w in works.iter_mut() {
                let core = w.get("core").and_then(Value::as_str).unwrap_or("").to_string();
                let dir = w.get("dir").and_then(Value::as_str).unwrap_or("").to_string();
                let work_dir_name = safe_name(&core, Some(120));
                let expect_dir = format!("{author_dir}/{work_dir_name}");
                let in_author_dir =
                    !dir.is_empty() && (dir == author_dir || dir.starts_with(&(author_dir.clone() + "/")));
                let needs_move = !in_author_dir;
                if let Some(obj) = w.as_object_mut() {
                    obj.insert("needsMove".into(), json!(needs_move));
                    obj.insert("expectDir".into(), json!(expect_dir));
                }
                if needs_move {
                    needs_archive += 1;
                    if needs_samples.len() < 8 {
                        needs_samples.push(json!({
                            "author": author_name,
                            "core": core,
                            "dir": if dir.is_empty() { "(媒体根)".to_string() } else { dir },
                            "expected": expect_dir,
                        }));
                    }
                }
            }
        }
    }

    // 空壳残留目录：目录里只剩 work.json。
    let mut orphan_shells: Vec<Value> = Vec::new();
    fn scan_orphans(dir: &Path, rel: &str, out: &mut Vec<Value>) {
        let entries = read_dir_sorted(dir);
        if !rel.is_empty() {
            let mut has_meta = false;
            let mut others = 0usize;
            for e in &entries {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                if e.file_type().map(|t| t.is_file()).unwrap_or(false)
                    && name == crate::writes::WORK_META_FILE
                {
                    has_meta = true;
                } else {
                    others += 1;
                }
            }
            if has_meta && others == 0 {
                let meta = read_work_meta(dir).unwrap_or_default();
                out.push(json!({
                    "dir": rel,
                    "id": meta.get("id").cloned().unwrap_or(json!("")),
                    "title": meta.get("title").cloned().unwrap_or(json!("")),
                    "author": meta.get("author").cloned().unwrap_or(json!("")),
                    "fileCount": meta.get("files").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0),
                }));
            }
        }
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let child = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            scan_orphans(&e.path(), &child, out);
        }
    }
    scan_orphans(&media_root, "", &mut orphan_shells);

    let mut candidate_dirs = candidate_dirs;
    candidate_dirs.sort();
    json!({
        "authors": out_authors,
        "shelves": used_shelves,
        "candidateTopDirs": candidate_dirs,
        "totalAuthors": out_authors.len(),
        "totalWorks": total_works,
        "totalFiles": total_files,
        "missingMeta": missing_meta,
        "totalAudio": total_audio,
        "needsArchive": needs_archive,
        "needsSamples": needs_samples,
        "archivedCount": total_works.saturating_sub(needs_archive),
        "unknownCount": unknown_files.len(),
        "unknownFiles": unknown_files.iter().take(500).cloned().collect::<Vec<_>>(),
        "unknownSamples": unknown_files.iter().take(8).cloned().collect::<Vec<_>>(),
        "duplicateCount": duplicate_count,
        "orphanCount": orphan_shells.len(),
        "orphanSamples": orphan_shells.iter().take(8).cloned().collect::<Vec<_>>(),
    })
}

/// 归档计划的进程内缓存：磁盘签名（目录/文件名/size/mtime）没变就直接复用。
/// 写操作会改动 work.json 或文件布局，签名自然变化，不需要手工失效。
static PLAN_CACHE: Mutex<Option<(PathBuf, u64, Value)>> = Mutex::new(None);

/// 轻量签名：只 readdir + stat，口径与 `build_plan` 的遍历一致。
pub fn signature(media: &Path) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn walk(dir: &Path, h: &mut DefaultHasher) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            name.hash(h);
            match e.file_type() {
                Ok(ft) if ft.is_dir() => {
                    0u8.hash(h);
                    walk(&e.path(), h);
                }
                Ok(ft) if ft.is_file() => {
                    let (size, mtime) = e
                        .metadata()
                        .map(|m| (file_size(&m), mtime_ms(&m)))
                        .unwrap_or((0, 0));
                    size.hash(h);
                    mtime.hash(h);
                }
                _ => {}
            }
        }
    }

    let mut h = DefaultHasher::new();
    media.to_string_lossy().hash(&mut h);
    walk(media, &mut h);
    h.finish()
}

pub fn cached_plan(media: &Path) -> Value {
    let dir = media.to_path_buf();
    let sig = signature(media);
    if let Ok(guard) = PLAN_CACHE.lock() {
        if let Some((cached_dir, cached_sig, plan)) = guard.as_ref() {
            if cached_dir == &dir && *cached_sig == sig {
                return plan.clone();
            }
        }
    }
    let plan = build_plan(media);
    if let Ok(mut guard) = PLAN_CACHE.lock() {
        *guard = Some((dir, sig, plan.clone()));
    }
    plan
}

pub fn invalidate_plan_cache() {
    if let Ok(mut guard) = PLAN_CACHE.lock() {
        *guard = None;
    }
}

/// 单作品定位（只扫 rel 所在目录），字段与 旧实现 `locateWorkByRel` 一致。
pub fn locate_work(media: &Path, rel: &str) -> Option<Value> {
    let media_root = media.to_path_buf();
    let rel_norm = rel.replace('\\', "/");
    let rel_norm = rel_norm.trim_start_matches('/');
    if rel_norm.is_empty() {
        return None;
    }
    let (dir_rel, base_name) = match rel_norm.rsplit_once('/') {
        Some((d, b)) => (d, b),
        None => ("", rel_norm),
    };
    let dir_abs = if dir_rel.is_empty() { media_root.clone() } else { media_root.join(dir_rel) };
    if dir_abs != media_root && !dir_abs.starts_with(&media_root) {
        return None;
    }
    let entries = match fs::read_dir(&dir_abs) {
        Ok(rd) => rd.filter_map(Result::ok).collect::<Vec<_>>(),
        Err(_) => return None,
    };
    let mut size_by_name: HashMap<String, u64> = HashMap::new();
    let mut meta_md = None;
    for e in &entries {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        if name == crate::writes::WORK_META_FILE {
            meta_md = Some(md);
        } else {
            size_by_name.insert(name, file_size(&md));
        }
    }
    let _ = meta_md;
    let names_set: HashSet<String> = size_by_name.keys().cloned().collect();
    if is_duplicate_copy(base_name, &names_set) {
        return None;
    }
    let meta = read_work_meta(&dir_abs);
    let parsed = parse_media_name(base_name);
    let author = match meta
        .as_ref()
        .and_then(|m| m.get("author"))
        .filter(|v| js_truthy(v))
    {
        Some(v) => js_trim(&js_string(v)),
        None => parsed
            .as_ref()
            .and_then(|p| p.get("author"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    };
    let core = get_core_name(base_name);
    let mut core_set: HashSet<String> = HashSet::new();
    let mut files: Vec<Value> = Vec::new();
    for e in &entries {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == crate::writes::WORK_META_FILE {
            continue;
        }
        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        if is_attach_audio(&name) {
            continue;
        }
        let size = size_by_name.get(&name).copied().unwrap_or(0);
        if is_duplicate_copy(&name, &names_set) {
            continue;
        }
        let c = get_core_name(&name);
        core_set.insert(c.clone());
        if c != core {
            continue;
        }
        files.push(json!({ "name": name, "size": size }));
    }
    let mut shelves: Vec<String> = Vec::new();
    if let Some(m) = &meta {
        if let Some(arr) = m.get("shelves").and_then(Value::as_array) {
            for s in arr {
                if let Some(s) = s.as_str() {
                    if !shelves.iter().any(|x| x == s) {
                        shelves.push(s.to_string());
                    }
                }
            }
        }
    }
    let in_own_dir = !dir_rel.is_empty()
        && dir_rel.rsplit('/').next().unwrap_or("") == safe_name(&core, Some(120));
    Some(json!({
        "core": core,
        "dir": dir_rel,
        "files": files,
        "parsed": parsed,
        "meta": meta,
        "shelves": shelves,
        "author": author,
        "siblings": core_set.len(),
        "inOwnDir": in_own_dir,
    }))
}

// ---------------------------------------------------------------------------
// 全库媒体清单 + 重复件
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct MediaScan {
    pub files: Vec<Value>,
    pub dups: Vec<Value>,
    pub groups: Vec<Value>,
    pub saved_bytes: u64,
}

struct DupCache {
    path: PathBuf,
    map: HashMap<String, String>,
    dirty: bool,
}

impl DupCache {
    fn load(media: &Path, root: &Path) -> Self {
        let _ = media;
        let path = root.join("server").join("dup-cache.json");
        let map = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
            .unwrap_or_default();
        Self { path, map, dirty: false }
    }
    fn fingerprint(&mut self, item_rel: &str, abs: &Path, size: u64, mtime: u64) -> Option<String> {
        if size == 0 {
            return None;
        }
        let key = format!("{item_rel}|{size}|{mtime}");
        if let Some(v) = self.map.get(&key) {
            if !v.is_empty() {
                return Some(v.clone());
            }
        }
        let mut f = fs::File::open(abs).ok()?;
        let mut hasher = Sha1::new();
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let sig = hex::encode(hasher.finalize());
        self.map.insert(key, sig.clone());
        self.dirty = true;
        Some(sig)
    }
    fn save(&mut self) {
        if !self.dirty {
            return;
        }
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string(&self.map) {
            let _ = fs::write(&self.path, text);
            self.dirty = false;
        }
    }
}

fn base_copy_name(name: &str) -> String {
    // ^(.*) \((\d+)\)(\.[^.]+)$ → $1$3
    if let Some(dot) = name.rfind('.') {
        let (stem, ext) = name.split_at(dot);
        if let Some(paren) = stem.rfind(" (") {
            let inner = &stem[paren + 2..];
            if let Some(close) = inner.find(')') {
                let digits = &inner[..close];
                if !digits.is_empty()
                    && digits.chars().all(|c| c.is_ascii_digit())
                    && close + 1 == inner.len()
                {
                    return format!("{}{}", &stem[..paren], ext);
                }
            }
        }
    }
    name.to_string()
}

fn is_copy_suffix(name: &str) -> bool {
    base_copy_name(name) != name
}

fn kind_of(dup_rel: &str, keep_rel: &str) -> &'static str {
    let base = dup_rel.rsplit('/').next().unwrap_or(dup_rel);
    let keep_base = keep_rel.rsplit('/').next().unwrap_or(keep_rel);
    if is_copy_suffix(base) && base_copy_name(base) == keep_base {
        "copy"
    } else if base == keep_base {
        "work"
    } else {
        "content"
    }
}

/// 旧实现 `pickKeep` 的比较口径：有身份牌优先、复制后缀靠后、mtime 早者优先、rel 兜底。
fn cmp_keep(a: &Value, b: &Value) -> std::cmp::Ordering {
    fn flag(yes: bool) -> u8 {
        if yes { 0 } else { 1 }
    }
    flag(a.get("hasMeta").map(js_truthy).unwrap_or(false))
        .cmp(&flag(b.get("hasMeta").map(js_truthy).unwrap_or(false)))
        .then_with(|| {
            flag(is_copy_suffix(a.get("name").and_then(Value::as_str).unwrap_or("")))
                .cmp(&flag(is_copy_suffix(b.get("name").and_then(Value::as_str).unwrap_or(""))))
        })
        .then_with(|| {
            let at = a.get("mtimeMs").and_then(Value::as_u64).unwrap_or(0);
            let bt = b.get("mtimeMs").and_then(Value::as_u64).unwrap_or(0);
            at.cmp(&bt)
        })
        .then_with(|| {
            a.get("rel").and_then(Value::as_str).unwrap_or("")
                .cmp(b.get("rel").and_then(Value::as_str).unwrap_or(""))
        })
}

/// 组内建议保留的那份；并列时保留先遇到的（旧实现 稳定排序 + 取首项）。
fn pick_keep(files: &[Value]) -> &Value {
    let mut best = &files[0];
    for f in &files[1..] {
        if cmp_keep(f, best) == std::cmp::Ordering::Less {
            best = f;
        }
    }
    best
}

fn release_bytes(g: &Value) -> u128 {
    let size = g.get("size").and_then(Value::as_u64).unwrap_or(0) as u128;
    let count = g.get("count").and_then(Value::as_u64).unwrap_or(0) as u128;
    size * count.saturating_sub(1)
}

/// 组按「可释放空间」从大到小；稳定排序，与 旧实现 一致。
fn sort_groups(groups: &mut [Value]) {
    groups.sort_by(|a, b| release_bytes(b).cmp(&release_bytes(a)));
}

/// 全库扫描：作品清单（不含重复件）、重复清单、内容指纹分组。
pub fn collect_media(root: &Path, media: &Path) -> MediaScan {
    let mut out_files: Vec<Value> = Vec::new();
    let mut media_all: Vec<Value> = Vec::new();
    let mut walk_dups: Vec<Value> = Vec::new();
    let mut seen: HashMap<String, String> = HashMap::new();
    let mut cache = DupCache::load(media, root);

    fn walk(
        dir: &Path,
        base_rel: &str,
        out: &mut Vec<Value>,
        media_all: &mut Vec<Value>,
        walk_dups: &mut Vec<Value>,
        seen: &mut HashMap<String, String>,
    ) {
        let entries = read_dir_sorted(dir);
        let birth = fs::metadata(dir).map(|m| birth_ms(&m)).unwrap_or(0);
        let mut info: HashMap<String, (u64, u64)> = HashMap::new();
        for e in &entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            if let Ok(md) = e.metadata() {
                info.insert(name, (file_size(&md), mtime_ms(&md)));
            }
        }
        let names_set: HashSet<String> = info.keys().cloned().collect();
        let mut dir_meta: Option<Map<String, Value>> = None;
        let mut dir_meta_read = false;
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            let rel = if base_rel.is_empty() { name.clone() } else { format!("{base_rel}/{name}") };
            if ft.is_dir() {
                walk(&entry.path(), &rel, out, media_all, walk_dups, seen);
                continue;
            }
            if !ft.is_file() || name == crate::writes::WORK_META_FILE {
                continue;
            }
            let (size, mtime) = info.get(&name).copied().unwrap_or((0, 0));
            let ext = ext_of(&name);
            if is_duplicate_copy(&name, &names_set) {
                walk_dups.push(json!({
                    "rel": rel,
                    "of": if base_rel.is_empty() {
                        base_copy_name(&name)
                    } else {
                        format!("{base_rel}/{}", base_copy_name(&name))
                    },
                    "kind": "copy",
                    "size": size,
                }));
                if is_media_ext(&ext) {
                    media_all.push(json!({
                        "rel": rel, "name": name, "size": size, "mtimeMs": 0,
                        "abs": entry.path().to_string_lossy().to_string(), "hasMeta": false,
                    }));
                }
                continue;
            }
            if !dir_meta_read {
                dir_meta = read_work_meta(dir);
                dir_meta_read = true;
            }
            let mut item = json!({
                "rel": rel,
                "name": name,
                "ext": ext,
                "size": size,
                "mtimeMs": mtime,
                "dirBirth": birth,
            });
            if is_media_ext(&ext) {
                media_all.push(json!({
                    "rel": rel, "name": name, "size": size, "mtimeMs": mtime,
                    "abs": entry.path().to_string_lossy().to_string(), "hasMeta": dir_meta.is_some(),
                }));
            }
            if let Some(m) = &dir_meta {
                item.as_object_mut().unwrap().insert(
                    "meta".into(),
                    json!({
                        "schema": m.get("schema").cloned().unwrap_or(json!(1)),
                        "id": m.get("id").cloned().unwrap_or(json!("")),
                        "author": m.get("author").cloned().unwrap_or(json!("")),
                        "title": m.get("title").cloned().unwrap_or(json!("")),
                        "shelves": m.get("shelves").cloned().unwrap_or(json!([])),
                        "module": m.get("module").filter(|v| v.is_object()).map(|v| json!({
                            "classified": v.get("classified").map(js_truthy).unwrap_or(false),
                            "shelves": v.get("shelves").cloned().unwrap_or(json!([])),
                            "category": v.get("category").cloned().unwrap_or(Value::Null),
                        })),
                        "audio": m.get("audio").and_then(Value::as_array).map(|arr| arr.iter().map(|a| json!({
                            "file": a.get("file").cloned().unwrap_or(json!("")),
                            "title": a.get("title").cloned().unwrap_or(json!("")),
                            "kind": a.get("kind").cloned().unwrap_or(json!("bgm")),
                        })).collect::<Vec<_>>()).unwrap_or_default(),
                        "pinnedAt": m.get("pinnedAt").and_then(Value::as_u64).unwrap_or(0),
                        "audioRemoved": m.get("audioRemoved").and_then(Value::as_bool).unwrap_or(false),
                    }),
                );
            }
            if is_media_ext(&ext) {
                let sig = format!("{}\u{0}{}", base_copy_name(&name), size);
                if let Some(first) = seen.get(&sig) {
                    walk_dups.push(json!({ "rel": rel, "of": first, "kind": "work" }));
                } else {
                    seen.insert(sig, rel.clone());
                }
            }
            out.push(item);
        }
    }

    walk(media, "", &mut out_files, &mut media_all, &mut walk_dups, &mut seen);

    // 内容指纹：先按大小分桶，桶内逐个算 sha1（空文件不参与）。
    // 桶顺序 / 指纹组顺序都按首次出现（与 旧实现 Map 插入顺序一致），重复清单顺序可复现。
    let mut size_order: Vec<u64> = Vec::new();
    let mut by_size: HashMap<u64, Vec<Value>> = HashMap::new();
    for it in &media_all {
        let size = it.get("size").and_then(Value::as_u64).unwrap_or(0);
        if size == 0 {
            continue;
        }
        if !by_size.contains_key(&size) {
            size_order.push(size);
        }
        by_size.entry(size).or_default().push(it.clone());
    }
    let mut sig_order: Vec<String> = Vec::new();
    let mut by_sig: HashMap<String, Vec<Value>> = HashMap::new();
    for size in size_order {
        let items = by_size.remove(&size).unwrap_or_default();
        if items.len() < 2 {
            continue;
        }
        for it in items {
            let rel = it.get("rel").and_then(Value::as_str).unwrap_or("");
            let size = it.get("size").and_then(Value::as_u64).unwrap_or(0);
            let mtime = it.get("mtimeMs").and_then(Value::as_u64).unwrap_or(0);
            let Some(abs) = it.get("abs").and_then(Value::as_str).map(PathBuf::from) else {
                continue;
            };
            let Some(sig) = cache.fingerprint(rel, &abs, size, mtime) else { continue };
            if !by_sig.contains_key(&sig) {
                sig_order.push(sig.clone());
            }
            by_sig.entry(sig).or_default().push(it);
        }
    }

    let mut groups: Vec<Value> = Vec::new();
    for sig in &sig_order {
        let Some(files) = by_sig.get(sig) else { continue };
        if files.len() < 2 {
            continue;
        }
        let keep = pick_keep(files);
        let keep_rel = keep.get("rel").and_then(Value::as_str).unwrap_or("").to_string();
        let group_files: Vec<Value> = files
            .iter()
            .map(|f| {
                let rel = f.get("rel").and_then(Value::as_str).unwrap_or("");
                json!({
                    "rel": rel,
                    "size": f.get("size").cloned().unwrap_or(json!(0)),
                    "mtimeMs": f.get("mtimeMs").cloned().unwrap_or(json!(0)),
                    "hasMeta": f.get("hasMeta").map(js_truthy).unwrap_or(false),
                    "dir": dir_of_rel(rel),
                })
            })
            .collect();
        groups.push(json!({
            "sig": sig,
            "size": files[0].get("size").cloned().unwrap_or(json!(0)),
            "count": files.len(),
            "keep": keep_rel,
            "files": group_files,
        }));
    }
    sort_groups(&mut groups);

    // 重复清单：先内容组（已按可释放空间排序），再同目录 (N) 复制件。
    let mut dups: Vec<Value> = Vec::new();
    let mut dup_rels: HashSet<String> = HashSet::new();
    for g in &groups {
        let keep = g.get("keep").and_then(Value::as_str).unwrap_or("").to_string();
        if let Some(files) = g.get("files").and_then(Value::as_array) {
            for f in files {
                let rel = f.get("rel").and_then(Value::as_str).unwrap_or("").to_string();
                if rel == keep {
                    continue;
                }
                dup_rels.insert(rel.clone());
                dups.push(json!({
                    "rel": rel,
                    "of": keep,
                    "kind": kind_of(&rel, &keep),
                    "size": f.get("size").cloned().unwrap_or(json!(0)),
                    "identical": true,
                }));
            }
        }
    }
    for d in &walk_dups {
        if d.get("kind").and_then(Value::as_str) != Some("copy") {
            continue;
        }
        let rel = d.get("rel").and_then(Value::as_str).unwrap_or("").to_string();
        if dup_rels.contains(&rel) {
            continue;
        }
        dup_rels.insert(rel);
        let mut rec = d.clone();
        rec.as_object_mut().unwrap().insert("identical".into(), json!(false));
        dups.push(rec);
    }

    // 降采样复制件没有 sha1 组：合成「原件 + 复制件」双件组，供重复面板展示。
    let file_by_rel: HashMap<String, Value> = out_files
        .iter()
        .filter_map(|f| {
            f.get("rel")
                .and_then(Value::as_str)
                .map(|r| (r.to_string(), f.clone()))
        })
        .collect();
    for d in &dups {
        if d.get("identical").and_then(Value::as_bool) != Some(false) {
            continue;
        }
        let of = d.get("of").and_then(Value::as_str).unwrap_or("");
        let Some(base) = file_by_rel.get(of) else { continue };
        let rel = d.get("rel").and_then(Value::as_str).unwrap_or("");
        groups.push(json!({
            "sig": format!("copy:{rel}"),
            "size": base.get("size").cloned().unwrap_or(json!(0)),
            "count": 2,
            "keep": of,
            "files": [
                {
                    "rel": base.get("rel").cloned().unwrap_or(json!("")),
                    "size": base.get("size").cloned().unwrap_or(json!(0)),
                    "mtimeMs": base.get("mtimeMs").cloned().unwrap_or(json!(0)),
                    "hasMeta": base.get("hasMeta").cloned().unwrap_or(json!(false)),
                    "dir": dir_of_rel(base.get("rel").and_then(Value::as_str).unwrap_or("")),
                },
                {
                    "rel": rel,
                    "size": d.get("size").cloned().unwrap_or(json!(0)),
                    "mtimeMs": 0,
                    "hasMeta": false,
                    "dir": dir_of_rel(rel),
                    "identical": false,
                }
            ],
        }));
    }
    sort_groups(&mut groups);

    let saved_bytes: u64 = dups
        .iter()
        .map(|d| d.get("size").and_then(Value::as_u64).unwrap_or(0))
        .sum();
    let files = out_files
        .into_iter()
        .filter(|f| {
            !f.get("rel")
                .and_then(Value::as_str)
                .map(|r| dup_rels.contains(r))
                .unwrap_or(false)
        })
        .collect::<Vec<_>>();
    cache.save();
    MediaScan { files, dups, groups, saved_bytes }
}

// ---------------------------------------------------------------------------
// 文件归类（散图按核心名收进同名文件夹）
// ---------------------------------------------------------------------------

pub fn classify_groups(media: &Path) -> Vec<Value> {
    let media_root = media.to_path_buf();
    let mut groups: Vec<Value> = Vec::new();
    fn walk(dir: &Path, media: &Path, out: &mut Vec<Value>) {
        let entries = read_dir_sorted(dir);
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        for e in &entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                walk(&e.path(), media, out);
            } else if ft.is_file() {
                files.push((name, e.path()));
            }
        }
        let mut map: Vec<(String, Vec<String>)> = Vec::new();
        for (name, _) in &files {
            let core = get_core_name(name);
            if let Some((_, list)) = map.iter_mut().find(|(c, _)| c == &core) {
                list.push(name.clone());
            } else {
                map.push((core, vec![name.clone()]));
            }
        }
        let rel_dir = dir
            .strip_prefix(media)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        for (core, list) in map {
            if list.len() < 2 {
                continue;
            }
            if dir.file_name().map(|n| n.to_string_lossy().to_string()) == Some(core.clone()) {
                continue;
            }
            out.push(json!({
                "dir": rel_dir,
                "core": core,
                "count": list.len(),
                "files": list,
            }));
        }
    }
    walk(&media_root, &media_root, &mut groups);
    groups
}
