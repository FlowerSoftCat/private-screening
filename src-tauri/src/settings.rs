//! 客户端本地设置（作品库位置等），只写入本项目运行数据目录。
//!
//! 设计约束：
//! - 绝不写入共享作品库的 `server/data.json`；路径对网页版不可见、互不影响。
//! - 结构版本化（`version`），未知字段通过 `extra` 原样保留，便于以后迁移。
//! - 原子写：先写临时文件再 `rename`，避免半截文件。
//! - 读取失败 / JSON 损坏时安全回退为默认值（`libraryRoot = null`），不崩溃。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    /// 用户在应用内选择的作品库根目录；`None` 表示未设置（回退到 env / 向上搜索）。
    pub library_root: Option<String>,
    /// 保留读取时遇到的未知字段，写回时不丢失（向前兼容）。
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            library_root: None,
            extra: serde_json::Map::new(),
        }
    }
}

pub fn path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join(SETTINGS_FILE)
}

/// 读取设置；文件不存在、读取失败或损坏时返回默认值（绝不 panic）。
pub fn load(runtime_dir: &Path) -> Settings {
    let p = path(runtime_dir);
    let text = match fs::read_to_string(&p) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
        Err(e) => {
            eprintln!("[lumen] settings.json 读取失败，使用默认设置：{e}");
            return Settings::default();
        }
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(mut s) => {
            if s.version == 0 {
                s.version = 1;
            }
            if let Some(root) = &s.library_root {
                if root.trim().is_empty() {
                    s.library_root = None;
                }
            }
            s
        }
        Err(e) => {
            eprintln!("[lumen] settings.json 解析失败，使用默认设置：{e}");
            Settings::default()
        }
    }
}

/// 原子写入设置：写临时文件后 rename；rename 失败时退化为先删后改名。
pub fn save(runtime_dir: &Path, settings: &Settings) -> Result<(), String> {
    fs::create_dir_all(runtime_dir).map_err(|e| format!("创建运行目录失败：{e}"))?;
    let target = path(runtime_dir);
    let tmp = runtime_dir.join(format!("{SETTINGS_FILE}.tmp"));
    let text = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("序列化设置失败：{e}"))?;
    fs::write(&tmp, text).map_err(|e| format!("写入设置临时文件失败：{e}"))?;
    atomic_replace(&tmp, &target).map_err(|e| format!("保存设置失败：{e}"))?;
    Ok(())
}

/// 用临时文件替换目标文件；Windows 上 `rename` 通常可覆盖，失败再删除目标重试。
pub(crate) fn atomic_replace(tmp: &Path, target: &Path) -> std::io::Result<()> {
    match fs::rename(tmp, target) {
        Ok(()) => Ok(()),
        Err(first) => {
            // 某些文件系统 / 句柄占用下 rename 无法覆盖，退化为删除后重命名。
            if target.exists() {
                let _ = fs::remove_file(target);
                fs::rename(tmp, target)
            } else {
                Err(first)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("lumen-settings-test-{tag}-{nonce}"))
    }

    #[test]
    fn missing_file_is_default() {
        let dir = unique_dir("missing");
        let s = load(&dir);
        assert_eq!(s.version, 1);
        assert!(s.library_root.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrip_and_corrupt_fallback() {
        let dir = unique_dir("roundtrip");
        fs::create_dir_all(&dir).unwrap();
        let mut s = Settings::default();
        s.library_root = Some("D:\\some\\library".to_string());
        save(&dir, &s).unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.library_root.as_deref(), Some("D:\\some\\library"));

        // 损坏的 JSON 必须安全回退，不 panic。
        fs::write(path(&dir), "{ this is not json").unwrap();
        let fallback = load(&dir);
        assert!(fallback.library_root.is_none());
        assert_eq!(fallback.version, 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
