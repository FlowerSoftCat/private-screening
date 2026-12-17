mod admin;
mod library;
mod overlay;
mod plan;
mod server;
mod settings;
mod url;
pub mod writes;
#[cfg(target_os = "windows")]
mod win_launch;

use library::Library;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::RwLock;

pub struct AppState {
    pub library: Arc<RwLock<Library>>,
    pub port: u16,
    pub thumb_dir: PathBuf,
}

#[cfg(debug_assertions)]
fn project_root() -> Option<PathBuf> {
    let mut seeds = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            seeds.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        seeds.push(cwd);
    }
    for seed in seeds {
        let mut current = Some(seed.as_path());
        for _ in 0..6 {
            let Some(dir) = current else { break };
            if dir.join("package.json").is_file()
                && dir.join("src-tauri").join("Cargo.toml").is_file()
            {
                return Some(dir.to_path_buf());
            }
            current = dir.parent();
        }
    }
    None
}

fn env_data_dir() -> Option<PathBuf> {
    std::env::var("LUMEN_DATA_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

/// 安装 / 便携版的基础目录：exe 所在目录；开发模式仍使用项目内 .runtime。
fn app_base_dir() -> PathBuf {
    if let Some(p) = env_data_dir() {
        return p;
    }
    #[cfg(debug_assertions)]
    if let Some(root) = project_root() {
        return root.join(".runtime");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.to_path_buf();
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// 配置目录：settings.json / overrides.json。
/// 正式版为 <exe>/config；开发模式仍是项目内 .runtime/；LUMEN_DATA_DIR 覆盖时直接使用该目录。
pub fn config_dir() -> PathBuf {
    if env_data_dir().is_some() {
        return app_base_dir();
    }
    #[cfg(debug_assertions)]
    if let Some(root) = project_root() {
        return root.join(".runtime");
    }
    app_base_dir().join("config")
}

/// 数据目录：thumb-cache / webview2。
/// 正式版为 <exe>/data；开发模式仍是项目内 .runtime/；LUMEN_DATA_DIR 覆盖时直接使用该目录。
pub fn data_dir() -> PathBuf {
    if env_data_dir().is_some() {
        return app_base_dir();
    }
    #[cfg(debug_assertions)]
    if let Some(root) = project_root() {
        return root.join(".runtime");
    }
    app_base_dir().join("data")
}

#[cfg(not(debug_assertions))]
fn move_if_missing(src: &PathBuf, dst: &PathBuf, is_dir: bool) -> bool {
    if !src.exists() || dst.exists() {
        return false;
    }
    if std::fs::rename(src, dst).is_ok() {
        return true;
    }
    if !is_dir {
        return std::fs::copy(src, dst).map(|_| true).unwrap_or(false);
    }
    false
}

/// 正式版首次启动：把旧版 .runtime 迁移到 config/ 与 data/，并保留旧数据。
/// 开发模式仍然使用 .runtime，避免打断现有开发会话。
fn ensure_layout() {
    #[cfg(not(debug_assertions))]
    {
        if env_data_dir().is_some() {
            return;
        }
        let base = app_base_dir();
        let legacy = base.join(".runtime");
        if !legacy.is_dir() {
            return;
        }
        let config = base.join("config");
        let data = base.join("data");
        let _ = std::fs::create_dir_all(&config);
        let _ = std::fs::create_dir_all(&data);
        for name in ["settings.json", "overrides.json", "overrides.json.bak"] {
            move_if_missing(&legacy.join(name), &config.join(name), false);
        }
        for name in ["thumb-cache", "webview2"] {
            move_if_missing(&legacy.join(name), &data.join(name), true);
        }
        let empty = std::fs::read_dir(&legacy)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
        if empty {
            let _ = std::fs::remove_dir(&legacy);
        }
    }
}

#[tauri::command]
fn api_port(state: State<'_, AppState>) -> u16 {
    state.port
}

/// 重新载入作品库。`root` 为 `Some` 时表示“保存并切换”：先校验、载入成功后才
/// 写入 settings.json 并替换共享状态；失败时保留旧库、旧设置，返回可读错误。
/// 客户端全屏（隐藏任务栏）。走 Rust 侧窗口 API，避免前端缺少 capability 权限。
/// 优先使用 PowerShell 7 的现代 Windows 文件对话框；没有时回退系统 PowerShell。
fn shell_exe() -> String {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = format!(r"{local}\Microsoft\WindowsApps\pwsh.exe");
        if std::path::Path::new(&p).is_file() { return p; }
    }
    let p = r"C:\Program Files\PowerShell\7\pwsh.exe".to_string();
    if std::path::Path::new(&p).is_file() { return p; }
    "powershell.exe".to_string()
}

#[tauri::command]
async fn set_client_fullscreen(window: tauri::Window, on: bool) -> Result<(), String> {
    window.set_fullscreen(on).map_err(|e| e.to_string())
}

#[tauri::command]
fn client_fullscreen(window: tauri::Window) -> Result<bool, String> {
    window.is_fullscreen().map_err(|e| e.to_string())
}

#[tauri::command]
async fn reload_library(root: Option<String>, state: State<'_, AppState>) -> Result<u64, String> {
    let explicit = root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    #[cfg(not(debug_assertions))]
    if explicit.is_some() {
        return Err("作品库固定在程序目录，不能切换到其他位置".into());
    }

    let fresh = match &explicit {
        Some(raw) => {
            let p = std::path::absolute(PathBuf::from(raw))
                .unwrap_or_else(|_| PathBuf::from(raw));
            let p = library::normalize_root(&p);
            // 校验失败直接返回明确原因（缺哪个文件），不碰旧库。
            library::validate_root(&p)?;
            library::load_at(&p)
        }
        None => library::load(),
    };
    if let Some(err) = &fresh.error {
        return Err(err.clone());
    }

    if explicit.is_some() {
        let config = config_dir();
        let mut sv = settings::load(&config);
        sv.library_root = Some(fresh.root.clone());
        settings::save(&config, &sv)?;
    }

    let generated = fresh.generated_at;
    *state.library.write().await = fresh;
    Ok(generated)
}

#[tauri::command]
fn get_settings() -> settings::Settings {
    settings::load(&config_dir())
}

#[tauri::command]
fn get_overrides() -> overlay::Overrides {
    overlay::load(&config_dir())
}

/// 保存覆盖层并即时重算合并结果。覆盖层保存失败会返回错误；作品库重算失败时
/// 保留旧库（覆盖层已落盘，下次载入会重新合并）。
#[tauri::command]
async fn save_overrides(
    overrides: overlay::Overrides,
    state: State<'_, AppState>,
) -> Result<u64, String> {
    let config = config_dir();
    overlay::save(&config, &overrides)?;
    let fresh = library::load();
    let generated = fresh.generated_at;
    if fresh.error.is_none() {
        *state.library.write().await = fresh;
    } else {
        eprintln!(
            "[lumen] 覆盖层已保存，但作品库重新合并失败：{:?}",
            fresh.error
        );
    }
    Ok(generated)
}

/// 打开系统目录选择器；用户取消时返回 `null`。
/// 为导入预览/去重面板生成源文件缩略图（只读源目录，落到本机缓存）。
#[tauri::command]
async fn thumb_file(path: String, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let abs = PathBuf::from(&path);
    if !abs.is_file() { return Ok(None); }
    let key = {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let md = std::fs::metadata(&abs).map_err(|e| e.to_string())?;
        let mut h = DefaultHasher::new();
        abs.to_string_lossy().hash(&mut h);
        md.len().hash(&mut h);
        md.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).hash(&mut h);
        format!("src-{:x}", h.finish())
    };
    let out = state.thumb_dir.join(format!("{key}.webp"));
    if !out.is_file() {
        if is_audio_path(&abs) { return Ok(None); }
        std::fs::create_dir_all(&state.thumb_dir).map_err(|e| e.to_string())?;
        let part = state.thumb_dir.join(format!("{key}.part"));
        let ffmpeg = std::env::var("LUMEN_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        let mut cmd = std::process::Command::new(&ffmpeg);
        if is_video_path(&abs) { cmd.args(["-ss", "0"]); }
        cmd.args(["-i"]).arg(&abs).args([
            "-frames:v","1","-vf","scale=640:1138:force_original_aspect_ratio=decrease:force_divisible_by=2",
            "-c:v","libwebp","-q:v","78","-f","webp","-y",
        ]).arg(&part);
        cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
        if ok && part.is_file() {
            let _ = std::fs::rename(&part, &out);
        } else {
            let _ = std::fs::remove_file(&part);
            return Ok(None);
        }
    }
    // 直接回传 base64 data URL：不受 asset 协议 / CSP 限制，img 直接可用。
    let bytes = std::fs::read(&out).map_err(|e| e.to_string())?;
    Ok(Some(format!("data:image/webp;base64,{}", base64_encode(&bytes))))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn is_audio_path(p: &std::path::Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("mp3"|"m4a"|"aac"|"wav"|"flac"|"ogg"))
}
fn is_video_path(p: &std::path::Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("mp4"|"mov"|"m4v"|"webm"|"mkv"|"avi"))
}

#[tauri::command]
fn list_directory(path: Option<String>) -> Result<serde_json::Value, String> {
    use serde_json::json;
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
    let downloads = PathBuf::from(&home).join("Downloads");
    let fallback = if downloads.is_dir() { downloads.to_string_lossy().to_string() } else { home };
    let raw = path.filter(|p| !p.trim().is_empty()).unwrap_or(fallback);
    let dir = std::fs::canonicalize(&raw).unwrap_or_else(|_| PathBuf::from(&raw));
    if !dir.is_dir() { return Err(format!("目录不存在：{}", dir.display())); }
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("读取目录失败：{e}"))?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') { continue; }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let p = entry.path().to_string_lossy().to_string();
        if is_dir { dirs.push(json!({ "name": name, "path": p })); }
        else if files.len() < 200 { files.push(name); }
    }
    dirs.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
    files.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    let parent = dir.parent().map(|p| p.to_string_lossy().to_string());
    let mut roots = Vec::new();
    for letter in b'C'..=b'Z' {
        let p = format!("{}:\\", letter as char);
        if std::path::Path::new(&p).is_dir() { roots.push(p); }
    }
    let clean = |p: &std::path::Path| p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    Ok(json!({ "path": clean(&dir), "parent": parent.map(|p| p.trim_start_matches(r"\\?\").to_string()), "dirs": dirs, "files": files, "roots": roots }))
}

#[tauri::command]
async fn pick_directory(title: Option<String>) -> Result<Option<String>, String> {
    let title = title.unwrap_or_else(|| "选择作品库目录".to_string());
    tauri::async_runtime::spawn_blocking(move || pick_directory_blocking(&title))
        .await
        .map_err(|e| format!("目录选择任务失败：{e}"))?
}

#[cfg(target_os = "windows")]
fn pick_directory_blocking(title: &str) -> Result<Option<String>, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const PICKER: &str = r##"Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

[ComImport, Guid("DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7")]
public class FileOpenDialog { }

[ComImport, Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IShellItem {
    void BindToHandler(IntPtr pbc, ref Guid bhid, ref Guid riid, out IntPtr ppv);
    void GetParent(out IShellItem ppsi);
    void GetDisplayName(uint sigdnName, [MarshalAs(UnmanagedType.LPWStr)] out string ppszName);
    void GetAttributes(uint sfgaoMask, out uint psfgaoAttribs);
    void Compare(IShellItem psi, uint hint, out int piOrder);
}

[ComImport, Guid("42f85136-db7e-439c-85f1-e4075d135fc8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFileDialog {
    [PreserveSig] int Show(IntPtr parent);
    void SetFileTypes(uint cFileTypes, IntPtr rgFilterSpec);
    void SetFileTypeIndex(uint iFileType);
    void GetFileTypeIndex(out uint piFileType);
    void Advise(IntPtr pfde, out uint pdwCookie);
    void Unadvise(uint dwCookie);
    void SetOptions(uint fos);
    void GetOptions(out uint pfos);
    void SetDefaultFolder(IShellItem psi);
    void SetFolder(IShellItem psi);
    void GetFolder(out IShellItem ppsi);
    void GetCurrentSelection(out IShellItem ppsi);
    void SetFileName([MarshalAs(UnmanagedType.LPWStr)] string pszName);
    void GetFileName([MarshalAs(UnmanagedType.LPWStr)] out string pszName);
    void SetTitle([MarshalAs(UnmanagedType.LPWStr)] string pszTitle);
    void SetOkButtonLabel([MarshalAs(UnmanagedType.LPWStr)] string pszText);
    void SetFileNameLabel([MarshalAs(UnmanagedType.LPWStr)] string pszLabel);
    void GetResult(out IShellItem ppsi);
    void AddPlace(IShellItem psi, int fdap);
    void SetDefaultExtension([MarshalAs(UnmanagedType.LPWStr)] string pszDefaultExtension);
    void Close(int hr);
    void SetClientGuid(ref Guid guid);
    void ClearClientData();
    void SetFilter(IntPtr pFilter);
}

[ComImport, Guid("d57c7288-d4ad-4768-be02-9d969532d960"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFileOpenDialog : IFileDialog {
    void GetResults(out IntPtr ppenum);
    void GetSelectedItems(out IntPtr ppenum);
}

public class Picker {
    public static string Show(string title) {
        var dialog = (IFileOpenDialog)new FileOpenDialog();
        uint options;
        dialog.GetOptions(out options);
        options |= 0x20u | 0x40u | 0x800u;
        dialog.SetOptions(options);
        if (!string.IsNullOrEmpty(title)) dialog.SetTitle(title);
        int hr = dialog.Show(IntPtr.Zero);
        if (hr != 0) return "";
        IShellItem item;
        dialog.GetResult(out item);
        string path;
        item.GetDisplayName(0x80058000u, out path);
        return path ?? "";
    }
}
"@
$title = [Environment]::GetEnvironmentVariable('LUMEN_PICK_TITLE')
[Console]::Out.Write([Picker]::Show($title))
"##;

    let script_path = std::env::temp_dir().join("lumen-modern-folder-picker.ps1");
    std::fs::write(&script_path, PICKER).map_err(|e| format!("写入文件夹选择器失败：{e}"))?;
    let mut child = Command::new(shell_exe())
        .args(["-NoProfile", "-Sta", "-File"])
        .arg(&script_path)
        .env("LUMEN_PICK_TITLE", title)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("启动文件夹选择器失败：{e}"))?;

    let mut buf = String::new();
    if let Some(mut out) = child.stdout.take() { let _ = out.read_to_string(&mut buf); }
    let _ = child.wait();
    let path = buf.trim().to_string();
    Ok(if path.is_empty() { None } else { Some(path) })
}

#[cfg(not(target_os = "windows"))]
fn pick_directory_blocking(_title: &str) -> Result<Option<String>, String> {
    Err("当前平台暂不支持系统目录选择".into())
}

/// 导出界面配置 JSON：系统保存对话框由 PowerShell 提供，Rust 负责落盘。
#[tauri::command]
async fn build_identity_archive(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    use serde_json::Value;
    use std::collections::{BTreeSet, HashMap};

    fn safe_name(name: &str) -> String {
        let cleaned: String = name.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c }).collect();
        let trimmed = cleaned.trim().trim_matches('.').trim();
        if trimmed.is_empty() { "未命名".into() } else { trimmed.to_string() }
    }

    let root = { state.library.read().await.root.clone() };
    if root.is_empty() { return Err("作品库尚未载入".into()); }
    let root = PathBuf::from(root);
    let registry: Value = std::fs::read_to_string(crate::writes::registry_path(&root))
        .ok().and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let groups: HashMap<String, String> = registry["authorGroups"].as_array()
        .map(|arr| arr.iter().filter_map(|g| Some((g["id"].as_str()?.to_string(), g["name"].as_str()?.to_string()))).collect())
        .unwrap_or_default();
    let group_of = &registry["authorGroupOf"];
    let pinned_names: std::collections::HashSet<String> = registry["pins"].as_array()
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let archive = root.join("identities");
    std::fs::create_dir_all(&archive).map_err(|e| format!("创建身份目录失败：{e}"))?;
    let mut authors = 0u64;
    let mut works = 0u64;
    let mut categories = BTreeSet::new();

    let cats = std::fs::read_dir(&archive).map_err(|e| format!("读取身份目录失败：{e}"))?;
    for cat in cats.flatten() {
        if !cat.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
        let cat_path = cat.path();
        let cat_name = cat.file_name().to_string_lossy().to_string();
        if cat_name.starts_with('.') { continue; }
        let Ok(entries) = std::fs::read_dir(&cat_path) else { continue };
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) { continue; }
            let author_dir = entry.path();
            let meta_path = author_dir.join("author.json");
            if !meta_path.is_file() { continue; }
            let meta: Value = std::fs::read_to_string(&meta_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| serde_json::json!({}));
            let name = meta["name"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&cat_name).to_string();
            let pinned = meta["pinned"].as_bool().unwrap_or(false) || pinned_names.contains(&format!("name:{name}"));
            let target_cat = if pinned { "置顶".to_string() } else {
                group_of.get(format!("name:{name}")).and_then(|v| v.as_str()).and_then(|id| groups.get(id)).cloned().unwrap_or_else(|| "未分类".into())
            };
            categories.insert(target_cat.clone());
            let target = archive.join(safe_name(&target_cat)).join(safe_name(&name));
            if target != author_dir {
                if let Some(parent) = target.parent() { std::fs::create_dir_all(parent).ok(); }
                if !target.exists() { let _ = std::fs::rename(&author_dir, &target); }
            }
            let final_dir = if target.exists() { target } else { author_dir.clone() };
            authors += 1;
            if let Ok(ws) = std::fs::read_dir(final_dir.join("works")) {
                works += ws.flatten().filter(|w| w.path().join("work.json").is_file()).count() as u64;
            }
        }
    }
    let _ = std::fs::write(archive.join(".lumen-generated"), "generated by Private Screening; safe to rebuild\n");
    crate::writes::invalidate_identity_cache();
    Ok(serde_json::json!({ "ok": true, "root": archive.to_string_lossy(), "authors": authors, "works": works, "categories": categories }))
}

#[tauri::command]
async fn import_library_registry(state: State<'_, AppState>, json: String) -> Result<(), String> {
    let parsed: serde_json::Value = serde_json::from_str(&json).map_err(|e| format!("作品库配置不是有效 JSON：{e}"))?;
    let obj = parsed.as_object().ok_or_else(|| "作品库配置顶层必须是对象".to_string())?.clone();
    let root = { state.library.read().await.root.clone() };
    if root.is_empty() { return Err("作品库尚未载入".into()); }
    crate::writes::save_registry(&PathBuf::from(root), &obj)?;
    Ok(())
}

#[tauri::command]
async fn export_config(json: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || export_config_blocking(&json))
        .await
        .map_err(|e| format!("配置导出任务失败：{e}"))?
}

#[cfg(target_os = "windows")]
fn export_config_blocking(json: &str) -> Result<Option<String>, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "Add-Type -AssemblyName System.Windows.Forms | Out-Null; \
        $d = New-Object System.Windows.Forms.SaveFileDialog; \
        $d.Title = '导出 Private Screening 配置'; \
        $d.Filter = 'Private Screening 配置 (*.json)|*.json'; \
        $d.FileName = 'private-screening-config.json'; \
        if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Out.Write($d.FileName) }";
    let mut child = Command::new(shell_exe())
        .args(["-NoProfile", "-Sta", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn().map_err(|e| format!("启动保存对话框失败：{e}"))?;
    let mut buf = String::new();
    if let Some(mut out) = child.stdout.take() { let _ = out.read_to_string(&mut buf); }
    let _ = child.wait();
    let path = buf.trim().to_string();
    if path.is_empty() { return Ok(None); }
    std::fs::write(&path, json).map_err(|e| format!("写入配置文件失败：{e}"))?;
    Ok(Some(path))
}

#[cfg(not(target_os = "windows"))]
fn export_config_blocking(_json: &str) -> Result<Option<String>, String> {
    Err("当前平台暂不支持配置导出对话框".into())
}

/// 选择并读取配置文件；只读取用户通过系统对话框选中的文件。
#[tauri::command]
async fn import_config() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(import_config_blocking)
        .await
        .map_err(|e| format!("配置导入任务失败：{e}"))?
}

#[cfg(target_os = "windows")]
fn import_config_blocking() -> Result<Option<String>, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "Add-Type -AssemblyName System.Windows.Forms | Out-Null; \
        $d = New-Object System.Windows.Forms.OpenFileDialog; \
        $d.Title = '导入 Private Screening 配置'; \
        $d.Filter = 'Private Screening 配置 (*.json)|*.json'; \
        $d.CheckFileExists = $true; \
        if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Out.Write($d.FileName) }";
    let mut child = Command::new(shell_exe())
        .args(["-NoProfile", "-Sta", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn().map_err(|e| format!("启动打开对话框失败：{e}"))?;
    let mut buf = String::new();
    if let Some(mut out) = child.stdout.take() { let _ = out.read_to_string(&mut buf); }
    let _ = child.wait();
    let path = buf.trim().to_string();
    if path.is_empty() { return Ok(None); }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("读取配置文件失败：{e}"))?;
    if text.len() > 2 * 1024 * 1024 { return Err("配置文件过大".into()); }
    Ok(Some(text))
}

#[cfg(not(target_os = "windows"))]
fn import_config_blocking() -> Result<Option<String>, String> {
    Err("当前平台暂不支持配置导入对话框".into())
}

/// 作品库备份/恢复：配置 + 身份牌 + 可选媒体。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupReport {
    path: String,
    files: u64,
    bytes: u64,
    media_included: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    safety_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ui_preferences: Option<String>,
}

#[derive(Default)]
struct CopyStats {
    files: u64,
    bytes: u64,
}

fn copy_tree(src: &Path, dst: &Path, stats: &mut CopyStats) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(src).map_err(|e| format!("读取 {} 失败：{e}", src.display()))?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        std::fs::create_dir_all(dst).map_err(|e| format!("创建 {} 失败：{e}", dst.display()))?;
        let rd = std::fs::read_dir(src).map_err(|e| format!("读取 {} 失败：{e}", src.display()))?;
        for entry in rd {
            let entry = entry.map_err(|e| format!("读取 {} 失败：{e}", src.display()))?;
            copy_tree(&entry.path(), &dst.join(entry.file_name()), stats)?;
        }
    } else if meta.is_file() {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建 {} 失败：{e}", parent.display()))?;
        }
        std::fs::copy(src, dst).map_err(|e| format!("复制 {} 失败：{e}", src.display()))?;
        stats.files += 1;
        stats.bytes += meta.len();
    }
    Ok(())
}

fn copy_if_exists(src: &Path, dst: &Path, stats: &mut CopyStats) -> Result<(), String> {
    if src.is_file() {
        copy_tree(src, dst, stats)?;
    }
    Ok(())
}

fn backup_stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn export_backup_blocking(
    root: &Path,
    dest_parent: &Path,
    include_media: bool,
    ui_json: Option<&str>,
) -> Result<BackupReport, String> {
    if !root.is_dir() {
        return Err("作品库目录不存在".into());
    }
    std::fs::create_dir_all(dest_parent).map_err(|e| format!("创建备份目录失败：{e}"))?;
    let root_c = std::fs::canonicalize(root).map_err(|e| format!("解析作品库目录失败：{e}"))?;
    let parent_c = std::fs::canonicalize(dest_parent).map_err(|e| format!("解析备份目录失败：{e}"))?;
    if parent_c == root_c || parent_c.starts_with(&root_c) {
        return Err("请选择程序目录之外的保存位置，避免把备份复制进作品库自身".into());
    }
    let dest = dest_parent.join(format!("Private-Screening-backup-{}", backup_stamp()));
    if dest.exists() {
        return Err(format!("备份目录已存在：{}", dest.display()));
    }
    let mut stats = CopyStats::default();
    let config = dest.join("config");
    std::fs::create_dir_all(&config).map_err(|e| format!("创建备份配置目录失败：{e}"))?;
    for name in ["settings.json", "overrides.json", "overrides.json.bak"] {
        copy_if_exists(&root.join("config").join(name), &config.join(name), &mut stats)?;
    }
    if let Some(ui) = ui_json {
        if !ui.trim().is_empty() && serde_json::from_str::<serde_json::Value>(ui).is_ok() {
            std::fs::write(config.join("ui-preferences.json"), ui)
                .map_err(|e| format!("写入界面偏好失败：{e}"))?;
        }
    }
    if root.join("identities").is_dir() {
        copy_tree(&root.join("identities"), &dest.join("identities"), &mut stats)?;
    }
    copy_if_exists(&root.join("server").join("data.json"), &dest.join("server").join("data.json"), &mut stats)?;
    if include_media && root.join("media").is_dir() {
        copy_tree(&root.join("media"), &dest.join("media"), &mut stats)?;
    }
    let manifest = serde_json::json!({
        "app": "private-screening",
        "schema": 1,
        "version": env!("CARGO_PKG_VERSION"),
        "createdAt": backup_stamp(),
        "includesMedia": include_media,
        "files": stats.files,
        "bytes": stats.bytes
    });
    std::fs::write(dest.join("backup.json"), serde_json::to_string_pretty(&manifest).unwrap_or_default())
        .map_err(|e| format!("写入备份清单失败：{e}"))?;
    Ok(BackupReport {
        path: dest.to_string_lossy().to_string(),
        files: stats.files,
        bytes: stats.bytes,
        media_included: include_media && dest.join("media").is_dir(),
        safety_path: None,
        ui_preferences: None,
    })
}


fn looks_like_import_root(p: &Path) -> bool {
    if p.join("backup.json").is_file() {
        return true;
    }
    if p.join("config").join("settings.json").is_file() {
        return true;
    }
    if p.join("identities").is_dir() && (p.join("config").is_dir() || p.join("media").is_dir() || p.join("server").is_dir()) {
        return true;
    }
    if p.join("server").join("data.json").is_file() && p.join("media").is_dir() {
        return true;
    }
    p.join("media").is_dir()
}

/// 选定一个文件夹后自动识别：本身是备份/作品库根，或它的直接子目录里恰好有一个。
fn find_import_root(p: &Path) -> Result<PathBuf, String> {
    if looks_like_import_root(p) {
        return Ok(p.to_path_buf());
    }
    fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        if depth > 2 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || matches!(name.as_str(), "media" | "data" | "node_modules" | "target" | "server") {
                continue;
            }
            if looks_like_import_root(&path) {
                out.push(path);
            } else {
                walk(&path, depth + 1, out);
            }
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    walk(p, 0, &mut candidates);
    match candidates.len() {
        0 => Err("未识别到可导入的内容：请选择包含 backup.json、config/、identities/、media/ 或 server/data.json 的文件夹".into()),
        1 => Ok(candidates.remove(0)),
        _ => {
            let list = candidates.iter().take(5).map(|p| p.display().to_string()).collect::<Vec<_>>().join("；");
            Err(format!("这个文件夹里有多个可导入的作品库/备份，请直接选择其中一个：{list}"))
        }
    }
}

fn import_backup_blocking(root: &Path, src: &Path) -> Result<BackupReport, String> {
    if !src.is_dir() {
        return Err("请选择备份文件夹".into());
    }
    let src = find_import_root(src)?;
    let manifest_path = src.join("backup.json");
    if manifest_path.is_file() {
        let manifest_text = std::fs::read_to_string(&manifest_path)
            .map_err(|e| format!("读取 backup.json 失败：{e}"))?;
        let manifest: serde_json::Value = serde_json::from_str(&manifest_text)
            .map_err(|e| format!("backup.json 不是有效 JSON：{e}"))?;
        if manifest.get("app").and_then(|v| v.as_str()) != Some("private-screening") {
            return Err("backup.json 不是 Private Screening 的备份".into());
        }
    }
    if std::fs::canonicalize(&src).ok() == std::fs::canonicalize(root).ok() {
        return Err("不能从当前程序目录本身导入".into());
    }
    let has_payload = src.join("config").is_dir() || src.join("identities").is_dir() || src.join("media").is_dir();
    if !has_payload {
        return Err("这不是有效的备份文件夹：缺少 config/、identities/ 或 media/".into());
    }
    let stamp = backup_stamp();
    let safety = root.join(format!("backup-before-import-{stamp}"));
    std::fs::create_dir_all(&safety).map_err(|e| format!("创建导入前备份失败：{e}"))?;
    let mut safety_stats = CopyStats::default();
    if root.join("config").is_dir() {
        copy_tree(&root.join("config"), &safety.join("config"), &mut safety_stats)?;
    }
    if root.join("identities").is_dir() {
        copy_tree(&root.join("identities"), &safety.join("identities"), &mut safety_stats)?;
    }

    let mut stats = CopyStats::default();
    let src_config = src.join("config");
    let src_settings = src_config.join("settings.json");
    if src_settings.is_file() {
        let text = std::fs::read_to_string(&src_settings).map_err(|e| format!("读取备份设置失败：{e}"))?;
        let mut value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| format!("备份的 settings.json 不是有效 JSON：{e}"))?;
        let obj = value.as_object_mut().ok_or_else(|| "备份的 settings.json 顶层不是对象".to_string())?;
        obj.insert("libraryRoot".into(), serde_json::Value::String(root.to_string_lossy().to_string()));
        let dst = root.join("config").join("settings.json");
        std::fs::create_dir_all(dst.parent().unwrap_or(root)).map_err(|e| format!("创建配置目录失败：{e}"))?;
        std::fs::write(&dst, serde_json::to_string_pretty(&value).unwrap_or_default())
            .map_err(|e| format!("写入设置失败：{e}"))?;
        stats.files += 1;
    }
    for name in ["overrides.json", "overrides.json.bak"] {
        copy_if_exists(&src_config.join(name), &root.join("config").join(name), &mut stats)?;
    }
    let ui = std::fs::read_to_string(src_config.join("ui-preferences.json"))
        .ok()
        .filter(|text| serde_json::from_str::<serde_json::Value>(text).is_ok());
    if src.join("identities").is_dir() {
        copy_tree(&src.join("identities"), &root.join("identities"), &mut stats)?;
    }
    copy_if_exists(&src.join("server").join("data.json"), &root.join("server").join("data.json"), &mut stats)?;
    // 固定程序目录模式不再使用旧版的 server/config.json（mediaDir 可能指向外部）
    let _ = std::fs::remove_file(root.join("server").join("config.json"));
    let media_included = src.join("media").is_dir();
    if media_included {
        copy_tree(&src.join("media"), &root.join("media"), &mut stats)?;
    }
    Ok(BackupReport {
        path: src.to_string_lossy().to_string(),
        files: stats.files,
        bytes: stats.bytes,
        media_included,
        safety_path: Some(safety.to_string_lossy().to_string()),
        ui_preferences: ui,
    })
}

#[tauri::command]
async fn export_backup(
    dest_parent: String,
    include_media: bool,
    ui_json: Option<String>,
    state: State<'_, AppState>,
) -> Result<BackupReport, String> {
    let root = state.library.read().await.root.clone();
    if root.is_empty() {
        return Err("作品库尚未载入".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        export_backup_blocking(Path::new(&root), Path::new(&dest_parent), include_media, ui_json.as_deref())
    })
    .await
    .map_err(|e| format!("备份任务失败：{e}"))?
}

#[tauri::command]
async fn import_backup(src: String, state: State<'_, AppState>) -> Result<BackupReport, String> {
    let root = state.library.read().await.root.clone();
    if root.is_empty() {
        return Err("作品库尚未载入".into());
    }
    tauri::async_runtime::spawn_blocking(move || import_backup_blocking(Path::new(&root), Path::new(&src)))
        .await
        .map_err(|e| format!("导入任务失败：{e}"))?
}


#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioRemovalReport {
    files: usize,
    bytes_before: u64,
    bytes_after: u64,
    audio_removed: bool,
}

fn is_video_media_name(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mp4" | "mov" | "m4v" | "mkv" | "webm" | "avi" | "wmv" | "flv" | "mpeg" | "mpg" | "ts" | "3gp"
    )
}

/// 永久移除视频文件里的音轨：只做音频轨丢弃，视频流 -c:v copy，不重新编码。
fn remove_work_audio_blocking(root: &Path, rel: &str, files: &[String]) -> Result<AudioRemovalReport, String> {
    let media = writes::media_root(root);
    let rel_path = writes::safe_rel(rel).ok_or_else(|| "无效的作品路径".to_string())?;
    let abs = media.join(&rel_path);
    if !abs.is_file() {
        return Err("作品文件不存在".into());
    }
    let dir = abs.parent().ok_or_else(|| "无法定位作品目录".to_string())?;
    if !dir.starts_with(&media) {
        return Err("作品路径越界".into());
    }
    if writes::read_work_meta(dir)
        .and_then(|m| m.get("audioRemoved").and_then(|v| v.as_bool()))
        .unwrap_or(false)
    {
        return Err("该作品已经去除过背景音".into());
    }

    let mut targets: Vec<PathBuf> = Vec::new();
    let names: Vec<String> = if files.is_empty() {
        abs.file_name()
            .map(|n| vec![n.to_string_lossy().to_string()])
            .unwrap_or_default()
    } else {
        files.to_vec()
    };
    for name in &names {
        if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            continue;
        }
        if !is_video_media_name(name) {
            continue;
        }
        let path = dir.join(name);
        if path.is_file() && !targets.iter().any(|p| p == &path) {
            targets.push(path);
        }
    }
    if targets.is_empty() {
        return Err("该作品没有可处理的视频文件（只处理视频/实况中的视频）".into());
    }

    let ffmpeg = std::env::var("LUMEN_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let mut temps: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut bytes_before = 0u64;

    for target in &targets {
        let size = std::fs::metadata(target).map(|m| m.len()).unwrap_or(0);
        bytes_before += size;
        let ext = target
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_else(|| "mp4".to_string());
        let stem = target
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "video".to_string());
        let temp = dir.join(format!(
            ".{stem}.audio-remove.{}.{}",
            std::process::id(),
            ext
        ));
        let _ = std::fs::remove_file(&temp);

        let output = std::process::Command::new(&ffmpeg)
            .args(["-y", "-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
            .arg(target)
            .args(["-map", "0:v:0", "-c:v", "copy", "-an", "-map_metadata", "0"])
            .arg(&temp)
            .output()
            .map_err(|e| format!("无法启动 ffmpeg（{}）：{e}", ffmpeg))?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&temp);
            for (_, t) in &temps {
                let _ = std::fs::remove_file(t);
            }
            let detail = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "去除背景音失败：{}",
                detail.lines().last().unwrap_or("ffmpeg 返回错误").trim()
            ));
        }
        if !temp.is_file() || std::fs::metadata(&temp).map(|m| m.len()).unwrap_or(0) == 0 {
            let _ = std::fs::remove_file(&temp);
            for (_, t) in &temps {
                let _ = std::fs::remove_file(t);
            }
            return Err("ffmpeg 没有生成有效的输出文件".into());
        }
        temps.push((target.clone(), temp));
    }

    let mut bytes_after = 0u64;
    for (target, temp) in &temps {
        std::fs::rename(temp, target)
            .map_err(|e| format!("替换视频文件失败（文件可能正在播放）：{e}"))?;
        bytes_after += std::fs::metadata(target).map(|m| m.len()).unwrap_or(0);
    }

    let mut meta = writes::read_work_meta(dir).ok_or_else(|| "找不到作品 work.json".to_string())?;
    meta.insert("audioRemoved".into(), serde_json::json!(true));
    meta.insert("audioRemovedAt".into(), serde_json::json!(writes::now_ms()));
    writes::write_work_meta(dir, &meta)?;

    Ok(AudioRemovalReport {
        files: targets.len(),
        bytes_before,
        bytes_after,
        audio_removed: true,
    })
}

#[tauri::command]
async fn remove_work_audio(
    rel: String,
    files: Vec<String>,
    state: State<'_, AppState>,
) -> Result<AudioRemovalReport, String> {
    let root = state.library.read().await.root.clone();
    if root.is_empty() {
        return Err("作品库尚未载入".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        remove_work_audio_blocking(Path::new(&root), &rel, &files)
    })
    .await
    .map_err(|e| format!("去除背景音任务失败：{e}"))?
}

#[tauri::command]
async fn pick_browser() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(pick_browser_blocking)
        .await
        .map_err(|e| format!("浏览器选择任务失败：{e}"))?
}

#[cfg(target_os = "windows")]
fn pick_browser_blocking() -> Result<Option<String>, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "Add-Type -AssemblyName System.Windows.Forms | Out-Null; \
         $f = New-Object System.Windows.Forms.OpenFileDialog; \
         $f.Title = '选择浏览器'; \
         $f.Filter = '可执行文件 (*.exe)|*.exe|所有文件 (*.*)|*.*'; \
         $f.CheckFileExists = $true; \
         if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::Out.Write($f.FileName) }";

    let mut child = Command::new(shell_exe())
        .args(["-NoProfile", "-Sta", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("启动浏览器选择器失败：{e}"))?;

    let start = Instant::now();
    let timeout = Duration::from_secs(600);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            let mut out = String::new();
            if let Some(mut stdout) = child.stdout.take() {
                stdout.read_to_string(&mut out).map_err(|e| e.to_string())?;
            }
            if !status.success() {
                return Err("浏览器选择器异常退出".into());
            }
            let value = out.trim().to_string();
            return Ok(if value.is_empty() { None } else { Some(value) });
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            return Err("浏览器选择超时".into());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

#[cfg(not(target_os = "windows"))]
fn pick_browser_blocking() -> Result<Option<String>, String> {
    Err("当前平台暂不支持系统文件选择".into())
}

/// 打开外部链接（仅 http/https，校验在 Rust 侧完成）。
#[tauri::command]
fn open_url(url: String, browser: Option<String>) -> Result<(), String> {
    crate::url::open_external(&url, browser.as_deref())
}

/// 在客户端内开一个独立的内置浏览器窗口（WebView2），不调用系统浏览器。
/// 链接校验与外部打开走同一套白名单：仅允许 http/https。
#[tauri::command]
async fn open_in_app_browser(app: tauri::AppHandle, url: String) -> Result<(), String> {
    let url = crate::url::validate_external_url(&url)?;
    let parsed = tauri::Url::parse(&url).map_err(|e| format!("链接格式无效：{e}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let label = format!("browser-{stamp}");
    // 关键：必须给内置浏览器窗口指定真实磁盘上的独立 WebView2 数据目录。
    // 不指定时 WebView2 会用默认路径；dev 运行在 subst 盘 / 管理员进程下时写不进去，
    // 窗口能出来但一直是白屏（页面永远加载不了）。
    let browser_data = data_dir().join("webview2-browser");
    if let Err(e) = std::fs::create_dir_all(&browser_data) {
        eprintln!("[lumen] browser data dir error: {e}");
        return Err(format!("创建内置浏览器数据目录失败：{e}"));
    }
    let win = WebviewWindowBuilder::new(&app, label, WebviewUrl::External(parsed))
        .title("Private Screening · 内置浏览器")
        .inner_size(1180.0, 820.0)
        .min_inner_size(640.0, 480.0)
        .data_directory(browser_data)
        .center()
        .build()
        .map_err(|e| format!("打开内置浏览器失败：{e}"))?;
    let _ = win.set_focus();
    Ok(())
}

#[tauri::command]
fn is_elevated() -> bool {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn IsUserAnAdmin() -> i32;
        }
        unsafe { IsUserAnAdmin() != 0 }
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[tauri::command]
async fn media_abs_path(rel: String, state: State<'_, AppState>) -> Result<String, String> {
    let media_root = state.library.read().await.media_dir.clone();
    if media_root.trim().is_empty() {
        return Err("还没有设置媒体目录".into());
    }
    let p = std::path::Path::new(&media_root).join(&rel);
    Ok(p.to_string_lossy().to_string())
}

#[cfg(target_os = "windows")]
fn shell_execute_open(file: &str, params: Option<&str>) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
    let filew: Vec<u16> = OsStr::new(file).encode_wide().chain(std::iter::once(0)).collect();
    let paramw: Option<Vec<u16>> = params.map(|v| OsStr::new(v).encode_wide().chain(std::iter::once(0)).collect());
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            filew.as_ptr(),
            paramw.as_ref().map(|v| v.as_ptr()).unwrap_or(ptr::null()),
            ptr::null(),
            1,
        ) > 32
    }
}

#[tauri::command]
async fn reveal_path(path: String, state: State<'_, AppState>) -> Result<(), String> {
    let media_root = state.library.read().await.media_dir.clone();
    let raw = std::path::Path::new(&path);
    let p = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        if media_root.trim().is_empty() {
            return Err("还没有设置作品库目录".into());
        }
        std::path::PathBuf::from(&media_root).join(raw)
    };
    if !p.exists() {
        return Err(format!("路径不存在：{}", p.display()));
    }
    let is_dir = p.is_dir();
    // 不要 canonicalize：Windows 上它会返回扩展长度前缀（反斜杠问号开头），explorer 不认。
    let abs = p.clone();
    #[cfg(target_os = "windows")]
    {
        // 直接让 Windows Shell 打开文件夹。不要用 CreateProcessWithTokenW 启动
        // explorer.exe：实测会触发 0xc0000142（Explorer 无法在复制令牌下初始化）。
        let folder = if is_dir {
            abs.clone()
        } else {
            abs.parent().map(|d| d.to_path_buf()).unwrap_or_else(|| abs.clone())
        };
        if shell_execute_open(&folder.to_string_lossy(), None) {
            return Ok(());
        }
        std::process::Command::new("explorer")
            .arg(folder.as_os_str())
            .spawn()
            .map_err(|e| format!("打开资源管理器失败：{e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let parent = if is_dir { abs.as_path() } else { abs.parent().unwrap_or(abs.as_path()) };
        std::process::Command::new("xdg-open")
            .arg(parent)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    ensure_layout();
    tauri::Builder::default()
        .setup(|app| {
            let mut wb = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Private Screening")
                .inner_size(1440.0, 900.0)
                .min_inner_size(1080.0, 700.0)
                .center()
                .decorations(false)
                .shadow(true);
            let config = config_dir();
            if let Err(e) = std::fs::create_dir_all(&config) {
                eprintln!("[lumen] config dir error: {e}");
                return Err(e.into());
            }
            let data = data_dir();
            let webview_dir = data.join("webview2");
            if let Err(e) = std::fs::create_dir_all(&webview_dir) {
                eprintln!("[lumen] data dir error: {e}");
                return Err(e.into());
            }
            let thumb_cache = data.join("thumb-cache");
            if let Err(e) = std::fs::create_dir_all(&thumb_cache) {
                eprintln!("[lumen] thumb cache dir error: {e}");
                return Err(e.into());
            }
            eprintln!("[lumen] config dir: {}", config.display());
            eprintln!("[lumen] data dir: {}", data.display());
            wb = wb.data_directory(webview_dir);
            if let Ok(args) = std::env::var("LUMEN_WEBVIEW_ARGS") {
                wb = wb.additional_browser_args(&args);
            }
            match wb.build() {
                Ok(win) => {
                    let _ = win.unmaximize();
                    let _ = win.set_size(tauri::LogicalSize::new(1440.0, 900.0));
                    let _ = win.center();
                }
                Err(e) => {
                    eprintln!("[lumen] window error: {e:?}");
                    return Err(e.into());
                }
            }
            let lib = library::load();
            eprintln!("[lumen] library loaded: {} works, {} authors, err={:?}", lib.stats.works, lib.stats.authors, lib.error);
            let (port, library) = match tauri::async_runtime::block_on(server::start(lib, Some(thumb_cache.clone()))) {
                Ok(v) => v,
                Err(e) => { eprintln!("[lumen] server error: {e}"); return Err(Box::<dyn std::error::Error>::from(e)); }
            };
            eprintln!("[lumen] server on {port}");
            app.manage(AppState { library, port, thumb_dir: thumb_cache });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            api_port,
            reload_library,
            is_elevated,
            media_abs_path,
            reveal_path,
            get_settings,
            get_overrides,
            save_overrides,
            pick_directory,
            list_directory,
            thumb_file,
            pick_browser,
            export_config,
            build_identity_archive,
            import_library_registry,
            import_config,
            export_backup,
            import_backup,
            remove_work_audio,
            open_url,
            open_in_app_browser,
            set_client_fullscreen,
            client_fullscreen
        ])
        .run(tauri::generate_context!())
        .expect("error while running Private Screening");
}
