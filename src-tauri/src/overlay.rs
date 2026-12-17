//! 本地覆盖层（overrides）：第三阶段所有“用户自定义”的落脚点。
//!
//! 覆盖层只存在于本项目运行数据目录（默认 `.runtime/overrides.json`），**绝不写入**
//! 共享作品库的 `server/data.json`。它是“库数据 + 用户编辑”的叠加描述：
//!
//! - `modules`       用户新建的模块（板块），字段对齐库中 shelf。
//! - `shelfOverrides` 对库中已有板块的改名 / 改图标 / 改色 / 排序 / 隐藏（tombstone）。
//! - `bindings`      作品 ↔ 模块 归属的增减（按作品 `id` 索引）。
//! - `profiles`      作者资料的本地覆盖（按作者 `id`，如 `name:xxx`）。
//!
//! 合并规则（确定性，见 [`apply`]）：
//! 1. 覆盖层优先于库数据；未知字段保留（顶层未知键存进 `extra` 原样写回）。
//! 2. tombstone（`deleted = true`）把板块从展示列表和作品的 `shelves` 中移除，不修改库文件。
//! 3. 模块展示列表 = 库中板块（去掉 tombstone）+ 覆盖层新增模块；按 `order` 升序，`order`
//!    相同再按 `id` 升序，保证每次结果一致。
//! 4. 归属叠加语义：先应用库中原有归属，再 `addShelves` 加入、`removeShelves` 移除。
//! 5. 作者资料：覆盖层某字段为 `Some` 时覆盖库值（空串表示清空），为 `None` 时保留库值。

use crate::library::{Author, Library, Shelf, Work};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const OVERRIDES_FILE: &str = "overrides.json";
pub const OVERRIDES_BACKUP: &str = "overrides.json.bak";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Overrides {
    pub version: u32,
    /// 用户新建的模块（板块）。
    pub modules: Vec<ModuleOverride>,
    /// 对库中已有板块的覆盖，按板块 id 索引；`deleted` 即 tombstone。
    pub shelf_overrides: BTreeMap<String, ShelfOverride>,
    /// 作品归属增减，按作品 `id` 索引。
    pub bindings: BTreeMap<String, BindingOverride>,
    /// 作者资料本地覆盖，按作者 `id` 索引。
    pub profiles: BTreeMap<String, ProfileOverride>,
    /// 保留未知顶层字段，写回时不丢失。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for Overrides {
    fn default() -> Self {
        Self {
            version: 1,
            modules: Vec::new(),
            shelf_overrides: BTreeMap::new(),
            bindings: BTreeMap::new(),
            profiles: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModuleOverride {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    /// 展示顺序：数字越小越靠前；0 表示“追加到库中板块之后”（按出现顺序）。
    pub order: i64,
}

impl Default for ModuleOverride {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            icon: String::new(),
            color: String::new(),
            order: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ShelfOverride {
    /// true 表示隐藏 / 删除该板块（tombstone），库文件本身不变。
    pub deleted: bool,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BindingOverride {
    pub add_shelves: Vec<String>,
    pub remove_shelves: Vec<String>,
    /// `Some` 覆盖分类；空串表示清空。
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileOverride {
    pub douyin_id: Option<String>,
    pub douyin_url: Option<String>,
    pub note: Option<String>,
}

pub fn path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join(OVERRIDES_FILE)
}

fn normalize(ov: &mut Overrides) {
    if ov.version == 0 {
        ov.version = 1;
    }
    ov.modules.retain(|m| !m.id.trim().is_empty());
    for m in ov.modules.iter_mut() {
        m.id = m.id.trim().to_string();
        if m.name.trim().is_empty() {
            m.name = m.id.clone();
        }
    }
    for b in ov.bindings.values_mut() {
        b.add_shelves.retain(|s| !s.trim().is_empty());
        b.remove_shelves.retain(|s| !s.trim().is_empty());
        b.add_shelves.sort();
        b.add_shelves.dedup();
        b.remove_shelves.sort();
        b.remove_shelves.dedup();
    }
    ov.shelf_overrides.retain(|k, _| !k.trim().is_empty());
    ov.profiles.retain(|k, _| !k.trim().is_empty());
}

/// 读取覆盖层。文件缺失 = 空覆盖层；JSON 损坏 = 备份为 `overrides.json.bak`
/// 后按空覆盖层继续，**绝不**让作品库因此打不开。
pub fn load(runtime_dir: &Path) -> Overrides {
    let p = path(runtime_dir);
    let text = match fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Overrides::default(),
        Err(e) => {
            eprintln!("[lumen] overrides.json 读取失败，按空覆盖层继续：{e}");
            return Overrides::default();
        }
    };
    match serde_json::from_str::<Overrides>(&text) {
        Ok(mut ov) => {
            normalize(&mut ov);
            ov
        }
        Err(e) => {
            eprintln!("[lumen] overrides.json 损坏（{e}），已备份为 {OVERRIDES_BACKUP} 并重建空覆盖层");
            backup_corrupt(runtime_dir, &p);
            Overrides::default()
        }
    }
}

fn backup_corrupt(runtime_dir: &Path, src: &Path) {
    let bak = runtime_dir.join(OVERRIDES_BACKUP);
    if let Err(e) = fs::copy(src, &bak) {
        eprintln!("[lumen] 备份损坏的 overrides.json 失败：{e}");
    }
    // 重建空结构（原子写）。失败也不影响作品库载入。
    if let Err(e) = save(runtime_dir, &Overrides::default()) {
        eprintln!("[lumen] 重建空 overrides.json 失败：{e}");
    }
}

/// 原子写入覆盖层（写临时文件后 rename）。
pub fn save(runtime_dir: &Path, overrides: &Overrides) -> Result<(), String> {
    fs::create_dir_all(runtime_dir).map_err(|e| format!("创建运行目录失败：{e}"))?;
    let target = path(runtime_dir);
    let tmp = runtime_dir.join(format!("{OVERRIDES_FILE}.tmp"));
    let mut ov = overrides.clone();
    normalize(&mut ov);
    let text = serde_json::to_string_pretty(&ov).map_err(|e| format!("序列化覆盖层失败：{e}"))?;
    fs::write(&tmp, text).map_err(|e| format!("写入覆盖层临时文件失败：{e}"))?;
    crate::settings::atomic_replace(&tmp, &target).map_err(|e| format!("保存覆盖层失败：{e}"))?;
    Ok(())
}

fn nonempty(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        if v.trim().is_empty() {
            None
        } else {
            Some(v)
        }
    })
}

/// 把覆盖层合并进已从库载入的 [`Library`]（原地修改，确定性）。
pub fn apply(lib: &mut Library, ov: &Overrides) {
    let deleted: HashSet<String> = ov
        .shelf_overrides
        .iter()
        .filter(|(_, o)| o.deleted)
        .map(|(id, _)| id.clone())
        .collect();

    // 1) 作品归属：先叠加库中原有归属，再按覆盖层增删；已删除板块从作品上剥离。
    for w in lib.works.iter_mut() {
        apply_binding(w, ov.bindings.get(&w.id), &deleted);
    }

    // 2) 板块展示列表 = 库中板块（去 tombstone、应用改名/排序）+ 覆盖层新增模块。
    let mut merged: Vec<(Shelf, i64)> = Vec::new();
    for (idx, base) in lib.shelves.iter().enumerate() {
        if deleted.contains(&base.id) {
            continue;
        }
        let mut shelf = base.clone();
        let mut order = idx as i64;
        if let Some(over) = ov.shelf_overrides.get(&base.id) {
            if let Some(name) = &over.name {
                shelf.name = name.clone();
            }
            if let Some(icon) = &over.icon {
                shelf.icon = icon.clone();
            }
            if let Some(color) = &over.color {
                shelf.color = color.clone();
            }
            if let Some(o) = over.order {
                order = o;
            }
        }
        shelf.count = 0;
        merged.push((shelf, order));
    }

    let base_count = lib.shelves.len() as i64;
    for (pos, module) in ov.modules.iter().enumerate() {
        if module.id.is_empty() || deleted.contains(&module.id) {
            continue;
        }
        let order = if module.order != 0 {
            module.order
        } else {
            base_count + pos as i64
        };
        if let Some(existing) = merged.iter_mut().find(|(s, _)| s.id == module.id) {
            // 与库中板块 id 冲突时，视为对同一板块的覆盖，不产生重复项。
            existing.0.name = module.name.clone();
            if !module.icon.is_empty() {
                existing.0.icon = module.icon.clone();
            }
            if !module.color.is_empty() {
                existing.0.color = module.color.clone();
            }
            existing.1 = order;
        } else {
            merged.push((
                Shelf {
                    id: module.id.clone(),
                    name: module.name.clone(),
                    icon: module.icon.clone(),
                    color: module.color.clone(),
                    count: 0,
                },
                order,
            ));
        }
    }

    // 3) 重算每个板块的作品数（基于合并后的作品归属）。
    for (shelf, _) in merged.iter_mut() {
        let id = shelf.id.clone();
        shelf.count = lib
            .works
            .iter()
            .filter(|w| w.shelves.iter().any(|s| s == &id))
            .count();
    }

    // 4) 确定性排序：order 升序，其次 id 升序。
    merged.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)));
    lib.shelves = merged.into_iter().map(|(s, _)| s).collect();
    lib.stats.shelves = lib.shelves.len();

    // 5) 作者资料：覆盖层优先于库数据；`None` 保留库值，空串表示清空。
    for author in lib.authors.iter_mut() {
        apply_profile(author, ov.profiles.get(&author.id));
    }
}

fn apply_binding(w: &mut Work, patch: Option<&BindingOverride>, deleted: &HashSet<String>) {
    if let Some(b) = patch {
        for shelf in &b.add_shelves {
            if !shelf.is_empty() && !w.shelves.contains(shelf) {
                w.shelves.push(shelf.clone());
            }
        }
        if !b.remove_shelves.is_empty() {
            let remove: HashSet<&String> = b.remove_shelves.iter().collect();
            w.shelves.retain(|s| !remove.contains(s));
        }
        if let Some(category) = &b.category {
            w.category = if category.trim().is_empty() {
                None
            } else {
                Some(category.clone())
            };
        }
    }
    if !deleted.is_empty() {
        w.shelves.retain(|s| !deleted.contains(s));
    }
}

fn apply_profile(author: &mut Author, patch: Option<&ProfileOverride>) {
    let Some(p) = patch else { return };
    if p.douyin_id.is_some() {
        author.douyin_id = nonempty(p.douyin_id.clone());
    }
    if p.douyin_url.is_some() {
        author.douyin_url = nonempty(p.douyin_url.clone());
    }
    if p.note.is_some() {
        author.note = nonempty(p.note.clone());
    }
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
        std::env::temp_dir().join(format!("lumen-overlay-test-{tag}-{nonce}"))
    }

    fn shelf(id: &str, name: &str) -> Shelf {
        Shelf {
            id: id.into(),
            name: name.into(),
            icon: String::new(),
            color: String::new(),
            count: 0,
        }
    }

    fn work(id: &str, shelves: &[&str]) -> Work {
        Work {
            id: id.into(),
            author_id: "name:a".into(),
            author_name: "a".into(),
            title: id.into(),
            caption: String::new(),
            date: String::new(),
            time: String::new(),
            kind: "image".into(),
            ext: "jpg".into(),
            rel: id.into(),
            cover_rel: String::new(),
            files: Vec::new(),
            file_count: 0,
            size: 0,
            shelves: shelves.iter().map(|s| s.to_string()).collect(),
            category: None,
            pinned: false,
            pinned_at: None,
        audio_removed: false,
            added: None,
            in_own_dir: false,
            has_meta: false,
        }
    }

    fn base_library() -> Library {
        let mut lib = Library::empty(None);
        lib.shelves = vec![shelf("s1", "喜欢"), shelf("s2", "私藏")];
        lib.works = vec![work("w1", &["s1"]), work("w2", &["s2"])];
        lib.authors = vec![Author {
            id: "name:a".into(),
            name: "a".into(),
            count: 2,
            cover_rel: String::new(),
            latest_date: String::new(),
            pinned: false,
            group: None,
            douyin_id: None,
            douyin_url: Some("https://old".into()),
            note: None,
        }];
        lib
    }

    #[test]
    fn merge_is_deterministic_and_applies_tombstone_and_bindings() {
        let mut ov = Overrides::default();
        ov.shelf_overrides.insert(
            "s2".into(),
            ShelfOverride {
                deleted: true,
                ..Default::default()
            },
        );
        ov.shelf_overrides.insert(
            "s1".into(),
            ShelfOverride {
                name: Some("心水".into()),
                order: Some(5),
                ..Default::default()
            },
        );
        ov.modules.push(ModuleOverride {
            id: "m1".into(),
            name: "新模块".into(),
            icon: "star".into(),
            color: "#fff".into(),
            order: 0,
        });
        ov.bindings.insert(
            "w1".into(),
            BindingOverride {
                add_shelves: vec!["m1".into()],
                remove_shelves: Vec::new(),
                category: None,
            },
        );
        ov.bindings.insert(
            "w2".into(),
            BindingOverride {
                add_shelves: vec!["m1".into()],
                remove_shelves: Vec::new(),
                category: None,
            },
        );
        ov.profiles.insert(
            "name:a".into(),
            ProfileOverride {
                douyin_url: Some("https://new".into()),
                note: Some("简介".into()),
                douyin_id: None,
            },
        );

        let mut lib = base_library();
        apply(&mut lib, &ov);
        let ids: Vec<&str> = lib.shelves.iter().map(|s| s.id.as_str()).collect();
        // m1: order=0（追加 => base_count + pos = 2）；s1: 覆盖 order=5；升序后 m1 在前。
        assert_eq!(ids, vec!["m1", "s1"]);
        assert_eq!(lib.shelves[0].name, "新模块");
        assert_eq!(lib.shelves[1].name, "心水");
        assert_eq!(lib.shelves[0].count, 2); // w1 + w2 都加入 m1
        assert!(lib.works.iter().all(|w| !w.shelves.contains(&"s2".to_string())));
        assert_eq!(lib.authors[0].douyin_url.as_deref(), Some("https://new"));
        assert_eq!(lib.authors[0].note.as_deref(), Some("简介"));

        // 再跑一次，结果必须完全一致。
        let mut lib2 = base_library();
        apply(&mut lib2, &ov);
        let ids2: Vec<&str> = lib2.shelves.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ids2);
    }

    #[test]
    fn missing_overrides_is_empty_and_corrupt_is_backed_up() {
        let dir = unique_dir("failsafe");
        fs::create_dir_all(&dir).unwrap();

        // 缺失 = 空覆盖层。
        let empty = load(&dir);
        assert_eq!(empty.version, 1);
        assert!(empty.modules.is_empty());
        assert!(empty.bindings.is_empty());

        // 损坏 = 备份为 .bak 并按空覆盖层继续，随后重建出可再次读取的空结构。
        fs::write(path(&dir), "this is not json {{{").unwrap();
        let recovered = load(&dir);
        assert!(recovered.modules.is_empty());
        assert!(
            dir.join(OVERRIDES_BACKUP).is_file(),
            "损坏文件应备份为 overrides.json.bak"
        );
        let rebuilt = load(&dir);
        assert_eq!(rebuilt.version, 1);
        assert!(rebuilt.modules.is_empty());

        fs::remove_dir_all(&dir).ok();
    }
}
