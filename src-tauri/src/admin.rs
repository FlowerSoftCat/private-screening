//! 第二批写接口：归档、导入、重复清理、作者合并/改名、作品编辑/删除、板块删除、
//! 作者分类、归类、背景音乐等。目标是与网页版 旧实现 服务**数据结构完全兼容**，
//! 但实现里不再依赖 旧实现、`lib-snapshot.json` 或任何外部进程。
//!
//! 路由约定：
//! - `handle()` 命中返回 `Outcome::Handled(status, json)`；
//! - 未命中返回 `Outcome::Fallback`（交给 404，而不是 旧实现）。

use crate::plan::{
    assign_file_names, build_plan, cached_plan, classify_groups, collect_media, is_media_ext,
    locate_work, merge_audio, parse_core_name, parse_media_name, scan_attach_audio, work_name_of,
};
use crate::writes::{
    self, as_array, as_object, base36, gen_id, get_core_name, is_attach_audio, js_string,
    js_trim, js_truthy, load_registry, media_root, now_ms, read_author_meta, read_work_meta,
    safe_name, save_registry, sync_all_module_meta, write_author_meta, write_work_meta,
    Outcome, AUTHOR_META_FILE, SHELF_COLORS, SHELF_ICONS, WORK_META_FILE, WORK_META_SCHEMA,
};
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

fn handled(status: u16, value: Value) -> Outcome {
    Outcome::Handled(status, value)
}

fn fail(status: u16, reason: impl Into<String>) -> Outcome {
    handled(status, json!({ "ok": false, "reason": reason.into() }))
}

fn body_map(body: &[u8]) -> Result<Map<String, Value>, Outcome> {
    if body.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(Map::new());
    }
    writes::parse(body).map_err(|(status, value)| Outcome::Handled(status, value))
}

fn field<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    map.get(key)
}

fn str_field(map: &Map<String, Value>, key: &str) -> String {
    map.get(key).filter(|v| js_truthy(v)).map(js_string).unwrap_or_default()
}

fn trim_field(map: &Map<String, Value>, key: &str) -> String {
    js_trim(&str_field(map, key))
}

fn truthy_field(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key).map(js_truthy).unwrap_or(false)
}

fn string_array(map: &Map<String, Value>, key: &str) -> Vec<String> {
    as_array(map.get(key))
        .map(|arr| arr.iter().map(js_string).collect())
        .unwrap_or_default()
}

fn rel_of(media: &Path, abs: &Path) -> String {
    abs.strip_prefix(media)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| abs.to_string_lossy().replace('\\', "/"))
}

fn abs_of(media: &Path, rel: &str) -> PathBuf {
    media.join(rel.replace('\\', "/"))
}

/// 路径必须在媒体根内（含根本身）。
fn inside(media: &Path, abs: &Path) -> bool {
    abs == media || abs.starts_with(media)
}

fn same_path(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|x| x == value) {
        list.push(value.to_string());
    }
}

fn value_str<'a>(v: Option<&'a Value>, key: &str) -> &'a str {
    v.and_then(|x| x.get(key)).and_then(Value::as_str).unwrap_or("")
}

fn obj_field<'a>(v: &'a Value, key: &str) -> Option<&'a Map<String, Value>> {
    v.get(key).and_then(Value::as_object)
}

fn wants_fresh(query: &str) -> bool {
    query
        .split('&')
        .any(|p| p == "fresh=1" || p == "fresh=true")
}

// ---------------------------------------------------------------------------
// 文件系统原语（Windows 占用重试 / 尾随空格路径兜底）
// ---------------------------------------------------------------------------

fn raw_win_path(p: &Path) -> PathBuf {
    let text = p.to_string_lossy().replace('/', "\\");
    if text.starts_with("\\\\?\\") {
        return PathBuf::from(text);
    }
    let bytes = text.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
        return PathBuf::from(format!("\\\\?\\{text}"));
    }
    p.to_path_buf()
}

fn clear_readonly(p: &Path) {
    if let Ok(md) = fs::metadata(p) {
        let mut perms = md.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = fs::set_permissions(p, perms);
        }
    }
}

fn rm_path(p: &Path, recursive: bool) -> bool {
    let one = |path: &Path| -> bool {
        clear_readonly(path);
        if recursive {
            fs::remove_dir_all(path).is_ok()
        } else {
            fs::remove_file(path).is_ok()
        }
    };
    for i in 0..3 {
        if one(p) {
            return true;
        }
        if !p.exists() {
            return true;
        }
        sleep(Duration::from_millis(150 * (i + 1)));
    }
    one(&raw_win_path(p))
}

fn rmdir_path(p: &Path) -> bool {
    for i in 0..3 {
        if fs::remove_dir(p).is_ok() {
            return true;
        }
        if !p.exists() {
            return true;
        }
        sleep(Duration::from_millis(150 * (i + 1)));
    }
    fs::remove_dir(raw_win_path(p)).is_ok()
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("创建目录失败：{e}"))?;
    for e in fs::read_dir(src).map_err(|e| e.to_string())?.filter_map(Result::ok) {
        let from = e.path();
        let to = dst.join(e.file_name());
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 删除源文件：先直接删；被拒时摘掉只读位（以及目录里的 R/S/H 属性）再重试。
/// Windows 上资源管理器/下载器常给文件挂只读或系统位，这类文件 fs::remove_file
/// 会直接 EPERM，但清属性后可以正常删除。
#[cfg(target_os = "windows")]
fn win_long_path(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    if s.starts_with("\\\\?\\") || s.len() <= 240 {
        s
    } else {
        format!("\\\\?\\{s}")
    }
}

#[cfg(target_os = "windows")]
fn win32_delete(path: &Path) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn DeleteFileW(name: *const u16) -> i32;
    }
    let long = win_long_path(path);
    let wide: Vec<u16> = OsStr::new(&long).encode_wide().chain(std::iter::once(0)).collect();
    unsafe { DeleteFileW(wide.as_ptr()) != 0 }
}

/// 跨卷/被占位时用 MoveFileExW(MOVEFILE_COPY_ALLOWED) 一步完成移动，
/// 由系统决定是否能改名；成功即源文件已删除。
#[cfg(target_os = "windows")]
fn win32_move(src: &Path, dst: &Path) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_COPY_ALLOWED: u32 = 0x2;
    let src_long = win_long_path(src);
    let dst_long = win_long_path(dst);
    let f: Vec<u16> = OsStr::new(&src_long).encode_wide().chain(std::iter::once(0)).collect();
    let t: Vec<u16> = OsStr::new(&dst_long).encode_wide().chain(std::iter::once(0)).collect();
    unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), MOVEFILE_COPY_ALLOWED | MOVEFILE_REPLACE_EXISTING) != 0 }
}

/// Windows 上没有删除权限时，尝试用 PowerShell 以完全权限删除，
/// 并同时清除只读/系统/隐藏属性；返回是否成功。
#[cfg(target_os = "windows")]
fn shell_delete(path: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let p = win_long_path(path).replace('\'', "''");
    let script = format!(
        "try {{ $f = Get-Item -LiteralPath '{p}' -Force; if ($f.IsReadOnly) {{ $f.IsReadOnly = $false }}; $f.Attributes = 'Normal'; Remove-Item -LiteralPath '{p}' -Force -Recurse -ErrorAction Stop; exit 0 }} catch {{ exit 1 }}"
    );
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn remove_source(src: &Path) -> std::io::Result<()> {
    // 第一次失败时保留错误码，后面所有补救都失败就把它带回去（原始是 os error 5）。
    let first_err = match fs::remove_file(src) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if let Ok(md) = fs::metadata(src) {
        let mut perm = md.permissions();
        if perm.readonly() {
            perm.set_readonly(false);
            let _ = fs::set_permissions(src, perm);
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("attrib");
        cmd.args(["-R", "-S", "-H"]).arg(win_long_path(src));
        cmd.creation_flags(0x0800_0000);
        let _ = cmd.status();
        if win32_delete(src) { return Ok(()); }
    }
    std::thread::sleep(std::time::Duration::from_millis(120));
    if fs::remove_file(src).is_ok() {
        return Ok(());
    }
    // 文件属主被改成受保护身份时（下载器常见），进程权限删不掉；
    // 用 PowerShell 以当前用户身份 + 清属性再试。
    #[cfg(target_os = "windows")]
    {
        if shell_delete(src) { return Ok(()); }
    }
    eprintln!("[lumen] remove source failed: first={first_err} path={}", src.display());
    Err(first_err)
}

fn move_file_safe(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    // Windows 优先用 MoveFileExW(MOVEFILE_COPY_ALLOWED)：这是资源管理器同款移动，
    // 跨卷、源文件带只读位也能一步完成并把源文件删掉，避免 rename 的 access denied。
    #[cfg(target_os = "windows")]
    {
        if win32_move(src, dst) { return Ok(()); }
        // 某些网盘/OneDrive 占位文件对 MoveFileExW 返回拒绝，但资源管理器/ PowerShell
        // 的 Move-Item 可以正常处理；这就是“手动剪切粘贴成功、程序移动失败”的差异。
        if shell_move(src, dst) { return Ok(()); }
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            // 跨盘、源文件只读/被占用、目标已存在等都可能让 rename 失败。
            // 只要还能复制，就先把作品安全落到媒体库；源文件删不掉时保留源文件，
            // 由调用方记录为 stuck，而不是整件导入失败。
            let size = fs::metadata(src).map(|m| m.len()).unwrap_or(0);
            fs::copy(src, dst).map_err(|copy_err| {
                format!("移动失败：{rename_err}；复制回退也失败：{copy_err}")
            })?;
            let copied = fs::metadata(dst).map(|m| m.len()).unwrap_or(0);
            if copied != size {
                let _ = fs::remove_file(dst);
                return Err("复制回退校验失败（大小不一致），已回滚".into());
            }
            match remove_source(src) {
                Ok(()) => Ok(()),
                Err(remove_err) => Err(format!("源文件删除失败：{remove_err}")),
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn shell_move(src: &Path, dst: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let s = win_long_path(src).replace('\'', "''");
    let d = win_long_path(dst).replace('\'', "''");
    let script = format!(
        "try {{ Move-Item -LiteralPath '{s}' -Destination '{d}' -Force -ErrorAction Stop; exit 0 }} catch {{ exit 1 }}"
    );
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    if cmd.status().map(|s| s.success()).unwrap_or(false) {
        return true;
    }
    // 最后再走资源管理器同款 Shell.Application.MoveHere，专门处理网盘占位/长路径。
    let src = win_long_path(src).replace('\'', "''");
    let parent = dst.parent().map(win_long_path).unwrap_or_default().replace('\'', "''");
    let name = dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().replace('\'', "''");
    let com = format!(
        "try {{ $shell = New-Object -ComObject Shell.Application; $dest = $shell.NameSpace('{parent}'); if (-not $dest) {{ exit 1 }}; $dest.MoveHere('{src}', 0); if (Test-Path -LiteralPath '{parent}\\{name}') {{ exit 0 }} }} catch {{ }}; exit 1"
    );
    let mut cmd2 = std::process::Command::new("powershell.exe");
    cmd2.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &com])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    cmd2.status().map(|s| s.success()).unwrap_or(false)
}

fn move_dir_safe(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(17) => {
            copy_dir_recursive(src, dst)?;
            rm_path(src, true).then_some(()).ok_or_else(|| "跨盘复制后删除源目录失败".to_string())
        }
        Err(e) => Err(format!("移动目录失败：{e}")),
    }
}

/// 目录里只剩 work.json、且身份牌记的文件一个都不在 → 死壳。自底向上清。
fn prune_dead_shells_up(media: &Path, start_rel: &str) -> usize {
    let mut removed = 0usize;
    let mut cur = if start_rel.is_empty() { media.to_path_buf() } else { abs_of(media, start_rel) };
    while inside(media, &cur) && cur != media {
        if !cur.exists() {
            match cur.parent() {
                Some(p) => cur = p.to_path_buf(),
                None => break,
            }
            continue;
        }
        let names: Vec<String> = fs::read_dir(&cur)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        if names.is_empty() {
            if rmdir_path(&cur) {
                removed += 1;
            } else {
                break;
            }
        } else if names.len() == 1 && names[0] == WORK_META_FILE {
            let meta = read_work_meta(&cur).unwrap_or_default();
            let files = as_array(meta.get("files")).cloned().unwrap_or_default();
            if files.iter().any(|f| cur.join(js_string(f)).exists()) {
                break;
            }
            if rm_path(&cur.join(WORK_META_FILE), false) && rmdir_path(&cur) {
                removed += 1;
            } else {
                break;
            }
        } else {
            break;
        }
        match cur.parent() {
            Some(p) => cur = p.to_path_buf(),
            None => break,
        }
    }
    removed
}

/// 只收「搬空/只剩孤牌」的目录；不含媒体根。
fn cleanup_empty_dirs(media: &Path, touched: &HashSet<String>) -> usize {
    let mut removed = 0usize;
    let mut dirs: Vec<&String> = touched.iter().filter(|d| !d.is_empty() && d.as_str() != ".").collect();
    dirs.sort_by(|a, b| b.len().cmp(&a.len()));
    for rel in dirs {
        let abs = abs_of(media, rel);
        if !inside(media, &abs) || abs == media || !abs.exists() {
            continue;
        }
        let names: Vec<String> = fs::read_dir(&abs)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        let only_shell = names.len() == 1 && names[0] == WORK_META_FILE;
        if !names.is_empty() && !only_shell {
            continue;
        }
        if only_shell {
            let meta = read_work_meta(&abs).unwrap_or_default();
            let files = as_array(meta.get("files")).cloned().unwrap_or_default();
            if files.is_empty() || files.iter().any(|f| abs.join(js_string(f)).exists()) {
                continue;
            }
            if !rm_path(&abs.join(WORK_META_FILE), false) {
                continue;
            }
        }
        if rmdir_path(&abs) {
            removed += 1;
        }
    }
    removed
}

fn cleanup_after_archive(media: &Path, touched: &HashSet<String>) -> usize {
    let mut removed = cleanup_empty_dirs(media, touched);
    for d in touched {
        if d.is_empty() || d == "." {
            continue;
        }
        removed += prune_dead_shells_up(media, d);
    }
    removed
}

fn probe_dir_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".lumen-wp-{}", now_ms()));
    match fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 真实探测「能否删除这个文件」：只读位会先摘掉再判断，但不真的删除。
/// 只能返回近似结论——真正的删除在移动时执行，失败会回退为复制并保留源文件。
fn probe_file_removable(path: &Path) -> bool {
    let Ok(md) = fs::metadata(path) else { return false };
    if md.permissions().readonly() {
        // 只读位可以摘掉，视为可删。
        return true;
    }
    // 不能靠 OpenOptions 写打开判断：带只读位的文件会被拒，
    // 但只要摘掉只读位就能删，所以这里一律返回 true，真正的失败交给移动时处理。
    true
}

fn remove_fail_reason(src: &Path, src_writable: bool) -> &'static str {
    if !src_writable {
        return "perm";
    }
    match fs::remove_file(src) {
        Ok(_) => "perm",
        Err(e) => {
            let code = e.raw_os_error().unwrap_or(0);
            if code == 5 || code == 32 {
                "busy"
            } else {
                "perm"
            }
        }
    }
}

fn count_media_files(dir: &Path) -> usize {
    let mut n = 0usize;
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    for e in rd.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        match e.file_type() {
            Ok(t) if t.is_dir() => n += count_media_files(&e.path()),
            Ok(t) if t.is_file() => {
                let ext = Path::new(&name)
                    .extension()
                    .map(|x| x.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if is_media_ext(&ext) {
                    n += 1;
                }
            }
            _ => {}
        }
    }
    n
}

// ---------------------------------------------------------------------------
// 作者文件夹名解析 / 抖音号
// ---------------------------------------------------------------------------

fn strip_seq_prefix(s: &str) -> &str {
    let mut it = s.char_indices().peekable();
    let mut pos = 0usize;
    // 前导空白
    while let Some(&(i, c)) = it.peek() {
        if c.is_whitespace() { it.next(); pos = i + c.len_utf8(); } else { break; }
    }
    let digits_start = pos;
    let mut saw_digit = false;
    while let Some(&(i, c)) = it.peek() {
        if c.is_ascii_digit() {
            saw_digit = true;
            it.next();
            pos = i + 1;
        } else {
            break;
        }
    }
    if !saw_digit {
        return s;
    }
    let _ = digits_start;
    // 可选 `\s*[.\-]\s*\d+`
    let mut j = pos;
    let rest = &s[j..];
    let mut k = 0usize;
    let bytes = rest.as_bytes();
    while k < bytes.len() && bytes[k].is_ascii_whitespace() { k += 1; }
    if k < bytes.len() && (bytes[k] == b'.' || bytes[k] == b'-') {
        let mut m = k + 1;
        while m < bytes.len() && bytes[m].is_ascii_whitespace() { m += 1; }
        let num_start = m;
        while m < bytes.len() && bytes[m].is_ascii_digit() { m += 1; }
        if m > num_start {
            j += m;
        }
    }
    let rest = &s[j..];
    let mut k = 0usize;
    for c in rest.chars() {
        if c.is_whitespace() { k += c.len_utf8(); } else { break; }
    }
    let rest2 = &rest[k..];
    let mut it2 = rest2.char_indices();
    if let Some((_, c)) = it2.next() {
        if matches!(c, '_' | '-' | '–' | '—') {
            let consumed = 1 + rest2[c.len_utf8()..].chars().take_while(|x| x.is_whitespace()).map(|x| x.len_utf8()).sum::<usize>();
            return &rest2[consumed..];
        }
    }
    s
}

fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'
}

fn valid_id(s: &str) -> bool {
    let n = s.chars().count();
    (2..=40).contains(&n) && s.chars().all(is_id_char)
}

/// 与 旧实现 `AUTHOR_ID_TAIL` 对齐：从右侧切出「抖音号/从抖音号/douyin/id : xxx」。
fn split_id_tail(s: &str) -> Option<(String, String)> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    for (idx, &(byte_idx, c)) in chars.iter().enumerate() {
        if c != ':' && c != '：' {
            continue;
        }
        let tail: String = chars[idx + 1..].iter().map(|(_, ch)| *ch).collect();
        let id = tail.trim();
        if !valid_id(id) {
            continue;
        }
        let before = s[..byte_idx].trim_end();
        let lower = before.to_ascii_lowercase();
        for kw in ["抖音号", "douyin id", "douyin", "id"] {
            if kw == "抖音号" {
                if let Some(rest) = before.strip_suffix(kw) {
                    let mut name = rest.trim_end();
                    if let Some(r) = name.strip_suffix('从') {
                        name = r.trim_end();
                    }
                    if !name.is_empty() {
                        return Some((name.to_string(), id.to_string()));
                    }
                }
            } else if lower.ends_with(kw) {
                let cut = before.len() - kw.len();
                let name = before[..cut].trim_end();
                if !name.is_empty() {
                    return Some((name.to_string(), id.to_string()));
                }
            }
        }
    }
    None
}

fn split_paren_id(s: &str) -> Option<(String, String)> {
    let trimmed = s.trim_end();
    let last = trimmed.chars().last()?;
    if last != ')' && last != '）' {
        return None;
    }
    let open_ch = if last == ')' { '(' } else { '（' };
    let open = trimmed.rfind(open_ch)?;
    let inside = trimmed[open + open_ch.len_utf8()..trimmed.len() - last.len_utf8()].trim();
    if !valid_id(inside) {
        return None;
    }
    let name = trimmed[..open].trim();
    if name.is_empty() {
        return None;
    }
    Some((name.to_string(), inside.to_string()))
}

fn clean_author_name(s: &str) -> String {
    let trimmed = s.trim_end_matches(|c: char| c.is_whitespace() || c == '_' || c == '-' || c == '–' || c == '—');
    let trimmed = trimmed.trim();
    if trimmed.is_empty() { s.trim().to_string() } else { trimmed.to_string() }
}

pub fn parse_author_folder_name(raw: &str) -> (String, String) {
    let s = raw.trim_start_matches('\u{feff}').trim();
    if s.is_empty() {
        return (String::new(), String::new());
    }
    let rest = strip_seq_prefix(s);
    if let Some((name, id)) = split_id_tail(rest) {
        return (clean_author_name(&name), id);
    }
    if let Some((name, id)) = split_paren_id(rest) {
        return (clean_author_name(&name), id);
    }
    (clean_author_name(rest), String::new())
}

fn parse_douyin_id_from_name(raw: &str) -> String {
    parse_author_folder_name(raw).1
}

fn find_author_dir_by_douyin_id(media: &Path, douyin_id: &str) -> String {
    let want = douyin_id.trim();
    if want.is_empty() {
        return String::new();
    }
    let Ok(rd) = fs::read_dir(media) else { return String::new() };
    for e in rd.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "_imports" || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        if let Some(meta) = read_author_meta(&e.path()) {
            if meta.get("douyinId").map(js_string).unwrap_or_default().trim() == want {
                return name;
            }
        }
    }
    String::new()
}

fn resolve_source_author(media: &Path, src: &Path) -> Option<Value> {
    let base = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let (name, id) = parse_author_folder_name(&base);
    if id.is_empty() {
        return None;
    }
    let by_id = find_author_dir_by_douyin_id(media, &id);
    let dir_name = if !by_id.is_empty() { by_id } else if !name.is_empty() { name.clone() } else { id.clone() };
    Some(json!({
        "dir": safe_name(&dir_name, Some(100)),
        "name": dir_name,
        "douyinId": id,
    }))
}

fn collect_author_id_map(root: &Path, max_depth: usize) -> Vec<(String, String)> {
    let mut map: Vec<(String, String)> = Vec::new();
    let put = |folder: &str, map: &mut Vec<(String, String)>| {
        let (name, id) = parse_author_folder_name(folder);
        if name.is_empty() || id.is_empty() {
            return;
        }
        if !map.iter().any(|(n, _)| n == &name) {
            map.push((name, id));
        }
    };
    let base = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    put(&base, &mut map);
    fn walk(dir: &Path, depth: usize, max_depth: usize, map: &mut Vec<(String, String)>) {
        if depth > max_depth {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "_imports" || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let (nm, id) = parse_author_folder_name(&name);
            if !nm.is_empty() && !id.is_empty() && !map.iter().any(|(n, _)| n == &nm) {
                map.push((nm, id));
            }
            walk(&e.path(), depth + 1, max_depth, map);
        }
    }
    walk(root, 1, max_depth, &mut map);
    map
}

fn lookup_author_id(map: &[(String, String)], name: &str) -> String {
    let nm = name.trim();
    if nm.is_empty() || map.is_empty() {
        return String::new();
    }
    if let Some((_, id)) = map.iter().find(|(n, _)| n == nm) {
        return id.clone();
    }
    let hits: Vec<&String> = map
        .iter()
        .filter(|(k, _)| k.contains(nm) || nm.contains(k.as_str()))
        .map(|(_, id)| id)
        .collect();
    if hits.len() == 1 {
        hits[0].clone()
    } else {
        String::new()
    }
}

// ---------------------------------------------------------------------------
// 作品 id / 基础身份牌
// ---------------------------------------------------------------------------

fn make_work_id(parsed: Option<&Value>, core: &str) -> String {
    let d = value_str(parsed, "date").replace('-', "");
    let t = value_str(parsed, "time").replace('.', "");
    let author = value_str(parsed, "author");
    let seed = format!("{core}|{author}");
    let mut h: u32 = 0;
    for u in seed.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as u32);
    }
    let parts: Vec<String> = ["w".to_string(), d, t, base36(h as u64)]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    parts.join("_")
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let (mut i, mut j) = (0usize, 0usize);
    while i < ac.len() && j < bc.len() {
        if ac[i].is_ascii_digit() && bc[j].is_ascii_digit() {
            let si = i;
            let sj = j;
            while i < ac.len() && ac[i].is_ascii_digit() { i += 1; }
            while j < bc.len() && bc[j].is_ascii_digit() { j += 1; }
            let na: String = ac[si..i].iter().collect();
            let nb: String = bc[sj..j].iter().collect();
            let ta = na.trim_start_matches('0');
            let tb = nb.trim_start_matches('0');
            let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb)).then_with(|| na.len().cmp(&nb.len()));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            if ac[i] != bc[j] {
                return ac[i].cmp(&bc[j]);
            }
            i += 1;
            j += 1;
        }
    }
    ac.len().cmp(&bc.len())
}

fn media_files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return names };
    for e in rd.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == WORK_META_FILE || !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let ext = Path::new(&name)
            .extension()
            .map(|x| x.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if is_media_ext(&ext) {
            names.push(name);
        }
    }
    names.sort_by(|a, b| natural_cmp(a, b));
    names
}

pub(crate) fn neutral_module() -> Value {
    json!({ "classified": false, "shelves": [], "category": null, "updatedAt": now_ms() })
}

/// `rehydrateBindingsFromMeta`：读取作品库时的一次性自愈。
///
/// - 作者/作品层级里缺 `work.json` 的新文件夹 → 立即补建基础身份牌；
/// - 身份牌 `module` 里记着板块/类别（按 id 或名字）→ 回填到 `data.json.bindings`；
/// - 老绑定缺 `added` 时间 → 用媒体文件 mtime 近似回填；
/// - 清掉没有任何作品归属的自动板块（`auto: true`），避免幽灵板块。
///
/// 只有真的发生变更才写盘；任何一步失败都不影响后续读取。
pub fn rehydrate_bindings(root: &Path) -> usize {
    let media = media_root(root);
    if !media.is_dir() {
        return 0;
    }
    // 同一媒体签名下自愈结果不会变（与 旧实现 `healBindingsIfStale` 同口径）。
    static HEAL_CACHE: Mutex<Option<(PathBuf, u64)>> = Mutex::new(None);
    let sig = crate::plan::signature(&media);
    if let Ok(guard) = HEAL_CACHE.lock() {
        if guard.as_ref().map(|(d, s)| d == &media && *s == sig).unwrap_or(false) {
            return 0;
        }
    }
    let Ok(mut reg) = load_registry(root) else { return 0 };

    let shelf_by_name: HashMap<String, String> = as_array(reg.get("shelves"))
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|s| {
            let name = value_str(Some(s), "name");
            let id = value_str(Some(s), "id");
            (!name.is_empty() && !id.is_empty()).then(|| (name.to_string(), id.to_string()))
        })
        .collect();
    let cat_by_name: HashMap<String, String> = as_array(reg.get("categories"))
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|c| {
            let name = value_str(Some(c), "name");
            let id = value_str(Some(c), "id");
            (!name.is_empty() && !id.is_empty()).then(|| (name.to_string(), id.to_string()))
        })
        .collect();
    let bindings_snapshot = as_object(reg.get("bindings")).cloned().unwrap_or_default();

    let mut updates: Vec<(String, Value)> = Vec::new();
    let mut healed = 0usize;
    fn walk(
        dir: &Path,
        rel: &str,
        shelf_by_name: &HashMap<String, String>,
        cat_by_name: &HashMap<String, String>,
        bindings: &Map<String, Value>,
        updates: &mut Vec<(String, Value)>,
        healed: &mut usize,
    ) {
        let mut meta = read_work_meta(dir);
        if meta.is_none() && rel.contains('/') {
            let base = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let _ = create_base_work_meta(dir, &base, neutral_module(), "");
            meta = read_work_meta(dir);
            crate::plan::invalidate_plan_cache();
        }
        if let Some(meta) = &meta {
            if let Some(module) = meta.get("module").and_then(Value::as_object) {
                let files = as_array(meta.get("files")).cloned().unwrap_or_default();
                if let Some(first) = files.first().and_then(Value::as_str) {
                    let file_rel = if rel.is_empty() {
                        first.to_string()
                    } else {
                        format!("{rel}/{first}")
                    };
                    let cur = bindings.get(&file_rel).and_then(Value::as_object);
                    let cur_shelves: Vec<String> = as_array(cur.and_then(|b| b.get("shelves")))
                        .map(|a| a.iter().map(js_string).collect())
                        .unwrap_or_default();
                    let mut next_shelves = cur_shelves.clone();
                    if let Some(want) = module.get("shelves").and_then(Value::as_array) {
                        for s in want {
                            let Some(name) = s.get("name").and_then(Value::as_str) else { continue };
                            if let Some(id) = shelf_by_name.get(name) {
                                push_unique(&mut next_shelves, id);
                            }
                        }
                    }
                    let cat = module
                        .get("category")
                        .and_then(Value::as_object)
                        .and_then(|c| c.get("name"))
                        .and_then(Value::as_str)
                        .and_then(|name| cat_by_name.get(name));
                    let cur_cat = cur.and_then(|b| b.get("categoryId")).filter(|v| js_truthy(v));
                    let cat_healed = cur_cat.is_none() && cat.is_some();
                    if next_shelves.len() != cur_shelves.len() || cat_healed {
                        let mut b = Map::new();
                        b.insert(
                            "authorId".into(),
                            cur.and_then(|x| x.get("authorId")).filter(|v| js_truthy(v)).cloned().unwrap_or(Value::Null),
                        );
                        b.insert(
                            "categoryId".into(),
                            cur_cat
                                .cloned()
                                .or_else(|| cat.map(|id| json!(id)))
                                .unwrap_or(Value::Null),
                        );
                        if !next_shelves.is_empty() {
                            b.insert("shelves".into(), json!(next_shelves));
                        }
                        if let Some(added) = cur.and_then(|x| x.get("added")).filter(|v| v.is_object()) {
                            b.insert("added".into(), added.clone());
                        }
                        updates.push((file_rel, Value::Object(b)));
                        *healed += 1;
                    }
                }
            }
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let child = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            walk(&e.path(), &child, shelf_by_name, cat_by_name, bindings, updates, healed);
        }
    }
    walk(
        &media,
        "",
        &shelf_by_name,
        &cat_by_name,
        &bindings_snapshot,
        &mut updates,
        &mut healed,
    );

    let mut changed = false;
    if !updates.is_empty() {
        if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
            for (rel, value) in updates {
                bindings.insert(rel, value);
            }
        }
        changed = true;
    }

    // 回填 added（只补缺失的板块 id；已有时间戳原样保留）
    if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
        for (rel, b) in bindings.iter_mut() {
            let Some(obj) = b.as_object_mut() else { continue };
            let shelves: Vec<String> = as_array(obj.get("shelves"))
                .map(|a| a.iter().map(js_string).collect())
                .unwrap_or_default();
            if shelves.is_empty() {
                continue;
            }
            let complete = obj
                .get("added")
                .and_then(Value::as_object)
                .map(|added| shelves.iter().all(|s| added.get(s).map(Value::is_number).unwrap_or(false)))
                .unwrap_or(false);
            if complete {
                continue;
            }
            let abs = abs_of(&media, rel);
            let t = fs::metadata(&abs)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|x| x.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs_f64() * 1000.0)
                .unwrap_or_else(|| now_ms() as f64);
            let mut added = obj
                .get("added")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for s in shelves {
                if !added.get(&s).map(Value::is_number).unwrap_or(false) {
                    added.insert(s, json!(t));
                }
            }
            obj.insert("added".into(), Value::Object(added));
            changed = true;
        }
    }

    // 清掉没人用的自动板块
    let used: HashSet<String> = as_object(reg.get("bindings"))
        .map(|bindings| {
            bindings
                .values()
                .flat_map(|b| as_array(b.get("shelves")).cloned().unwrap_or_default())
                .map(|s| js_string(&s))
                .collect()
        })
        .unwrap_or_default();
    let pruned: Vec<Value> = as_array(reg.get("shelves"))
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| {
            let auto = s.get("auto").map(js_truthy).unwrap_or(false);
            let id = value_str(Some(s), "id");
            auto && (id.is_empty() || !used.contains(id))
        })
        .collect();
    if !pruned.is_empty() {
        if let Some(arr) = reg.get_mut("shelves").and_then(Value::as_array_mut) {
            arr.retain(|s| !pruned.iter().any(|p| p == s));
        }
        changed = true;
    }

    if changed {
        let _ = save_registry(root, &reg);
    }
    let final_sig = if changed || healed > 0 {
        crate::plan::signature(&media)
    } else {
        sig
    };
    if let Ok(mut guard) = HEAL_CACHE.lock() {
        *guard = Some((media, final_sig));
    }
    healed
}

pub(crate) fn create_base_work_meta(dir: &Path, base_name: &str, module: Value, author_override: &str) -> Result<(), String> {
    let names = media_files_in(dir);
    // base_name 已经是不带扩展名的核心名，不能再按扩展名剥（否则会截断时间）。
    let parsed = parse_core_name(base_name);
    let prev = read_work_meta(dir).unwrap_or_default();
    let prev_author = prev.get("author").map(js_string).unwrap_or_default();
    let author = if !author_override.is_empty() {
        author_override.to_string()
    } else if !prev_author.is_empty() {
        prev_author
    } else {
        value_str(parsed.as_ref(), "author").to_string()
    };
    let caption = value_str(parsed.as_ref(), "caption");
    let title = prev
        .get("title")
        .filter(|v| js_truthy(v))
        .map(js_string)
        .unwrap_or_else(|| {
            if caption.is_empty() {
                base_name.to_string()
            } else {
                strip_album_suffix(caption)
            }
        });
    let audio = scan_attach_audio(dir, &names);
    let alive = merge_audio(
        prev.get("audio"),
        &audio,
        Some(|a: &Value| {
            let file = a.get("file").and_then(Value::as_str).unwrap_or("");
            !file.is_empty() && !file.contains('/') && dir.join(file).exists()
        }),
    );
    let mut meta = Map::new();
    meta.insert("schema".into(), json!(WORK_META_SCHEMA));
    meta.insert(
        "id".into(),
        prev.get("id").filter(|v| js_truthy(v)).cloned().unwrap_or_else(|| json!(make_work_id(parsed.as_ref(), base_name))),
    );
    meta.insert("title".into(), json!(title));
    meta.insert("author".into(), json!(author));
    meta.insert(
        "date".into(),
        json!(if prev.get("date").map(js_truthy).unwrap_or(false) { js_string(prev.get("date").unwrap()) } else { value_str(parsed.as_ref(), "date").to_string() }),
    );
    meta.insert(
        "time".into(),
        json!(if prev.get("time").map(js_truthy).unwrap_or(false) { js_string(prev.get("time").unwrap()) } else { value_str(parsed.as_ref(), "time").to_string() }),
    );
    meta.insert(
        "type".into(),
        json!(if prev.get("type").map(js_truthy).unwrap_or(false) { js_string(prev.get("type").unwrap()) } else { value_str(parsed.as_ref(), "typeTag").to_string() }),
    );
    meta.insert(
        "caption".into(),
        json!(if prev.get("caption").map(js_truthy).unwrap_or(false) { js_string(prev.get("caption").unwrap()) } else { caption.to_string() }),
    );
    meta.insert("files".into(), json!(names));
    meta.insert(
        "addedAt".into(),
        prev.get("addedAt").cloned().unwrap_or_else(|| json!(now_ms() as f64)),
    );
    meta.insert("audio".into(), Value::Array(alive));
    meta.insert(
        "shelves".into(),
        prev.get("shelves").filter(|v| v.is_array()).cloned().unwrap_or_else(|| json!([])),
    );
    meta.insert(
        "module".into(),
        prev.get("module").filter(|v| v.is_object()).cloned().unwrap_or(module),
    );
    write_work_meta(dir, &meta)
}

fn strip_album_suffix(caption: &str) -> String {
    // 文案结尾的 _N（图集序号）不进入作品名
    if let Some(i) = caption.rfind('_') {
        let tail = &caption[i + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return caption[..i].to_string();
        }
    }
    caption.to_string()
}

// ---------------------------------------------------------------------------
// 作者合并 / 认领
// ---------------------------------------------------------------------------

fn work_dir_exclusive(plan: &Value, dir: &str) -> bool {
    let mut n = 0usize;
    for a in as_array(plan.get("authors")).cloned().unwrap_or_default() {
        for w in as_array(a.get("works")).cloned().unwrap_or_default() {
            if value_str(Some(&w), "dir") == dir {
                n += 1;
                if n > 1 {
                    return false;
                }
            }
        }
    }
    n == 1
}

fn claim_author_into_plan(media: &Path, from: &str) -> usize {
    let mut claimed = 0usize;
    fn walk(dir: &Path, from: &str, claimed: &mut usize) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let abs = e.path();
            if name == from {
                let meta = read_work_meta(&abs);
                match meta {
                    Some(m) if m.get("author").map(js_string).unwrap_or_default().trim().is_empty() => {
                        let mut patch = m.clone();
                        patch.insert("author".into(), json!(from));
                        if write_work_meta(&abs, &patch).is_ok() {
                            *claimed += 1;
                        }
                    }
                    None => {
                        let has_media = fs::read_dir(&abs)
                            .map(|rd| {
                                rd.filter_map(Result::ok).any(|x| {
                                    x.file_type().map(|t| t.is_file()).unwrap_or(false)
                                        && is_media_ext(
                                            &Path::new(&x.file_name())
                                                .extension()
                                                .map(|v| v.to_string_lossy().to_lowercase())
                                                .unwrap_or_default(),
                                        )
                                })
                            })
                            .unwrap_or(false);
                        if has_media {
                            let base = abs.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            if create_base_work_meta(&abs, &base, neutral_module(), from).is_ok() {
                                *claimed += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
            walk(&abs, from, claimed);
        }
    }
    walk(media, from, &mut claimed);
    claimed
}

struct MergeResult {
    moved: usize,
    renamed_files: usize,
    meta_written: usize,
    failed: usize,
    details: Vec<String>,
}

fn merge_author_works(media: &Path, main: &str, alt: &str) -> MergeResult {
    let mut out = MergeResult { moved: 0, renamed_files: 0, meta_written: 0, failed: 0, details: Vec::new() };
    if main.is_empty() || alt.is_empty() || main == alt {
        return out;
    }
    let mut plan = build_plan(media);
    let mut group = as_array(plan.get("authors"))
        .and_then(|list| list.iter().find(|a| value_str(Some(a), "name") == alt).cloned());
    if group.is_none() {
        if claim_author_into_plan(media, alt) > 0 {
            plan = build_plan(media);
            group = as_array(plan.get("authors"))
                .and_then(|list| list.iter().find(|a| value_str(Some(a), "name") == alt).cloned());
        }
    }
    let Some(group) = group else {
        out.details.push(format!("[跳过] 没有名为「{alt}」的作者"));
        return out;
    };
    let main_dir_name = safe_name(main, Some(100));
    let works = as_array(group.get("works")).cloned().unwrap_or_default();
    for w in works {
        let dir = value_str(Some(&w), "dir").to_string();
        let core = value_str(Some(&w), "core").to_string();
        let src_dir = if dir.is_empty() { media.to_path_buf() } else { abs_of(media, &dir) };
        if !src_dir.exists() {
            out.failed += 1;
            out.details.push(format!("[跳过] 目录不存在：{dir}"));
            continue;
        }
        let exclusive = work_dir_exclusive(&plan, &dir);
        let names_now: Vec<String> = as_array(w.get("files"))
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|f| value_str(Some(f), "name").to_string())
            .collect();
        // ① 文件名里的作者段 → 主号（保留 _N 序号）
        let mut renames: Vec<(String, String)> = Vec::new();
        for name in &names_now {
            let Some(p) = parse_media_name(name) else { continue };
            if value_str(Some(&p), "author") != alt {
                continue;
            }
            let ext = Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            let stem = &name[..name.len() - ext.len()];
            let core_len = get_core_name(name).len();
            let suffix = &stem[core_len.min(stem.len())..];
            let want = format!(
                "{}-{}-{}-{}{}{}",
                format!("{} {}", value_str(Some(&p), "date"), value_str(Some(&p), "time")),
                value_str(Some(&p), "typeTag"),
                safe_name(main, Some(60)),
                value_str(Some(&p), "caption"),
                suffix,
                ext
            );
            if want != *name {
                renames.push((name.clone(), want));
            }
        }
        let mut renamed_to: HashMap<String, String> = HashMap::new();
        for (from, to) in renames {
            let src = src_dir.join(&from);
            let dst = src_dir.join(&to);
            if !src.exists() {
                continue;
            }
            if dst.exists() && dst != src {
                out.details.push(format!("[警告] 改作者名撞名，已保留原名：{from} → {to}"));
                continue;
            }
            match move_file_safe(&src, &dst) {
                Ok(()) => {
                    out.renamed_files += 1;
                    renamed_to.insert(from, to);
                }
                Err(e) => out.details.push(format!("[警告] 文件名改作者失败：{from}：{e}")),
            }
        }
        let files: Vec<String> = names_now.iter().map(|n| renamed_to.get(n).cloned().unwrap_or_else(|| n.clone())).collect();

        // ② 作品目录名
        let old_base = src_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let first = files.first().cloned().unwrap_or_else(|| old_base.clone());
        let want_core = safe_name(&get_core_name(&first), Some(120));
        let kept_base = safe_name(&old_base, Some(120));
        let core_named = old_base == safe_name(&core, Some(120));
        let dest_dir_name = if exclusive {
            if core_named { want_core } else { kept_base }
        } else {
            let meta = obj_field(&w, "meta");
            let fallback = {
                let caption = value_str(w.get("parsed"), "caption");
                if caption.is_empty() { core.clone() } else { strip_album_suffix(caption) }
            };
            safe_name(
                meta.and_then(|m| m.get("title")).filter(|v| js_truthy(v)).map(js_string).as_deref().unwrap_or(&fallback),
                Some(120),
            )
        };
        let dest_root = media.join(&main_dir_name);
        let dest_abs = dest_root.join(&dest_dir_name);

        if dir == format!("{main_dir_name}/{dest_dir_name}") {
            let existing = read_work_meta(&src_dir).or_else(|| obj_field(&w, "meta").cloned()).unwrap_or_default();
            let current_author = existing.get("author").map(js_string).unwrap_or_default();
            if current_author.trim() != main {
                let mut patch = existing;
                patch.insert("schema".into(), json!(WORK_META_SCHEMA));
                patch.insert("author".into(), json!(main));
                if write_work_meta(&src_dir, &patch).is_ok() {
                    out.meta_written += 1;
                }
            }
            out.details.push(format!("[跳过] 已经在主号目录下：{dir}"));
            continue;
        }
        if dest_abs.exists() {
            out.failed += 1;
            out.details.push(format!("[跳过] 主号下已有同名作品文件夹：{main_dir_name}/{dest_dir_name}"));
            continue;
        }

        let mut final_abs: Option<PathBuf> = None;
        if exclusive {
            match move_dir_safe(&src_dir, &dest_abs) {
                Ok(()) => {
                    out.moved += 1;
                    final_abs = Some(dest_abs.clone());
                }
                Err(e) => {
                    out.failed += 1;
                    out.details.push(format!("[失败] 搬进主号目录：{dir}：{e}"));
                }
            }
        } else {
            let _ = fs::create_dir_all(&dest_abs);
            let mut done: Vec<String> = Vec::new();
            let mut err: Option<String> = None;
            for name in &files {
                let src = src_dir.join(name);
                if !src.exists() {
                    continue;
                }
                match move_file_safe(&src, &dest_abs.join(name)) {
                    Ok(()) => done.push(name.clone()),
                    Err(e) => {
                        err = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = err {
                for name in &done {
                    let _ = fs::rename(dest_abs.join(name), src_dir.join(name));
                }
                if fs::read_dir(&dest_abs).map(|rd| rd.count() == 0).unwrap_or(false) {
                    let _ = fs::remove_dir(&dest_abs);
                }
                out.failed += 1;
                out.details.push(format!("[失败] 按文件搬进主号目录（已回滚）：{core}：{e}"));
            } else if done.is_empty() {
                let _ = fs::remove_dir(&dest_abs);
                out.failed += 1;
                out.details.push(format!("[失败] 没有可搬的文件：{core}"));
            } else {
                out.moved += 1;
                final_abs = Some(dest_abs.clone());
            }
        }
        let Some(final_abs) = final_abs else { continue };

        // ③ 身份牌
        let existing = read_work_meta(&final_abs).or_else(|| obj_field(&w, "meta").cloned()).unwrap_or_default();
        let parsed = w.get("parsed").cloned();
        let scanned = scan_attach_audio(&final_abs, &files);
        let audio = merge_audio(
            existing.get("audio"),
            &scanned,
            Some(|a: &Value| {
                let file = a.get("file").and_then(Value::as_str).unwrap_or("");
                !file.is_empty() && !file.contains('/') && final_abs.join(file).exists()
            }),
        );
        let mut patch = existing;
        patch.insert("schema".into(), json!(WORK_META_SCHEMA));
        if !patch.get("id").map(js_truthy).unwrap_or(false) {
            patch.insert("id".into(), json!(make_work_id(parsed.as_ref(), &core)));
        }
        if !patch.get("title").map(js_truthy).unwrap_or(false) {
            let caption = value_str(parsed.as_ref(), "caption");
            let title = if caption.is_empty() { core.clone() } else { strip_album_suffix(caption) };
            patch.insert("title".into(), json!(title));
        }
        patch.insert("author".into(), json!(main));
        for (k, pk) in [("date", "date"), ("time", "time"), ("type", "typeTag"), ("caption", "caption")] {
            if !patch.get(k).map(js_truthy).unwrap_or(false) {
                patch.insert(k.into(), json!(value_str(parsed.as_ref(), pk)));
            }
        }
        patch.insert("files".into(), json!(files));
        patch.insert("audio".into(), Value::Array(audio));
        match write_work_meta(&final_abs, &patch) {
            Ok(()) => out.meta_written += 1,
            Err(e) => out.details.push(format!("[警告] 身份牌写入失败：{core}：{e}")),
        }
    }
    out
}

fn cleanup_author_dirs(media: &Path, names: &[String]) -> usize {
    let set: HashSet<String> = names.iter().map(|n| safe_name(n, Some(100))).collect();
    let removed = cleanup_empty_dirs(media, &set);
    let mut total = removed;
    for n in names {
        total += prune_dead_shells_up(media, &safe_name(n, Some(100)));
    }
    total
}

// ---------------------------------------------------------------------------
// 注册表更新
// ---------------------------------------------------------------------------

fn sync_author_entities(reg: &mut Map<String, Value>, main_name: &str, from_names: &[String]) -> usize {
    let names: Vec<String> = from_names
        .iter()
        .filter(|n| !n.is_empty() && n.as_str() != main_name)
        .cloned()
        .collect();
    if names.is_empty() {
        return 0;
    }
    let mut changed = 0usize;
    let mut main_id: Option<Value> = reg
        .get("authors")
        .and_then(Value::as_array)
        .and_then(|authors| authors.iter().find(|a| value_str(Some(a), "name") == main_name))
        .and_then(|a| a.get("id"))
        .cloned();
    let mut transfer_ids: Vec<Option<Value>> = Vec::new();
    {
        let Some(authors) = reg.get_mut("authors").and_then(Value::as_array_mut) else {
            return 0;
        };
        for from in names {
            let Some(idx) = authors.iter().position(|a| value_str(Some(a), "name") == from) else {
                continue;
            };
            if main_id.is_some() {
                transfer_ids.push(authors[idx].get("id").cloned());
                authors.remove(idx);
            } else {
                if let Some(obj) = authors[idx].as_object_mut() {
                    obj.insert("name".into(), json!(main_name));
                    main_id = obj.get("id").cloned();
                }
            }
            changed += 1;
        }
    }
    if !transfer_ids.is_empty() {
        if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
            for b in bindings.values_mut() {
                let Some(b) = b.as_object_mut() else { continue };
                let matches = transfer_ids
                    .iter()
                    .any(|id| id.is_some() && b.get("authorId") == id.as_ref());
                if matches {
                    b.insert("authorId".into(), main_id.clone().unwrap_or(Value::Null));
                }
            }
        }
    }
    changed
}

fn purge_author_registry(root: &Path, author_name: &str, path_prefix: &str) -> usize {
    let Ok(mut reg) = load_registry(root) else { return 0 };
    let mut cleaned = 0usize;
    if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
        let keys: Vec<String> = bindings.keys().cloned().collect();
        for k in keys {
            if k.starts_with(path_prefix) {
                bindings.remove(&k);
                cleaned += 1;
            }
        }
    }
    if let Some(authors) = reg.get_mut("authors").and_then(Value::as_array_mut) {
        authors.retain(|a| value_str(Some(a), "name") != author_name);
    }
    if let Some(aliases) = reg.get_mut("aliases").and_then(Value::as_array_mut) {
        aliases.retain(|a| value_str(Some(a), "main") != author_name && value_str(Some(a), "alt") != author_name);
    }
    if let Some(profiles) = reg.get_mut("profiles").and_then(Value::as_object_mut) {
        profiles.remove(&format!("name:{author_name}"));
    }
    if let Some(pins) = reg.get_mut("pins").and_then(Value::as_array_mut) {
        let key = format!("name:{author_name}");
        pins.retain(|p| p.as_str() != Some(key.as_str()));
    }
    if let Some(group_of) = reg.get_mut("authorGroupOf").and_then(Value::as_object_mut) {
        group_of.remove(&format!("name:{author_name}"));
    }
    let _ = save_registry(root, &reg);
    cleaned
}

// ---------------------------------------------------------------------------
// 归类 / 独立作品目录
// ---------------------------------------------------------------------------

fn is_standalone_work_dir(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else { return false };
    let mut has_meta = false;
    for e in rd.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            return false;
        }
        if name == WORK_META_FILE {
            has_meta = true;
            continue;
        }
        if name == AUTHOR_META_FILE {
            continue;
        }
        let ext = Path::new(&name)
            .extension()
            .map(|x| x.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !is_media_ext(&ext) && !is_attach_audio(&name) {
            return false;
        }
    }
    has_meta
}

fn find_standalone_work_dirs(media: &Path, wanted: &str, max_depth: usize) -> Vec<String> {
    let mut hits = Vec::new();
    if wanted.is_empty() {
        return hits;
    }
    fn walk(dir: &Path, media: &Path, wanted: &str, depth: usize, max_depth: usize, hits: &mut Vec<String>) {
        if depth > max_depth {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let abs = e.path();
            if name == wanted && is_standalone_work_dir(&abs) {
                hits.push(rel_of(media, &abs));
            }
            walk(&abs, media, wanted, depth + 1, max_depth, hits);
        }
    }
    walk(media, media, wanted, 0, max_depth, &mut hits);
    hits
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn handle(root: &Path, method: &str, path_and_query: &str, body: &[u8]) -> Outcome {
    let (path, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, q),
        None => (path_and_query, ""),
    };
    let media = media_root(root);
    let say = |status: u16, v: Value| handled(status, v);

    // ---- 板块 ----
    if method == "GET" && path == "/api/shelves/meta" {
        return say(200, json!({ "ok": true, "icons": SHELF_ICONS, "colors": SHELF_COLORS }));
    }
    if method == "GET" && path == "/api/shelves" {
        let reg = match load_registry(root) {
            Ok(r) => r,
            Err(e) => return fail(500, e),
        };
        return say(200, json!({ "ok": true, "shelves": reg.get("shelves").cloned().unwrap_or(json!([])) }));
    }
    if method == "DELETE" && path.starts_with("/api/shelves/") && path != "/api/shelves/order" {
        let id = path.rsplit('/').next().unwrap_or("");
        let mut reg = match load_registry(root) {
            Ok(r) => r,
            Err(e) => return fail(500, e),
        };
        let shelf_list = reg.get("shelves").and_then(Value::as_array).cloned().unwrap_or_default();
        let idx = shelf_list.iter().position(|s| value_str(Some(s), "id") == id);
        let Some(idx) = idx else {
            return fail(400, "板块不存在");
        };
        if let Some(arr) = reg.get_mut("shelves").and_then(Value::as_array_mut) {
            arr.remove(idx);
        }
        if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
            let keys: Vec<String> = bindings.keys().cloned().collect();
            for k in keys {
                if let Some(b) = bindings.get_mut(&k).and_then(Value::as_object_mut) {
                    let mut empty_shelves = false;
                    if let Some(shelves) = b.get_mut("shelves").and_then(Value::as_array_mut) {
                        shelves.retain(|s| s.as_str() != Some(id));
                        if shelves.is_empty() {
                            b.remove("shelves");
                            empty_shelves = true;
                        }
                    } else {
                        empty_shelves = true;
                    }
                    let no_author = !b.get("authorId").map(js_truthy).unwrap_or(false);
                    let no_cat = !b.get("categoryId").map(js_truthy).unwrap_or(false);
                    if no_author && no_cat && empty_shelves {
                        bindings.remove(&k);
                    }
                }
            }
        }
        if let Err(e) = save_registry(root, &reg) {
            return fail(500, e);
        }
        let _ = sync_all_module_meta(root, &reg);
        return say(200, json!({ "ok": true }));
    }

    // ---- 注册表 ----
    if method == "GET" && path == "/api/registry" {
        rehydrate_bindings(root);
        let reg = match load_registry(root) {
            Ok(r) => r,
            Err(e) => return fail(500, e),
        };
        return say(200, json!({ "ok": true, "registry": reg }));
    }

    // ---- 作者分类 ----
    if method == "POST" && path == "/api/author-groups" {
        let body = match body_map(body) {
            Ok(m) => m,
            Err(o) => return o,
        };
        let action = str_field(&body, "action");
        let mut reg = match load_registry(root) {
            Ok(r) => r,
            Err(e) => return fail(500, e),
        };
        if !reg.get("authorGroups").map(|v| v.is_array()).unwrap_or(false) {
            reg.insert("authorGroups".into(), json!([]));
        }
        if !reg.get("authorGroupOf").map(|v| v.is_object()).unwrap_or(false) {
            reg.insert("authorGroupOf".into(), json!({}));
        }
        let ok_resp = |reg: &Map<String, Value>, extra: Option<Map<String, Value>>| {
            let mut out = Map::new();
            out.insert("ok".into(), json!(true));
            out.insert("groups".into(), reg.get("authorGroups").cloned().unwrap_or(json!([])));
            out.insert("groupOf".into(), reg.get("authorGroupOf").cloned().unwrap_or(json!({})));
            if let Some(extra) = extra {
                for (k, v) in extra {
                    out.insert(k, v);
                }
            }
            Value::Object(out)
        };
        if action == "create" || action == "rename" {
            let name = trim_field(&body, "name");
            if name.is_empty() {
                return fail(400, "分类名不能为空");
            }
            if name.chars().count() > 20 {
                return fail(400, "分类名不超过 20 字");
            }
            let id = if action == "rename" { trim_field(&body, "id") } else { String::new() };
            let groups = reg.get("authorGroups").and_then(Value::as_array).cloned().unwrap_or_default();
            if action == "rename" && !groups.iter().any(|g| value_str(Some(g), "id") == id) {
                return fail(404, "分类不存在（可能已被删除）");
            }
            if groups.iter().any(|g| value_str(Some(g), "name") == name && value_str(Some(g), "id") != id) {
                return fail(400, format!("已存在同名分类：{name}"));
            }
            if let Some(arr) = reg.get_mut("authorGroups").and_then(Value::as_array_mut) {
                if action == "create" {
                    arr.push(json!({ "id": gen_id("ag"), "name": name, "createdAt": now_ms() }));
                } else {
                    for g in arr.iter_mut() {
                        if value_str(Some(g), "id") == id {
                            g.as_object_mut().unwrap().insert("name".into(), json!(name));
                        }
                    }
                }
            }
            if let Err(e) = save_registry(root, &reg) {
                return fail(500, e);
            }
            return say(200, ok_resp(&reg, None));
        }
        if action == "delete" {
            let id = trim_field(&body, "id");
            if id.is_empty() {
                return fail(400, "缺少分类标识");
            }
            if let Some(arr) = reg.get_mut("authorGroups").and_then(Value::as_array_mut) {
                arr.retain(|g| value_str(Some(g), "id") != id);
            }
            if let Some(of) = reg.get_mut("authorGroupOf").and_then(Value::as_object_mut) {
                of.retain(|_, v| v.as_str() != Some(id.as_str()));
            }
            if let Err(e) = save_registry(root, &reg) {
                return fail(500, e);
            }
            return say(200, ok_resp(&reg, None));
        }
        if action == "assign" {
            let list: Vec<String> = as_array(body.get("authors"))
                .map(|a| a.iter().map(js_string).map(|s| js_trim(&s)).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default();
            if list.is_empty() {
                return fail(400, "没有选中任何作者");
            }
            let gid = trim_field(&body, "groupId");
            let groups = reg.get("authorGroups").and_then(Value::as_array).cloned().unwrap_or_default();
            if !gid.is_empty() && !groups.iter().any(|g| value_str(Some(g), "id") == gid) {
                return fail(400, "分类不存在（可能已被删除）");
            }
            if let Some(of) = reg.get_mut("authorGroupOf").and_then(Value::as_object_mut) {
                for a in &list {
                    let key = if a.starts_with("name:") || a.starts_with("dir:") {
                        a.clone()
                    } else {
                        format!("name:{a}")
                    };
                    if gid.is_empty() {
                        of.remove(&key);
                    } else {
                        of.insert(key, json!(gid));
                    }
                }
            }
            if let Err(e) = save_registry(root, &reg) {
                return fail(500, e);
            }
            let mut extra = Map::new();
            extra.insert("assigned".into(), json!(list.len()));
            extra.insert("groupId".into(), json!(gid));
            return say(200, ok_resp(&reg, Some(extra)));
        }
        return fail(400, format!("未知操作：{action}"));
    }

    // ---- 作者改名 / 合并 ----
    if method == "POST" && path == "/api/authors/merge" {
        if !media.is_dir() {
            return fail(400, "未配置有效的媒体目录");
        }
        let body = match body_map(body) {
            Ok(m) => m,
            Err(o) => return o,
        };
        let main = trim_field(&body, "main");
        let alts: Vec<String> = as_array(body.get("alts"))
            .map(|a| a.iter().map(|v| js_trim(&js_string(v))).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default();
        let keep_aliases = truthy_field(&body, "keepAliases");
        if main.is_empty() {
            return fail(400, "要先选一个主号");
        }
        let targets: Vec<String> = alts.into_iter().filter(|a| a != &main).collect();
        if targets.is_empty() {
            return fail(400, "至少要选一个要合并掉的小号");
        }
        let mut moved = 0;
        let mut renamed_files = 0;
        let mut meta_written = 0;
        let mut failed = 0;
        let mut details: Vec<String> = Vec::new();
        for alt in &targets {
            let r = merge_author_works(&media, &main, alt);
            moved += r.moved;
            renamed_files += r.renamed_files;
            meta_written += r.meta_written;
            failed += r.failed;
            for d in r.details {
                details.push(format!("@{alt} {d}"));
            }
        }
        let cleaned = cleanup_author_dirs(&media, &targets);
        let mut reg = match load_registry(root) {
            Ok(r) => r,
            Err(e) => return fail(500, e),
        };
        if !keep_aliases {
            if let Some(aliases) = reg.get_mut("aliases").and_then(Value::as_array_mut) {
                let mut next = Vec::new();
                for a in aliases.iter() {
                    let alt = value_str(Some(a), "alt");
                    let amain = value_str(Some(a), "main");
                    if targets.iter().any(|t| t == alt) {
                        continue;
                    }
                    let mut clone = a.clone();
                    if targets.iter().any(|t| t == amain) {
                        clone.as_object_mut().unwrap().insert("main".into(), json!(main));
                    }
                    let nm = value_str(Some(&clone), "main");
                    let na = value_str(Some(&clone), "alt");
                    if nm != na {
                        next.push(clone);
                    }
                }
                *aliases = next;
            }
        }
        if let Some(pins) = reg.get_mut("pins").and_then(Value::as_array_mut) {
            let main_id = format!("name:{main}");
            let alt_ids: HashSet<String> = targets.iter().map(|t| format!("name:{t}")).collect();
            let mut next: Vec<Value> = Vec::new();
            for p in pins.iter() {
                let s = p.as_str().unwrap_or("");
                let v = if alt_ids.contains(s) { main_id.clone() } else { s.to_string() };
                if !next.iter().any(|x| x.as_str() == Some(v.as_str())) {
                    next.push(json!(v));
                }
            }
            *pins = next;
        }
        if let Some(of) = reg.get_mut("authorGroupOf").and_then(Value::as_object_mut) {
            let main_key = format!("name:{main}");
            for alt in &targets {
                let alt_key = format!("name:{alt}");
                if let Some(gid) = of.get(&alt_key).cloned() {
                    if !of.get(&main_key).map(js_truthy).unwrap_or(false) {
                        of.insert(main_key.clone(), gid);
                    }
                }
                of.remove(&alt_key);
            }
        }
        sync_author_entities(&mut reg, &main, &targets);
        if let Err(e) = save_registry(root, &reg) {
            return fail(500, e);
        }
        let _ = sync_all_module_meta(root, &reg);
        return say(200, json!({
            "ok": true, "main": main, "merged": targets, "keepAliases": keep_aliases,
            "moved": moved, "renamedFiles": renamed_files, "metaWritten": meta_written, "failed": failed,
            "cleanedDirs": cleaned,
            "details": details.into_iter().take(100).collect::<Vec<_>>(),
        }));
    }

    if method == "POST" && path == "/api/authors/rename" {
        if !media.is_dir() {
            return fail(400, "未配置有效的媒体目录");
        }
        let body = match body_map(body) {
            Ok(m) => m,
            Err(o) => return o,
        };
        let from = trim_field(&body, "from");
        let to = trim_field(&body, "to");
        if from.is_empty() || to.is_empty() {
            return fail(400, "新旧作者名都要填");
        }
        if from == to {
            return fail(400, "新名字和原来一样");
        }
        if to.chars().count() > 80 {
            return fail(400, "作者名不超过 80 字");
        }
        let plan = cached_plan(&media);
        let exists = as_array(plan.get("authors")).map(|a| a.iter().any(|x| value_str(Some(x), "name") == from)).unwrap_or(false);
        if !exists {
            let n = claim_author_into_plan(&media, &from);
            let found = n > 0
                && as_array(build_plan(&media).get("authors"))
                    .map(|a| a.iter().any(|x| value_str(Some(x), "name") == from))
                    .unwrap_or(false);
            if !found {
                return fail(400, format!("没有名为「{from}」的作者"));
            }
        }
        let mut r = merge_author_works(&media, &to, &from);
        let cleaned = cleanup_author_dirs(&media, &[from.clone()]);
        let mut reg = match load_registry(root) {
            Ok(r) => r,
            Err(e) => return fail(500, e),
        };
        sync_author_entities(&mut reg, &to, &[from.clone()]);
        if let Some(aliases) = reg.get_mut("aliases").and_then(Value::as_array_mut) {
            let mut next = Vec::new();
            for a in aliases.iter() {
                let mut clone = a.clone();
                if value_str(Some(a), "main") == from {
                    clone.as_object_mut().unwrap().insert("main".into(), json!(to));
                }
                if value_str(Some(a), "alt") == from {
                    clone.as_object_mut().unwrap().insert("alt".into(), json!(to));
                }
                if value_str(Some(&clone), "main") != value_str(Some(&clone), "alt") {
                    next.push(clone);
                }
            }
            *aliases = next;
        }
        if let Some(profiles) = reg.get_mut("profiles").and_then(Value::as_object_mut) {
            let old_key = format!("name:{from}");
            let new_key = format!("name:{to}");
            if let Some(old) = profiles.get(&old_key).cloned() {
                let cur = profiles.get(&new_key).cloned().unwrap_or_else(|| json!({}));
                let mut merged = old.as_object().cloned().unwrap_or_default();
                if let Some(c) = cur.as_object() {
                    for (k, v) in c {
                        merged.insert(k.clone(), v.clone());
                    }
                }
                let note = cur
                    .get("note")
                    .filter(|v| js_truthy(v))
                    .cloned()
                    .or_else(|| old.get("note").filter(|v| js_truthy(v)).cloned())
                    .unwrap_or_else(|| json!(""));
                merged.insert("note".into(), note);
                profiles.insert(new_key, Value::Object(merged));
                profiles.remove(&old_key);
            }
        }
        if let Some(pins) = reg.get_mut("pins").and_then(Value::as_array_mut) {
            let old_id = format!("name:{from}");
            let new_id = format!("name:{to}");
            let mut next: Vec<Value> = Vec::new();
            for p in pins.iter() {
                let s = p.as_str().unwrap_or("");
                let v = if s == old_id { new_id.clone() } else { s.to_string() };
                if !next.iter().any(|x| x.as_str() == Some(v.as_str())) {
                    next.push(json!(v));
                }
            }
            *pins = next;
        }
        if let Some(of) = reg.get_mut("authorGroupOf").and_then(Value::as_object_mut) {
            let old_key = format!("name:{from}");
            let new_key = format!("name:{to}");
            if let Some(gid) = of.get(&old_key).cloned() {
                of.remove(&old_key);
                if !of.get(&new_key).map(js_truthy).unwrap_or(false) {
                    of.insert(new_key, gid);
                }
            }
        }
        if let Err(e) = save_registry(root, &reg) {
            return fail(500, e);
        }
        let _ = sync_all_module_meta(root, &reg);
        if r.failed > 0 && r.details.is_empty() {
            r.details.push(format!("[警告] {0} 件作品改名失败", r.failed));
        }
        return say(200, json!({
            "ok": true, "from": from, "to": to,
            "moved": r.moved, "renamedFiles": r.renamed_files, "metaWritten": r.meta_written, "failed": r.failed,
            "cleanedDirs": cleaned,
            "details": r.details.into_iter().take(100).collect::<Vec<_>>(),
        }));
    }

    // ---- 作品编辑 / 删除 ----
    if method == "POST" && path == "/api/work/edit" {
        return work_edit(root, &media, body);
    }
    if method == "POST" && path == "/api/work/delete" {
        return work_delete(root, &media, body);
    }
    if method == "POST" && path == "/api/author/delete" {
        return author_delete(root, &media, body);
    }

    // ---- 归档 ----
    if method == "GET" && path == "/api/archive/scan" {
        if !media.is_dir() {
            return fail(200, "未配置有效的媒体目录");
        }
        if wants_fresh(query) {
            crate::plan::invalidate_plan_cache();
        }
        rehydrate_bindings(root);
        let plan = cached_plan(&media);
        let mut out = plan.as_object().cloned().unwrap_or_default();
        out.insert("ok".into(), json!(true));
        return say(200, Value::Object(out));
    }
    if method == "POST" && path == "/api/archive/apply" {
        return archive_apply(root, &media, body);
    }
    if method == "POST" && path == "/api/archive/clean-orphans" {
        return clean_orphans(&media, body);
    }

    // ---- 归类 ----
    if method == "GET" && path == "/api/classify/scan" {
        if !media.is_dir() {
            return fail(200, "未配置有效的媒体目录");
        }
        let groups = classify_groups(&media);
        let file_count: usize = groups
            .iter()
            .map(|g| g.get("count").and_then(Value::as_u64).unwrap_or(0) as usize)
            .sum();
        return say(200, json!({
            "ok": true, "groups": groups, "groupCount": groups.len(), "fileCount": file_count,
        }));
    }
    if method == "POST" && path == "/api/classify/apply" {
        return classify_apply(&media, body);
    }

    // ---- 重复件 ----
    if method == "GET" && path == "/api/dups" {
        if !media.is_dir() {
            return fail(400, "未配置有效的媒体目录");
        }
        rehydrate_bindings(root);
        let scan = collect_media(root, &media);
        return say(200, json!({
            "ok": true, "groups": scan.groups, "dupCount": scan.dups.len(),
            "savedBytes": scan.saved_bytes, "scannedAt": now_ms(),
        }));
    }
    if method == "POST" && path == "/api/dups/clean" {
        return dups_clean(root, &media, body);
    }

    // ---- 扫描 ----
    if method == "GET" && path == "/api/scan" {
        if !media.is_dir() {
            return fail(200, "未配置有效的媒体目录，请在首页设置");
        }
        if wants_fresh(query) {
            crate::plan::invalidate_plan_cache();
        }
        rehydrate_bindings(root);
        let scan = collect_media(root, &media);
        return say(200, json!({
            "ok": true, "mediaDir": media.to_string_lossy(), "count": scan.files.len(),
            "files": scan.files, "dupCount": scan.dups.len(), "dupList": scan.dups,
            "dupGroups": scan.groups, "savedBytes": scan.saved_bytes,
        }));
    }
    if method == "GET" && path == "/api/media/stat" {
        if !media.is_dir() {
            return fail(200, "未配置有效的媒体目录");
        }
        rehydrate_bindings(root);
        let scan = collect_media(root, &media);
        let total_size: u64 = scan.files.iter().map(|f| f.get("size").and_then(Value::as_u64).unwrap_or(0)).sum();
        let latest = scan
            .files
            .iter()
            .map(|f| f.get("mtimeMs").and_then(Value::as_u64).unwrap_or(0))
            .max()
            .unwrap_or(0);
        return say(200, json!({
            "ok": true, "files": scan.files.len(), "totalSize": total_size, "latestMtime": latest,
            "dupCount": scan.dups.len(), "dupList": scan.dups, "savedBytes": scan.saved_bytes,
        }));
    }

    // ---- 导入 ----
    if method == "POST" && path == "/api/import/preview" {
        return import_preview(&media, body);
    }
    if method == "POST" && path == "/api/import/apply" {
        return import_apply(root, &media, body);
    }

    // ---- 背景音乐 ----
    if method == "POST" && path == "/api/work/bgm" {
        return bgm_add(&media, body);
    }
    if method == "POST" && path == "/api/work/bgm/remove" {
        return bgm_remove(&media, body);
    }
    if method == "POST" && path == "/api/work/bgm/upload" {
        return bgm_upload(&media, query, body);
    }

    Outcome::Fallback
}

// ---------------------------------------------------------------------------
// 作品编辑 / 删除 / 作者删除
// ---------------------------------------------------------------------------

fn work_edit(root: &Path, media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let items: Vec<Value> = if body.get("items").map(|v| v.is_array()).unwrap_or(false) {
        as_array(body.get("items")).cloned().unwrap_or_default()
    } else {
        vec![Value::Object(body)]
    };
    let _ = root;
    let mut renamed_dirs = 0usize;
    let mut renamed_files = 0usize;
    let mut meta_written = 0usize;
    let mut author_works_changed = 0usize;
    let mut failed = 0usize;
    let mut details: Vec<String> = Vec::new();
    let mut touched: HashSet<String> = HashSet::new();

    for it in &items {
        let it_map = it.as_object().cloned().unwrap_or_default();
        let rel = str_field(&it_map, "rel");
        if rel.is_empty() {
            failed += 1;
            details.push("[跳过] 缺少文件路径".into());
            continue;
        }
        let want_title = match field(&it_map, "title") {
            None | Some(Value::Null) => None,
            Some(v) => Some(js_trim(&js_string(v))),
        };
        let want_author = match field(&it_map, "author") {
            None | Some(Value::Null) => None,
            Some(v) => Some(js_trim(&js_string(v))),
        };
        if let Some(t) = &want_title {
            if t.is_empty() || t.chars().count() > 120 {
                failed += 1;
                details.push("[跳过] 作品名不能为空且不超过 120 字".into());
                continue;
            }
        }
        if let Some(a) = &want_author {
            if a.is_empty() || a.chars().count() > 80 {
                failed += 1;
                details.push("[跳过] 作者名不能为空且不超过 80 字".into());
                continue;
            }
        }
        let Some(work) = locate_work(media, &rel) else {
            failed += 1;
            details.push(format!("[失败] 找不到该文件对应的作品（请重新扫描后再试）：{rel}"));
            continue;
        };
        let author_name = value_str(Some(&work), "author").to_string();
        if !work.get("inOwnDir").map(js_truthy).unwrap_or(false) {
            failed += 1;
            details.push(format!("[跳过] 这件作品没有自己的文件夹（散装），请先用「整理文件」归档：{}", value_str(Some(&work), "core")));
            continue;
        }
        let old_title = work
            .get("meta")
            .and_then(|m| m.get("title"))
            .filter(|v| js_truthy(v))
            .map(js_string)
            .unwrap_or_else(|| value_str(Some(&work), "core").to_string());
        let target_title = want_title.clone().unwrap_or_else(|| old_title.clone());
        let target_author = want_author.clone().filter(|a| !a.is_empty()).unwrap_or_else(|| author_name.clone());
        let author_changed = target_author != author_name;
        let do_files = !it_map.get("renameFiles").map(|v| v == &json!(false)).unwrap_or(false);

        let list: Vec<Value> = if author_changed && !it_map.get("applyAuthorToAll").map(|v| v == &json!(false)).unwrap_or(false) {
            let plan = build_plan(media);
            as_array(plan.get("authors"))
                .and_then(|authors| authors.iter().find(|a| value_str(Some(a), "name") == author_name))
                .and_then(|a| a.get("works"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_else(|| vec![work.clone()])
        } else {
            vec![work.clone()]
        };
        let list: Vec<Value> = list
            .into_iter()
            .filter(|w| w.get("inOwnDir").map(js_truthy).unwrap_or(false))
            .collect();
        let target_core = value_str(Some(&work), "core").to_string();
        let target_dir = value_str(Some(&work), "dir").to_string();

        for w in &list {
            let is_target = value_str(Some(w), "core") == target_core
                && value_str(Some(w), "dir") == target_dir;
            let w_dir = value_str(Some(w), "dir").to_string();
            let w_core = value_str(Some(w), "core").to_string();
            let new_title = if is_target {
                target_title.clone()
            } else {
                w.get("meta")
                    .and_then(|m| m.get("title"))
                    .filter(|v| js_truthy(v))
                    .map(js_string)
                    .unwrap_or_else(|| w_core.clone())
            };
            let cur_dir_abs = if w_dir.is_empty() { media.to_path_buf() } else { abs_of(media, &w_dir) };
            if !cur_dir_abs.exists() {
                failed += 1;
                details.push(format!("[跳过] 目录不存在：{w_dir}"));
                continue;
            }
            let names: Vec<String> = as_array(w.get("files"))
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|f| value_str(Some(f), "name").to_string())
                .collect();
            let mut files_now = names.clone();
            if is_target && do_files && new_title != old_title {
                let assigned = assign_file_names(&new_title, &names);
                files_now = Vec::new();
                for (from, to) in assigned {
                    let src = cur_dir_abs.join(&from);
                    if !src.exists() {
                        files_now.push(from);
                        continue;
                    }
                    let mut dst = cur_dir_abs.join(&to);
                    if same_path(&src, &dst) {
                        files_now.push(to);
                        continue;
                    }
                    if dst.exists() {
                        let ext = Path::new(&to).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                        let stem = &to[..to.len() - ext.len()];
                        let mut i = 2;
                        loop {
                            let cand = cur_dir_abs.join(format!("{stem} ({i}){ext}"));
                            if !cand.exists() {
                                dst = cand;
                                break;
                            }
                            i += 1;
                        }
                    }
                    match move_file_safe(&src, &dst) {
                        Ok(()) => {
                            renamed_files += 1;
                            files_now.push(dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(to));
                        }
                        Err(e) => {
                            failed += 1;
                            details.push(format!("[失败] {from}：{e}"));
                            files_now.push(from);
                        }
                    }
                }
            }

            let want_dir_name = safe_name(&new_title, Some(120));
            let want_author_dir = safe_name(&target_author, Some(100));
            let dest_dir_abs = media.join(&want_author_dir).join(&want_dir_name);
            let mut final_dir_abs = Some(cur_dir_abs.clone());
            if !same_path(&cur_dir_abs, &dest_dir_abs) {
                if dest_dir_abs.exists() {
                    failed += 1;
                    details.push(format!("[跳过] 目标已存在同名作品文件夹：{want_author_dir}/{want_dir_name}"));
                    final_dir_abs = None;
                } else {
                    match move_dir_safe(&cur_dir_abs, &dest_dir_abs) {
                        Ok(()) => {
                            renamed_dirs += 1;
                            final_dir_abs = Some(dest_dir_abs.clone());
                            if !w_dir.is_empty() {
                                touched.insert(w_dir.clone());
                                if let Some(parent) = cur_dir_abs.parent() {
                                    let parent_rel = rel_of(media, parent);
                                    if !parent_rel.is_empty() && parent_rel != "." {
                                        touched.insert(parent_rel);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            failed += 1;
                            details.push(format!("[失败] 文件夹改名/移动：{w_dir} → {want_author_dir}/{want_dir_name}：{e}"));
                            final_dir_abs = None;
                        }
                    }
                }
            }
            let Some(final_dir_abs) = final_dir_abs else { continue };

            let existing = read_work_meta(&final_dir_abs).or_else(|| obj_field(w, "meta").cloned()).unwrap_or_default();
            let parsed = w.get("parsed").cloned();
            let scanned = scan_attach_audio(&final_dir_abs, &files_now);
            let audio = merge_audio(
                existing.get("audio"),
                &scanned,
                Some(|a: &Value| {
                    let file = a.get("file").and_then(Value::as_str).unwrap_or("");
                    !file.is_empty() && !file.contains('/') && final_dir_abs.join(file).exists()
                }),
            );
            let mut patch = existing;
            patch.insert("schema".into(), json!(WORK_META_SCHEMA));
            if !patch.get("id").map(js_truthy).unwrap_or(false) {
                patch.insert("id".into(), json!(make_work_id(parsed.as_ref(), &w_core)));
            }
            patch.insert("title".into(), json!(new_title));
            patch.insert("author".into(), json!(target_author));
            for (k, pk) in [("date", "date"), ("time", "time"), ("type", "typeTag"), ("caption", "caption")] {
                if !patch.get(k).map(js_truthy).unwrap_or(false) {
                    patch.insert(k.into(), json!(value_str(parsed.as_ref(), pk)));
                }
            }
            patch.insert("files".into(), json!(files_now));
            patch.insert("audio".into(), Value::Array(audio));
            match write_work_meta(&final_dir_abs, &patch) {
                Ok(()) => meta_written += 1,
                Err(e) => details.push(format!("[警告] 身份牌写入失败：{new_title}：{e}")),
            }
        }
        if author_changed {
            author_works_changed += list.len();
        }
    }

    let cleaned = cleanup_after_archive(media, &touched);
    handled(200, json!({
        "ok": true, "renamedDirs": renamed_dirs, "renamedFiles": renamed_files,
        "metaWritten": meta_written, "authorWorksChanged": author_works_changed, "failed": failed,
        "cleanedDirs": cleaned,
        "details": details.into_iter().take(100).collect::<Vec<_>>(),
    }))
}

fn work_delete(root: &Path, media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let rel = str_field(&body, "rel");
    if rel.is_empty() {
        return fail(400, "缺少文件路径");
    }
    let _ = root;
    let Some(work) = locate_work(media, &rel) else {
        return fail(400, "找不到该文件对应的作品（请重新扫描后再试）");
    };
    let author_name = value_str(Some(&work), "author").to_string();
    let dir = value_str(Some(&work), "dir").to_string();
    let core = value_str(Some(&work), "core").to_string();

    if !work.get("inOwnDir").map(js_truthy).unwrap_or(false) {
        let dir_abs = if dir.is_empty() { media.to_path_buf() } else { abs_of(media, &dir) };
        if !inside(media, &dir_abs) {
            return fail(400, "作品目录不在媒体根以内，已拒绝删除");
        }
        let mut removed_files = 0usize;
        let mut removed_rels: Vec<String> = Vec::new();
        for f in as_array(work.get("files")).cloned().unwrap_or_default() {
            let name = value_str(Some(&f), "name");
            let abs = dir_abs.join(name);
            if !inside(media, &abs) {
                continue;
            }
            if abs.exists() && fs::remove_file(&abs).is_ok() {
                removed_files += 1;
            }
            removed_rels.push(if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") });
        }
        let mut cleaned_bindings = 0usize;
        if let Ok(mut reg) = load_registry(root) {
            if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
                for r in &removed_rels {
                    if bindings.remove(r).is_some() {
                        cleaned_bindings += 1;
                    }
                }
            }
            let _ = save_registry(root, &reg);
        }
        let pruned = prune_dead_shells_up(media, &dir);
        let mut cleaned_shell = false;
        if dir_abs != media {
            let rest: Vec<String> = fs::read_dir(&dir_abs)
                .map(|rd| {
                    rd.filter_map(Result::ok)
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .filter(|n| !n.starts_with('.'))
                        .collect()
                })
                .unwrap_or_default();
            if rest.len() == 1 && rest[0] == WORK_META_FILE {
                let meta = read_work_meta(&dir_abs).unwrap_or_default();
                let files = as_array(meta.get("files")).cloned().unwrap_or_default();
                if files.iter().all(|f| !dir_abs.join(js_string(f)).exists()) {
                    let _ = fs::remove_file(dir_abs.join(WORK_META_FILE));
                    if fs::remove_dir(&dir_abs).is_ok() {
                        cleaned_shell = true;
                    }
                }
            } else if rest.is_empty() && fs::remove_dir(&dir_abs).is_ok() {
                cleaned_shell = true;
            }
        }
        cleaned_shell = cleaned_shell || pruned > 0;
        return handled(200, json!({
            "ok": true, "dir": if dir.is_empty() { "(媒体根)" } else { &dir }, "core": core,
            "author": author_name, "files": removed_files, "cleanedBindings": cleaned_bindings,
            "scattered": true, "cleanedShell": cleaned_shell,
        }));
    }

    let dir_abs = abs_of(media, &dir);
    if dir_abs == media || !inside(media, &dir_abs) {
        return fail(400, "作品目录不在媒体根以内，已拒绝删除");
    }
    let file_count = fs::read_dir(&dir_abs)
        .map(|rd| rd.filter_map(Result::ok).filter(|e| !e.file_name().to_string_lossy().starts_with('.')).count())
        .unwrap_or(0);
    if !rm_path(&dir_abs, true) {
        return fail(500, "删除失败：目录被占用或路径异常");
    }
    let pruned = prune_dead_shells_up(media, &dir);
    let mut cleaned_bindings = 0usize;
    if let Ok(mut reg) = load_registry(root) {
        let prefix = format!("{dir}/");
        if let Some(bindings) = reg.get_mut("bindings").and_then(Value::as_object_mut) {
            let keys: Vec<String> = bindings.keys().cloned().collect();
            for k in keys {
                if k.starts_with(&prefix) {
                    bindings.remove(&k);
                    cleaned_bindings += 1;
                }
            }
        }
        let _ = save_registry(root, &reg);
    }
    handled(200, json!({
        "ok": true, "dir": dir, "core": core, "author": author_name,
        "files": file_count, "cleanedBindings": cleaned_bindings, "prunedShells": pruned,
    }))
}

fn author_delete(root: &Path, media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let name = trim_field(&body, "name");
    if name.is_empty() {
        return fail(400, "缺少作者名");
    }
    let plan = cached_plan(media);
    let author = as_array(plan.get("authors"))
        .and_then(|list| list.iter().find(|a| value_str(Some(a), "name") == name).cloned());
    let Some(author) = author else {
        let wanted = safe_name(&name, Some(100));
        let cands = find_standalone_work_dirs(media, &wanted, 4);
        if cands.len() > 1 {
            return fail(400, format!(
                "找到 {} 个同名的目录，无法确定要删哪一个，已拒绝删除：{}",
                cands.len(),
                cands.iter().take(5).cloned().collect::<Vec<_>>().join("、")
            ));
        }
        if cands.is_empty() {
            let guess = media.join(&wanted);
            let mut hint = String::new();
            if inside(media, &guess) && guess.exists() {
                hint = format!(
                    "　媒体根下有「{}」目录，但里面的作品认不出作者（身份牌没写作者、文件名也解析不出），核验不过；请先用「整理文件」把作品归位，再回来删",
                    wanted
                );
            }
            return fail(400, format!("没有名为「{name}」的作者（请重新扫描后再试）{hint}"));
        }
        let fb_rel = cands[0].clone();
        let fb_abs = abs_of(media, &fb_rel);
        if !inside(media, &fb_abs) || fb_abs == media {
            return fail(400, "作者目录不在媒体根以内，已拒绝删除");
        }
        let mut fb_files = 0usize;
        let mut fb_bytes = 0u64;
        if let Ok(rd) = fs::read_dir(&fb_abs) {
            for e in rd.filter_map(Result::ok) {
                let nm = e.file_name().to_string_lossy().to_string();
                if nm.starts_with('.') || nm == WORK_META_FILE {
                    continue;
                }
                fb_files += 1;
                fb_bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
        if !rm_path(&fb_abs, true) {
            return fail(500, format!("删除失败：「{fb_rel}」删除失败（可能被占用）"));
        }
        let cleaned = purge_author_registry(root, &name, &format!("{fb_rel}/"));
        return handled(200, json!({
            "ok": true, "author": name, "dir": fb_rel, "standalone": true,
            "removedWorks": 1, "removedFiles": fb_files, "removedBytes": fb_bytes,
            "skippedWorks": [], "cleanedBindings": cleaned,
        }));
    };

    let author_dir_rel = safe_name(&name, Some(100));
    let author_dir_abs = media.join(&author_dir_rel);
    if author_dir_abs == media || !inside(media, &author_dir_abs) {
        return fail(400, "作者目录不在媒体根以内，已拒绝删除");
    }
    if !author_dir_abs.exists() {
        return fail(400, format!(
            "媒体根下没有「{author_dir_rel}」目录（该作者的作品还没归档，散装件请用「整理文件」处理）"
        ));
    }
    let works = as_array(author.get("works")).cloned().unwrap_or_default();
    let mut known_dirs: Vec<PathBuf> = Vec::new();
    let mut in_dir_works = 0usize;
    for w in &works {
        let dir = value_str(Some(w), "dir");
        if dir == author_dir_rel || dir.starts_with(&(author_dir_rel.clone() + "/")) {
            in_dir_works += 1;
            known_dirs.push(abs_of(media, dir));
        }
    }
    let mut unknown: Vec<String> = Vec::new();
    fn verify(dir: &Path, rel: &str, author_dir_abs: &Path, known: &[PathBuf], unknown: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(dir) else {
            unknown.push(format!("{rel}（读取失败）"));
            return;
        };
        for e in rd.filter_map(Result::ok) {
            let nm = e.file_name().to_string_lossy().to_string();
            if nm.starts_with('.') {
                continue;
            }
            if nm == AUTHOR_META_FILE && dir == author_dir_abs {
                continue;
            }
            let abs = dir.join(&nm);
            let rel_path = if rel.is_empty() { nm.clone() } else { format!("{rel}/{nm}") };
            let inside_work = known.iter().any(|kd| &abs == kd || abs.starts_with(kd));
            let above_work = !inside_work && known.iter().any(|kd| kd.starts_with(&abs));
            if !inside_work && !above_work {
                unknown.push(rel_path);
                continue;
            }
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                verify(&abs, &rel_path, author_dir_abs, known, unknown);
            }
        }
    }
    verify(&author_dir_abs, &author_dir_rel, &author_dir_abs, &known_dirs, &mut unknown);
    if !unknown.is_empty() {
        return handled(400, json!({
            "ok": false,
            "reason": format!(
                "作者目录里发现 {} 个不被识别的内容，已整体拒绝删除（防止误删无关文件）：{}{}",
                unknown.len(),
                unknown.iter().take(5).cloned().collect::<Vec<_>>().join("、"),
                if unknown.len() > 5 { " 等" } else { "" }
            ),
            "unknown": unknown.iter().take(50).cloned().collect::<Vec<_>>(),
        }));
    }
    let skipped: Vec<Value> = works
        .iter()
        .filter(|w| {
            let d = value_str(Some(w), "dir");
            !(d == author_dir_rel || d.starts_with(&(author_dir_rel.clone() + "/")))
        })
        .map(|w| json!({
            "core": value_str(Some(w), "core"),
            "dir": if value_str(Some(w), "dir").is_empty() { "(媒体根)" } else { value_str(Some(w), "dir") },
        }))
        .collect();
    if !rm_path(&author_dir_abs, true) {
        return fail(500, "删除失败：目录被占用或路径异常");
    }
    let cleaned = purge_author_registry(root, &name, &format!("{author_dir_rel}/"));
    handled(200, json!({
        "ok": true, "author": name, "dir": author_dir_rel,
        "removedWorks": in_dir_works, "skippedWorks": skipped.into_iter().take(50).collect::<Vec<_>>(),
        "cleanedBindings": cleaned,
    }))
}

// ---------------------------------------------------------------------------
// 归档
// ---------------------------------------------------------------------------

fn archive_apply(root: &Path, media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let want: Option<HashSet<String>> = if body.get("authors").map(|v| v.is_array()).unwrap_or(false) {
        Some(string_array(&body, "authors").into_iter().collect())
    } else {
        None
    };
    let plan = build_plan(media);
    let authors = as_array(plan.get("authors")).cloned().unwrap_or_default();
    let targets: Vec<Value> = authors
        .into_iter()
        .filter(|a| want.as_ref().map(|w| w.contains(value_str(Some(a), "name"))).unwrap_or(true))
        .collect();

    let mut created = 0usize;
    let mut moved = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut renamed = 0usize;
    let mut meta_written = 0usize;
    let mut shelves_registered = 0usize;
    let mut audio_attached = 0usize;
    let mut details: Vec<String> = Vec::new();
    let mut touched: HashSet<String> = HashSet::new();
    let mut shelf_names: Vec<String> = Vec::new();

    for author in &targets {
        let author_name = value_str(Some(author), "name").to_string();
        let author_file_count = author.get("fileCount").and_then(Value::as_u64).unwrap_or(0) as usize;
        let author_dir = safe_name(&author_name, Some(100));
        let dest_root = media.join(&author_dir);
        if dest_root != media && !inside(media, &dest_root) {
            failed += author_file_count;
            details.push(format!("[失败] 路径越界，已跳过：{author_name}"));
            continue;
        }
        if !dest_root.exists() {
            if fs::create_dir_all(&dest_root).is_err() {
                failed += author_file_count;
                details.push(format!("[失败] 无法创建作者文件夹 {author_dir}"));
                continue;
            }
            created += 1;
        }
        // author.json：从源目录名里捞抖音号
        {
            let works = as_array(author.get("works")).cloned().unwrap_or_default();
            let mut seen: Vec<String> = Vec::new();
            for w in &works {
                let top = value_str(Some(w), "dir").split('/').next().unwrap_or("").trim().to_string();
                if !top.is_empty() && top != author_dir {
                    push_unique(&mut seen, &top);
                }
            }
            let id_from_folder = seen.iter().find_map(|n| {
                let id = parse_douyin_id_from_name(n);
                if id.is_empty() { None } else { Some(id) }
            });
            let cur = read_author_meta(&dest_root);
            let mut patch = Map::new();
            patch.insert("name".into(), json!(author_name));
            if let Some(id) = &id_from_folder {
                patch.insert("douyinId".into(), json!(id));
            }
            let need = match &cur {
                None => true,
                Some(m) => !m.get("douyinId").map(js_truthy).unwrap_or(false) && id_from_folder.is_some(),
            };
            if need {
                let _ = write_author_meta(&dest_root, &patch);
            }
        }

        let works = as_array(author.get("works")).cloned().unwrap_or_default();
        for work in &works {
            let core = value_str(Some(work), "core").to_string();
            let work_dir_name = safe_name(&core, Some(120));
            let src_dir_rel = value_str(Some(work), "dir").to_string();
            if !src_dir_rel.is_empty()
                && src_dir_rel != author_dir
                && src_dir_rel != format!("{author_dir}/{work_dir_name}")
            {
                touched.insert(src_dir_rel.clone());
            }
            let work_dir = dest_root.join(&work_dir_name);
            if !work_dir.exists() {
                if fs::create_dir_all(&work_dir).is_err() {
                    failed += work.get("fileCount").and_then(Value::as_u64).unwrap_or(0) as usize;
                    details.push(format!("[失败] 无法创建作品文件夹：{work_dir_name}"));
                    continue;
                }
            }
            let files = as_array(work.get("files")).cloned().unwrap_or_default();
            let mut landed: Vec<String> = Vec::new();
            for f in &files {
                let name = value_str(Some(&f), "name").to_string();
                let src = abs_of(media, &format!("{src_dir_rel}/{name}"));
                if !inside(media, &src) {
                    failed += 1;
                    continue;
                }
                if same_path(&src, &work_dir.join(&name)) {
                    skipped += 1;
                    landed.push(name);
                    continue;
                }
                let mut dst = work_dir.join(&name);
                if dst.exists() {
                    let ext = Path::new(&name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                    let stem = &name[..name.len() - ext.len()];
                    let mut i = 2;
                    loop {
                        let cand = work_dir.join(format!("{stem} ({i}){ext}"));
                        if !cand.exists() {
                            dst = cand;
                            break;
                        }
                        i += 1;
                    }
                    renamed += 1;
                }
                match move_file_safe(&src, &dst) {
                    Ok(()) => {
                        moved += 1;
                        landed.push(dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(name));
                    }
                    Err(e) => {
                        failed += 1;
                        details.push(format!("[失败] {name}：{e}"));
                        landed.push(name);
                    }
                }
            }

            let parsed = work.get("parsed").cloned();
            let existing = obj_field(work, "meta").cloned().or_else(|| read_work_meta(&work_dir)).unwrap_or_default();
            let scanned = scan_attach_audio(&work_dir, &landed);
            let alive = merge_audio(
                existing.get("audio"),
                &scanned,
                Some(|a: &Value| {
                    let file = a.get("file").and_then(Value::as_str).unwrap_or("");
                    !file.is_empty() && !file.contains('/') && work_dir.join(file).exists()
                }),
            );
            let rel_now = rel_of(media, &work_dir.join(landed.first().cloned().unwrap_or_default()));
            let reg = load_registry(root).unwrap_or_default();
            let mod_now = writes::module_meta_of(&reg, &rel_now);
            let mod_old = existing.get("module").and_then(Value::as_object).cloned().unwrap_or_default();
            let mod_old_classified = mod_old.get("classified").map(js_truthy).unwrap_or(false)
                || mod_old.get("shelves").and_then(Value::as_array).map(|a| !a.is_empty()).unwrap_or(false)
                || mod_old.get("category").map(js_truthy).unwrap_or(false);
            let mod_merged = if mod_now.get("classified").map(js_truthy).unwrap_or(false) || !mod_old_classified {
                mod_now
            } else {
                Value::Object(mod_old)
            };
            let caption = value_str(parsed.as_ref(), "caption");
            let title = if caption.is_empty() { core.clone() } else { strip_album_suffix(caption) };
            let mut shelves: Vec<Value> = Vec::new();
            if let Some(arr) = existing.get("shelves").and_then(Value::as_array) {
                for s in arr {
                    if js_truthy(s) && !shelves.contains(s) {
                        shelves.push(s.clone());
                    }
                }
            }
            if let Some(arr) = work.get("shelves").and_then(Value::as_array) {
                for s in arr {
                    if js_truthy(s) && !shelves.contains(s) {
                        shelves.push(s.clone());
                    }
                }
            }
            let mut meta = existing;
            meta.insert("schema".into(), json!(WORK_META_SCHEMA));
            if !meta.get("id").map(js_truthy).unwrap_or(false) {
                meta.insert("id".into(), json!(make_work_id(parsed.as_ref(), &core)));
            }
            meta.insert("title".into(), json!(title));
            meta.insert("author".into(), json!(author_name));
            // 旧实现 archive/apply 口径：文件名解析出的字段优先，缺失时才保留旧身份牌。
            for (k, pk) in [("date", "date"), ("time", "time"), ("type", "typeTag"), ("caption", "caption")] {
                let parsed_value = value_str(parsed.as_ref(), pk);
                let value = if parsed_value.is_empty() {
                    meta.get(k).cloned().unwrap_or_else(|| json!(""))
                } else {
                    json!(parsed_value)
                };
                meta.insert(k.into(), value);
            }
            meta.insert("files".into(), json!(landed));
            meta.insert("audio".into(), Value::Array(alive));
            meta.insert("shelves".into(), Value::Array(shelves.clone()));
            meta.insert("module".into(), mod_merged);
            match write_work_meta(&work_dir, &meta) {
                Ok(()) => meta_written += 1,
                Err(e) => details.push(format!("[警告] 身份牌写入失败（作品已归档）：{core}：{e}")),
            }
            for s in &shelves {
                if let Some(s) = s.as_str() {
                    push_unique(&mut shelf_names, s);
                }
            }
            audio_attached += meta.get("audio").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        }
    }

    // 分类目录 → 板块登记
    if !shelf_names.is_empty() {
        if let Ok(mut reg) = load_registry(root) {
            let palette = ["#fe2c55", "#3b82f6", "#8b5cf6", "#14b8a6", "#f97316", "#ec4899", "#22c55e", "#64748b"];
            let icons = ["fa-bookmark", "fa-heart", "fa-star", "fa-fire", "fa-gem", "fa-crown", "fa-bolt", "fa-eye"];
            let mut changed = false;
            if let Some(shelves) = reg.get_mut("shelves").and_then(Value::as_array_mut) {
                for name in &shelf_names {
                    if shelves.iter().any(|s| value_str(Some(s), "name") == *name) {
                        continue;
                    }
                    let idx = shelves.len();
                    shelves.push(json!({
                        "id": gen_id("sh"),
                        "name": name,
                        "icon": icons[idx % icons.len()],
                        "color": palette[idx % palette.len()],
                        "auto": true,
                    }));
                    shelves_registered += 1;
                    changed = true;
                }
            }
            if changed {
                let _ = save_registry(root, &reg);
            }
        }
    }

    let cleaned = cleanup_after_archive(media, &touched);
    handled(200, json!({
        "ok": true, "created": created, "moved": moved, "skipped": skipped, "failed": failed,
        "renamed": renamed, "metaWritten": meta_written, "shelvesRegistered": shelves_registered,
        "audioAttached": audio_attached, "authorCount": targets.len(), "cleanedDirs": cleaned,
        "details": details.into_iter().take(100).collect::<Vec<_>>(),
    }))
}

fn clean_orphans(media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = body_map(body).unwrap_or_default();
    let force = truthy_field(&body, "force");
    let mut name_count: HashMap<String, usize> = HashMap::new();
    fn index(dir: &Path, counts: &mut HashMap<String, usize>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => index(&e.path(), counts),
                Ok(t) if t.is_file() => *counts.entry(name).or_insert(0) += 1,
                _ => {}
            }
        }
    }
    index(media, &mut name_count);
    let mut removed = 0usize;
    let mut skipped: Vec<Value> = Vec::new();
    let mut removed_dirs: Vec<String> = Vec::new();
    fn clean(dir: &Path, rel: &str, media: &Path, force: bool, counts: &HashMap<String, usize>, removed: &mut usize, skipped: &mut Vec<Value>, removed_dirs: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let entries: Vec<fs::DirEntry> = rd.filter_map(Result::ok).collect();
        for e in &entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let child = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            clean(&e.path(), &child, media, force, counts, removed, skipped, removed_dirs);
        }
        if rel.is_empty() {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        let names: Vec<(String, bool)> = rd
            .filter_map(Result::ok)
            .map(|e| (e.file_name().to_string_lossy().to_string(), e.file_type().map(|t| t.is_file()).unwrap_or(false)))
            .filter(|(n, _)| !n.starts_with('.'))
            .collect();
        let has_meta = names.iter().any(|(n, is_file)| *is_file && n == WORK_META_FILE);
        let others = names.iter().filter(|(n, is_file)| !(*is_file && n == WORK_META_FILE)).count();
        if !has_meta || others > 0 {
            return;
        }
        let meta = read_work_meta(dir).unwrap_or_default();
        let files: Vec<String> = as_array(meta.get("files")).cloned().unwrap_or_default().iter().map(js_string).collect();
        let (action, reason) = if force {
            ("remove", String::new())
        } else if files.is_empty() {
            ("remove", "空壳残留（身份牌无文件清单，目录亦无媒体文件）".to_string())
        } else if files.iter().any(|f| dir.join(f).exists()) {
            ("skip", "本体文件仍在目录里".to_string())
        } else if !files.iter().any(|f| counts.get(f).copied().unwrap_or(0) > 0) {
            ("remove", "记录的文件在媒体库里已不存在（死壳）".to_string())
        } else {
            ("remove", String::new())
        };
        if action == "skip" {
            skipped.push(json!({ "dir": rel, "reason": reason }));
            return;
        }
        if rm_path(&dir.join(WORK_META_FILE), false) && rmdir_path(dir) {
            *removed += 1;
            removed_dirs.push(rel.to_string());
        } else {
            skipped.push(json!({ "dir": rel, "reason": "删除失败：目录被占用或路径异常" }));
        }
    }
    clean(media, "", media, force, &name_count, &mut removed, &mut skipped, &mut removed_dirs);
    handled(200, json!({
        "ok": true, "removed": removed, "skipped": skipped, "removedDirs": removed_dirs, "forced": force,
    }))
}

fn classify_apply(media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = body_map(body).unwrap_or_default();
    let want: Option<HashSet<String>> = if body.get("groups").map(|v| v.is_array()).unwrap_or(false) {
        Some(
            as_array(body.get("groups"))
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|g| format!("{}/{}", value_str(Some(g), "dir"), value_str(Some(g), "core")))
                .collect(),
        )
    } else {
        None
    };
    let scanned = classify_groups(media);
    let groups: Vec<Value> = scanned
        .into_iter()
        .filter(|g| {
            want.as_ref()
                .map(|w| w.contains(&format!("{}/{}", value_str(Some(g), "dir"), value_str(Some(g), "core"))))
                .unwrap_or(true)
        })
        .collect();
    let mut created = 0usize;
    let mut moved = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut details: Vec<String> = Vec::new();
    for g in &groups {
        let dir_rel = value_str(Some(g), "dir");
        let core = value_str(Some(g), "core");
        let count = g.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let base_dir = if dir_rel.is_empty() { media.to_path_buf() } else { abs_of(media, dir_rel) };
        if !inside(media, &base_dir) {
            failed += count;
            details.push(format!("路径越界，已跳过：{dir_rel}"));
            continue;
        }
        let target_dir = base_dir.join(core);
        if !target_dir.exists() {
            if fs::create_dir_all(&target_dir).is_err() {
                failed += count;
                details.push(format!("[失败] 无法创建文件夹 {core}"));
                continue;
            }
            created += 1;
            details.push(format!("[新建] {}{core}/", if dir_rel.is_empty() { String::new() } else { format!("{dir_rel}/") }));
        }
        for name in as_array(g.get("files")).map(|v| v.to_vec()).unwrap_or_default() {
            let name = js_string(&name);
            let src = base_dir.join(&name);
            let dst = target_dir.join(&name);
            if dst.exists() {
                skipped += 1;
                continue;
            }
            match move_file_safe(&src, &dst) {
                Ok(()) => moved += 1,
                Err(e) => {
                    failed += 1;
                    details.push(format!("[失败] {name}：{e}"));
                }
            }
        }
    }
    handled(200, json!({
        "ok": true, "created": created, "moved": moved, "skipped": skipped, "failed": failed,
        "details": details.into_iter().take(100).collect::<Vec<_>>(),
    }))
}

// ---------------------------------------------------------------------------
// 重复清理
// ---------------------------------------------------------------------------

fn dups_clean(root: &Path, media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = body_map(body).unwrap_or_default();
    let want = string_array(&body, "rels");
    if want.is_empty() {
        return fail(400, "没有要删除的文件");
    }
    let _ = root;
    let scan = collect_media(root, media);
    let want_set: HashSet<String> = want.iter().cloned().collect();
    // 组索引
    let groups = scan.groups;
    let mut group_of: HashMap<String, Value> = HashMap::new();
    let mut rec_of: HashMap<String, Value> = HashMap::new();
    for g in &groups {
        for f in as_array(g.get("files")).cloned().unwrap_or_default() {
            let rel = value_str(Some(&f), "rel").to_string();
            group_of.insert(rel.clone(), g.clone());
            rec_of.entry(rel).or_insert(f);
        }
    }
    let mut protected: HashSet<String> = HashSet::new();
    for g in &groups {
        let files = as_array(g.get("files")).cloned().unwrap_or_default();
        let all_wanted = !files.is_empty()
            && files.iter().all(|f| want_set.contains(value_str(Some(f), "rel")));
        if all_wanted {
            if let Some(keep) = g.get("keep").and_then(Value::as_str) {
                protected.insert(keep.to_string());
            }
        }
    }
    let mut removed = 0usize;
    let mut freed_bytes = 0u64;
    let mut skipped: Vec<Value> = Vec::new();
    let mut touched: HashSet<String> = HashSet::new();
    for rel in &want {
        let abs = abs_of(media, rel);
        if !inside(media, &abs) {
            skipped.push(json!({ "rel": rel, "reason": "路径越出媒体目录，已拒绝" }));
            continue;
        }
        if !group_of.contains_key(rel) {
            skipped.push(json!({ "rel": rel, "reason": "不在任何重复组里（可能已被处理过）" }));
            continue;
        }
        if protected.contains(rel) {
            skipped.push(json!({ "rel": rel, "reason": "这是该组最后一份（建议保留的原件），已跳过" }));
            continue;
        }
        let md = match fs::metadata(&abs) {
            Ok(m) if m.is_file() => m,
            _ => {
                skipped.push(json!({ "rel": rel, "reason": "文件已不存在" }));
                continue;
            }
        };
        if let Some(rec) = rec_of.get(rel) {
            let rec_size = rec.get("size").and_then(Value::as_u64).unwrap_or(0);
            if rec_size != md.len() {
                skipped.push(json!({ "rel": rel, "reason": "文件大小和清单记录不一致（文件已变动），已跳过" }));
                continue;
            }
            let rec_mtime = rec.get("mtimeMs").and_then(Value::as_u64).unwrap_or(0);
            let actual = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if rec_mtime > 0 && rec_mtime != actual {
                skipped.push(json!({ "rel": rel, "reason": "文件修改时间和清单记录不一致（文件已变动），已跳过" }));
                continue;
            }
        }
        if fs::remove_file(&abs).is_ok() {
            removed += 1;
            freed_bytes += md.len();
            if let Some(parent) = Path::new(rel).parent() {
                let d = parent.to_string_lossy().replace('\\', "/");
                if !d.is_empty() && d != "." {
                    touched.insert(d);
                }
            }
        } else {
            skipped.push(json!({ "rel": rel, "reason": "删除失败" }));
        }
    }
    let mut pruned = 0usize;
    for d in touched {
        pruned += prune_dead_shells_up(media, &d);
    }
    handled(200, json!({
        "ok": true, "removed": removed, "skipped": skipped, "freedBytes": freed_bytes, "prunedShells": pruned,
    }))
}

// ---------------------------------------------------------------------------
// 导入
// ---------------------------------------------------------------------------

struct ImportFile {
    rel: String,
    name: String,
    ext: String,
    size: u64,
}

fn collect_import_files(dir: &Path) -> Vec<ImportFile> {
    let mut out = Vec::new();
    fn walk(dir: &Path, rel: &str, out: &mut Vec<ImportFile>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            match e.file_type() {
                Ok(t) if t.is_dir() => walk(&e.path(), &r, out),
                Ok(t) if t.is_file() => {
                    let ext = Path::new(&name)
                        .extension()
                        .map(|x| x.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if !is_media_ext(&ext) && !is_attach_audio(&name) {
                        continue;
                    }
                    let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                    out.push(ImportFile { rel: r, name, ext, size });
                }
                _ => {}
            }
        }
    }
    walk(dir, "", &mut out);
    out
}

fn media_duplicate_key(name: &str, size: u64) -> String {
    let mut stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    // 导入时遇到同名会自动加 " (2)" / " (3)"；二次导入仍应识别成同一件作品。
    loop {
        let Some(open) = stem.rfind(" (") else { break };
        if !stem.ends_with(')') {
            break;
        }
        let inside = &stem[open + 2..stem.len() - 1];
        if inside.is_empty() || !inside.chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        stem.truncate(open);
    }
    format!("{}|{}", stem.to_lowercase(), size)
}

fn library_name_sizes(media: &Path) -> HashSet<String> {
    let plan = cached_plan(media);
    let mut set = HashSet::new();
    for a in as_array(plan.get("authors")).cloned().unwrap_or_default() {
        for w in as_array(a.get("works")).cloned().unwrap_or_default() {
            for f in as_array(w.get("files")).cloned().unwrap_or_default() {
                let name = value_str(Some(&f), "name");
                let size = f.get("size").and_then(Value::as_u64).unwrap_or(0);
                set.insert(media_duplicate_key(&name, size));
            }
        }
    }
    set
}

fn import_preview(media: &Path, body: &[u8]) -> Outcome {
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let src = str_field(&body, "src");
    let src_path = PathBuf::from(&src);
    if !src_path.is_dir() {
        return fail(400, format!("源文件夹不存在：{src}"));
    }
    let files = collect_import_files(&src_path);
    let total_bytes: u64 = files.iter().map(|f| f.size).sum();
    let lib_names = library_name_sizes(media);
    let dup_hint = files
        .iter()
        .filter(|f| lib_names.contains(&media_duplicate_key(&f.name, f.size)))
        .count();
    let id_map = collect_author_id_map(&src_path, 3);
    let mut seen: Vec<(String, String, usize)> = Vec::new();
    for f in &files {
        if let Some(p) = parse_media_name(&f.name) {
            let author = value_str(Some(&p), "author").to_string();
            if author.is_empty() || seen.iter().any(|(n, _, _)| n == &author) {
                continue;
            }
            let id = lookup_author_id(&id_map, &author);
            seen.push((author, id, 0));
        }
    }
    for entry in seen.iter_mut() {
        entry.2 = files
            .iter()
            .filter(|f| {
                parse_media_name(&f.name)
                    .map(|p| value_str(Some(&p), "author") == entry.0)
                    .unwrap_or(false)
            })
            .count();
    }
    seen.sort_by(|a, b| b.2.cmp(&a.2));
    let mut authors: Vec<Value> = seen
        .iter()
        .map(|(name, id, count)| json!({ "name": name, "douyinId": id, "count": count }))
        .collect();
    if authors.is_empty() && !files.is_empty() {
        if let Some(sa) = resolve_source_author(media, &src_path) {
            authors.push(json!({
                "name": value_str(Some(&sa), "name"),
                "douyinId": value_str(Some(&sa), "douyinId"),
                "count": files.len(),
            }));
        }
    }
    let identified = authors.iter().filter(|a| !value_str(Some(a), "douyinId").is_empty()).count();
    let list: Vec<Value> = files
        .iter()
        .take(500)
        .map(|f| {
            // 源目录绝对路径 + 相对路径，前端拼 /api/fs-thumb 后再取图；
            // 导入前就能看到画面，方便在导入/去重时确认到底是哪一件作品。
            json!({
                "rel": f.rel, "name": f.name, "ext": f.ext, "size": f.size,
                "abs": src_path.join(&f.rel).to_string_lossy().to_string(),
            })
        })
        .collect();
    handled(200, json!({
        "ok": true, "src": src, "count": files.len(), "totalBytes": total_bytes, "dupHint": dup_hint,
        "authors": authors, "identifiedIds": identified,
        "srcWritable": probe_dir_writable(&src_path),
        "files": list, "truncated": files.len() > 500,
    }))
}

fn import_apply(root: &Path, media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let src = str_field(&body, "src");
    let src_path = PathBuf::from(&src);
    let mode = if str_field(&body, "mode") == "copy" { "copy" } else { "move" };
    let target = if str_field(&body, "target") == "raw" { "raw" } else { "archive" };
    let skip_duplicates = body.get("skipDuplicates").and_then(Value::as_bool).unwrap_or(true);
    if !src_path.is_dir() {
        return fail(400, format!("源文件夹不存在：{src}"));
    }
    if same_path(&src_path, media) {
        return fail(400, "源就是媒体目录本身，无需导入");
    }
    if src_path.starts_with(media) {
        return fail(400, "源文件夹已在媒体目录内，无需导入");
    }

    let mut details: Vec<String> = Vec::new();
    let mut created = 0usize;
    let mut moved = 0usize;
    let mut copied = 0usize;
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut skipped_duplicates = 0usize;
    let mut stuck: Vec<Value> = Vec::new();
    let mut lib_dup_keys = library_name_sizes(media);
    let jobs = collect_import_files(&src_path);
    let total_files = jobs.len();
    // 用真实文件探测源目录可写性：目录级 create/delete 探测在部分受控目录会误报，
    // 而实际删文件是允许的。探测失败不阻断导入，只作为结果提示。
    let src_writable = if mode == "move" {
        match jobs.iter().find(|j| src_path.join(&j.rel).is_file()) {
            Some(j) => probe_file_removable(&src_path.join(&j.rel)),
            None => probe_dir_writable(&src_path),
        }
    } else {
        true
    };

    let staging_root = media.join("_imports");
    let src_id_map = collect_author_id_map(&src_path, 3);
    let src_author = resolve_source_author(media, &src_path);
    let mut landed_authors: Vec<String> = Vec::new();
    let mut landed_source: HashMap<String, String> = HashMap::new();
    let mut landed_work_dirs: HashMap<PathBuf, String> = HashMap::new();
    let mut imported: Vec<String> = Vec::new();
    let mut unplaced: Vec<String> = Vec::new();
    // 本次真正搬出过文件的源目录（含祖先，止于源根）：空壳清理只在这些目录里进行。
    let mut touched_dirs: HashSet<PathBuf> = HashSet::new();
    let _ = total_files;
    // 移动模式下把源目录里所有媒体的“最后尝试删除”统一延后重试：
    // 收录/杀软/资源管理器可能瞬时占用文件，第一次失败后在这里再扫一遍。

    let land_for = |file_rel: &str| -> PathBuf {
        let name = file_rel.rsplit('/').next().unwrap_or(file_rel);
        let parsed = parse_media_name(name);
        if target == "archive" {
            if let Some(p) = parsed.as_ref() {
                let author = value_str(Some(p), "author");
                let author_dir = safe_name(author, Some(100));
                let work_name = {
                    let w = work_name_of(p);
                    if w.is_empty() { author.to_string() } else { w }
                };
                return media.join(author_dir).join(safe_name(&work_name, Some(120)));
            }
            if let Some(sa) = &src_author {
                let rel_dir = file_rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                let stem = Path::new(name)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| name.to_string());
                let fallback = if rel_dir.is_empty() {
                    stem.clone()
                } else {
                    rel_dir.rsplit('/').next().unwrap_or("").to_string()
                };
                let work_name = {
                    let w = work_name_of(parsed.as_ref().unwrap_or(&Value::Null));
                    if w.is_empty() { fallback } else { w }
                };
                let work_name = if work_name.is_empty() { "未命名作品".to_string() } else { work_name };
                return media
                    .join(value_str(Some(sa), "dir"))
                    .join(safe_name(&work_name, Some(120)));
            }
        }
        let base = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        staging_root.join(safe_name(&base, Some(80)))
    };

    // 预建目录 + 已有文件名表
    let mut dir_names: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut bad_dirs: HashSet<PathBuf> = HashSet::new();
    for job in &jobs {
        let dest = land_for(&job.rel);
        if dir_names.contains_key(&dest) || bad_dirs.contains(&dest) {
            continue;
        }
        if !dest.exists() {
            if fs::create_dir_all(&dest).is_err() {
                bad_dirs.insert(dest.clone());
                details.push(format!("[失败] 无法创建目录 {}：", dest.display()));
                continue;
            }
            created += 1;
        }
        let set = fs::read_dir(&dest)
            .map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        dir_names.insert(dest, set);
    }

    for job in &jobs {
        let dup_key = media_duplicate_key(&job.name, job.size);
        if skip_duplicates && lib_dup_keys.contains(&dup_key) {
            skipped_duplicates += 1;
            continue;
        }
        let dest_dir = land_for(&job.rel);
        if bad_dirs.contains(&dest_dir) {
            failed += 1;
            continue;
        }
        let Some(names) = dir_names.get_mut(&dest_dir) else {
            failed += 1;
            continue;
        };
        let mut dst = dest_dir.join(&job.name);
        if names.contains(&job.name) {
            let ext = Path::new(&job.name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            let stem = &job.name[..job.name.len() - ext.len()];
            let mut i = 2;
            loop {
                let cand = format!("{stem} ({i}){ext}");
                if !names.contains(&cand) {
                    dst = dest_dir.join(&cand);
                    break;
                }
                i += 1;
            }
            renamed += 1;
        }
        names.insert(dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        let src_abs = src_path.join(&job.rel);
        let move_result = if mode == "move" {
            match move_file_safe(&src_abs, &dst) {
                Ok(()) => Ok(()),
                Err(me) => {
                    if dst.exists() && src_abs.exists() {
                        stuck.push(json!({
                            "name": job.name,
                            "reason": remove_fail_reason(&src_abs, src_writable),
                            "why": me,
                        }));
                        Ok(())
                    } else {
                        Err(me)
                    }
                }
            }
        } else {
            fs::copy(&src_abs, &dst).map(|_| ()).map_err(|e| e.to_string())
        };
        match move_result {
            Ok(()) => {
                lib_dup_keys.insert(dup_key);
                if mode == "move" {
                    // move_file_safe 在源文件被占用时会退化成复制并保留源文件；
                    // 此时只能算“复制入库”，不能对用户谎称已移动。
                    if src_abs.exists() {
                        copied += 1;
                    } else {
                        moved += 1;
                    }
                } else {
                    copied += 1;
                }
                let rel_landed = rel_of(media, &dst);
                // 记录源目录链（供 move 模式清理空壳 / 失效身份牌）
                {
                    let mut cur = src_abs.parent().map(Path::to_path_buf);
                    while let Some(d) = cur {
                        touched_dirs.insert(d.clone());
                        if same_path(&d, &src_path) {
                            break;
                        }
                        cur = d.parent().map(Path::to_path_buf);
                    }
                }
                // 记作者目录 / 源文件夹
                if target == "archive" {
                    if let Some(p) = parse_media_name(dst.file_name().and_then(|n| n.to_str()).unwrap_or("")) {
                        let _ = p;
                    }
                    let name = dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if let Some(p) = parse_media_name(&name) {
                        let author = value_str(Some(&p), "author");
                        if !author.is_empty() {
                            let author_dir = safe_name(author, Some(100));
                            push_unique(&mut landed_authors, &author_dir);
                            let top = job.rel.split('/').next().unwrap_or("");
                            let src_base = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            for cand in [top.to_string(), src_base] {
                                if cand.is_empty() {
                                    continue;
                                }
                                if !parse_douyin_id_from_name(&cand).is_empty() {
                                    landed_source.entry(author_dir.clone()).or_insert(cand);
                                    break;
                                }
                            }
                        }
                    }
                }
                if let Some(sa) = &src_author {
                    let sa_dir = value_str(Some(sa), "dir");
                    if rel_landed == sa_dir || rel_landed.starts_with(&(sa_dir.to_string() + "/")) {
                        push_unique(&mut landed_authors, sa_dir);
                        let base = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        landed_source.entry(sa_dir.to_string()).or_insert(base);
                    }
                }
                if rel_landed == rel_of(media, &staging_root)
                    || rel_landed.starts_with(&(rel_of(media, &staging_root) + "/"))
                {
                    unplaced.push(rel_landed.clone());
                }
                // 记下每个作品目录对应的源文件名：导入后要用它补建正确的 work.json，
                // 否则身份牌会用“目录名”当核心名，作者/日期丢失，作者面板就看不到人。
                let source_name = job.name.clone();
                let source_parsed = parse_media_name(&source_name);
                landed_work_dirs
                    .entry(dest_dir.clone())
                    .and_modify(|current| {
                        if parse_media_name(current).is_none() && source_parsed.is_some() {
                            *current = source_name.clone();
                        }
                    })
                    .or_insert(source_name);
                imported.push(rel_landed);
            }
            Err(e) => {
                failed += 1;
                details.push(format!("[失败] {}：{e}", job.name));
            }
        }
    }

    // 为每个新作品目录补/修身份牌：用源文件名解析作者、日期、标题、类型。
    // 以前只靠后续扫描发现目录并补牌，核心名变成目录标题，author 为空，作者面板自然找不到人。
    for (dir, source_name) in &landed_work_dirs {
        let stem = Path::new(source_name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| source_name.clone());
        let parsed = parse_media_name(source_name);
        let parsed_author = parsed
            .as_ref()
            .map(|p| value_str(Some(p), "author"))
            .unwrap_or_default();
        let author = if !parsed_author.is_empty() {
            parsed_author
        } else {
            src_author
                .as_ref()
                .map(|sa| value_str(Some(sa), "dir"))
                .filter(|s| !s.is_empty())
                .unwrap_or_default()
        };
        let _ = create_base_work_meta(dir, &stem, neutral_module(), &author);
    }

    // 移动模式：对仍残留的源文件做一次集中重试（短暂占用/索引锁通常会在此释放）。
    if mode == "move" {
        let mut still: Vec<Value> = Vec::new();
        for s in stuck.drain(..) {
            let name = value_str(Some(&s), "name");
            let mut found = None;
            for job in &jobs {
                if job.name == name {
                    found = Some(src_path.join(&job.rel));
                    break;
                }
            }
            let Some(path) = found else { still.push(s); continue };
            let mut deleted = false;
            for attempt in 0..4 {
                if !path.exists() {
                    deleted = true;
                    break;
                }
                if attempt > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(120 + attempt as u64 * 220));
                }
                if remove_source(&path).is_ok() {
                    deleted = true;
                    break;
                }
            }
            if deleted {
                if copied > 0 { copied -= 1; }
                moved += 1;
            } else {
                still.push(s);
            }
        }
        // 去掉重复计数：集中重试只是补删源文件，不改变已导入件数。
        if moved > imported.len() { moved = imported.len(); }
        stuck = still;
    }

    // 移动模式：清理源目录里的空壳
    let mut removed_empty_dirs = 0usize;
    let mut cleaned_source_meta = 0usize;
    if mode == "move" {
        // 只清理「本次真的搬过文件」的目录：避免误删用户源目录里本来就空的兄弟目录/身份牌。
        fn prune(dir: &Path, src: &Path, touched: &HashSet<PathBuf>, removed: &mut usize, cleaned_meta: &mut usize) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            let entries: Vec<fs::DirEntry> = rd.filter_map(Result::ok).collect();
            for e in &entries {
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false)
                    && !e.file_name().to_string_lossy().starts_with('.')
                {
                    prune(&e.path(), src, touched, removed, cleaned_meta);
                }
            }
            // 媒体/音频都搬走、只剩库自己的身份牌时，身份牌已经失效（它记录的文件都不在本目录了），
            // 一并清掉，否则作品文件夹永远非空、用户看到的就是“移动了但原目录没删掉”。
            if touched.contains(dir) {
                if let Ok(rd2) = fs::read_dir(dir) {
                    let files: Vec<fs::DirEntry> = rd2
                        .filter_map(Result::ok)
                        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                        .collect();
                    let has_media = files.iter().any(|e| {
                        let n = e.file_name().to_string_lossy().to_string();
                        let ext = Path::new(&n)
                            .extension()
                            .map(|x| x.to_string_lossy().to_lowercase())
                            .unwrap_or_default();
                        is_media_ext(&ext) || is_attach_audio(&n)
                    });
                    if !has_media {
                        for f in &files {
                            let n = f.file_name().to_string_lossy().to_string();
                            if n == WORK_META_FILE || n == AUTHOR_META_FILE {
                                if fs::remove_file(f.path()).is_ok() {
                                    *cleaned_meta += 1;
                                }
                            }
                        }
                    }
                }
            }
            if let Ok(mut rd3) = fs::read_dir(dir) {
                if rd3.next().is_none() {
                    let is_root = same_path(dir, src);
                    // 源根本身也允许删（移动完的文件夹没有保留价值）；但盘符根 / 无父目录的路径不碰。
                    if (!is_root || dir.parent().is_some()) && fs::remove_dir(dir).is_ok() {
                        *removed += 1;
                    }
                }
            }
        }
        prune(&src_path, &src_path, &touched_dirs, &mut removed_empty_dirs, &mut cleaned_source_meta);
    }
    let remaining_sources = if mode == "move" { Some(count_media_files(&src_path)) } else { None };

    // 移动后源目录仍有什么：用于前端如实说明「为什么原目录还在」。
    let mut leftover: Vec<String> = Vec::new();
    if mode == "move" && src_path.is_dir() {
        fn walk_left(dir: &Path, rel: &str, out: &mut Vec<String>) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd.filter_map(Result::ok) {
                let name = e.file_name().to_string_lossy().to_string();
                let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                match e.file_type() {
                    Ok(t) if t.is_dir() => walk_left(&e.path(), &r, out),
                    Ok(t) if t.is_file() => {
                        let ext = Path::new(&name)
                            .extension()
                            .map(|x| x.to_string_lossy().to_lowercase())
                            .unwrap_or_default();
                        // 这里只列“非媒体文件”；媒体文件由 remainingSources 单独统计，
                        // 不能把 .mp4 也标成“非媒体残留”误导用户。
                        if !is_media_ext(&ext) && !is_attach_audio(&name) && out.len() < 200 {
                            out.push(r);
                        }
                    }
                    _ => {}
                }
            }
        }
        walk_left(&src_path, "", &mut leftover);
    }
    let leftover_count = leftover.len();

    // 归档模式：清 _imports 下搬空的壳
    let mut cleared_staging_shells = 0usize;
    if target == "archive" && staging_root.exists() {
        fn sweep(dir: &Path, count: &mut usize) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            let entries: Vec<fs::DirEntry> = rd.filter_map(Result::ok).collect();
            for e in &entries {
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    sweep(&e.path(), count);
                }
            }
            let Ok(rd) = fs::read_dir(dir) else { return };
            let rest: Vec<String> = rd
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            if rest.len() == 1 && rest[0] == WORK_META_FILE {
                let meta = read_work_meta(dir).unwrap_or_default();
                let files = as_array(meta.get("files")).cloned().unwrap_or_default();
                if files.iter().all(|f| !dir.join(js_string(f)).exists())
                    && rm_path(&dir.join(WORK_META_FILE), false)
                    && rmdir_path(dir)
                {
                    *count += 1;
                }
            } else if rest.is_empty() {
                if rmdir_path(dir) {
                    *count += 1;
                }
            }
        }
        sweep(&staging_root, &mut cleared_staging_shells);
    }

    // 源文件夹名里的抖音号 → author.json / profiles
    let mut ids_written = 0usize;
    if target == "archive" {
        if let Ok(mut reg) = load_registry(root) {
            let mut dirty = false;
            for author_dir in &landed_authors {
                let abs = media.join(author_dir);
                let src_folder = landed_source.get(author_dir).cloned().unwrap_or_default();
                let id = if !src_folder.is_empty() {
                    parse_douyin_id_from_name(&src_folder)
                } else {
                    String::new()
                };
                let id = if id.is_empty() { lookup_author_id(&src_id_map, author_dir) } else { id };
                let meta = read_author_meta(&abs);
                match meta {
                    None => {
                        let mut patch = Map::new();
                        patch.insert("name".into(), json!(author_dir));
                        if !id.is_empty() {
                            patch.insert("douyinId".into(), json!(id));
                        }
                        let _ = write_author_meta(&abs, &patch);
                        if !id.is_empty() {
                            ids_written += 1;
                            let key = format!("name:{author_dir}");
                            if let Some(profiles) = reg.get_mut("profiles").and_then(Value::as_object_mut) {
                                let mut p = profiles
                                    .get(&key)
                                    .and_then(Value::as_object)
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        let mut m = Map::new();
                                        m.insert("douyinId".into(), json!(""));
                                        m.insert("douyinUrl".into(), json!(""));
                                        m.insert("note".into(), json!(""));
                                        m
                                    });
                                p.insert("douyinId".into(), json!(id));
                                profiles.insert(key, Value::Object(p));
                            }
                            dirty = true;
                        }
                    }
                    Some(m) => {
                        let has = m.get("douyinId").map(js_string).unwrap_or_default();
                        if !id.is_empty() && (has.is_empty() || has == *author_dir) {
                            let mut patch = m.clone();
                            patch.insert("name".into(), json!(author_dir));
                            patch.insert("douyinId".into(), json!(id));
                            let _ = write_author_meta(&abs, &patch);
                            ids_written += 1;
                            let key = format!("name:{author_dir}");
                            if let Some(profiles) = reg.get_mut("profiles").and_then(Value::as_object_mut) {
                                let mut p = profiles
                                    .get(&key)
                                    .and_then(Value::as_object)
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        let mut m = Map::new();
                                        m.insert("douyinId".into(), json!(""));
                                        m.insert("douyinUrl".into(), json!(""));
                                        m.insert("note".into(), json!(""));
                                        m
                                    });
                                p.insert("douyinId".into(), json!(id));
                                profiles.insert(key, Value::Object(p));
                            }
                            dirty = true;
                        }
                    }
                }
            }
            if dirty {
                let _ = save_registry(root, &reg);
            }
        }
    }

    let stuck_perm = stuck.iter().filter(|s| value_str(Some(s), "reason") == "perm").count();
    let stuck_count = stuck.len();
    handled(200, json!({
        "ok": true, "mode": mode, "target": target,
        "moved": moved, "copied": copied, "renamed": renamed, "failed": failed, "skippedDuplicates": skipped_duplicates, "created": created,
        "removedEmptyDirs": removed_empty_dirs, "clearedStagingShells": cleared_staging_shells,
        "cleanedSourceMeta": cleaned_source_meta,
        "stuck": stuck.into_iter().take(20).collect::<Vec<_>>(), "stuckCount": stuck_count,
        "stuckPerm": stuck_perm, "stuckBusy": stuck_count - stuck_perm, "srcWritable": src_writable,
        "remainingSources": remaining_sources,
        "leftoverCount": leftover_count,
        "leftover": leftover.iter().take(20).cloned().collect::<Vec<_>>(),
        "imported": imported, "idsWritten": ids_written, "unplaced": unplaced,
        "details": details.into_iter().take(100).collect::<Vec<_>>(),
    }))
}

// ---------------------------------------------------------------------------
// 背景音乐
// ---------------------------------------------------------------------------

fn bgm_add(media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let mode = if str_field(&body, "mode") == "move" { "move" } else { "copy" };
    let files = string_array(&body, "files");
    if files.is_empty() {
        return fail(400, "没有选中音频文件");
    }
    let rel = str_field(&body, "rel");
    let work_abs = abs_of(media, &rel);
    if !inside(media, &work_abs) {
        return fail(400, "作品路径越界");
    }
    if !work_abs.exists() {
        return fail(400, "作品文件不存在");
    }
    let work_dir = work_abs.parent().map(Path::to_path_buf).unwrap_or_else(|| media.to_path_buf());
    let mut added = 0usize;
    let mut renamed = 0usize;
    let mut skipped: Vec<Value> = Vec::new();
    let mut landed: Vec<String> = Vec::new();
    for src in &files {
        let src_path = PathBuf::from(src);
        if !is_attach_audio(src) {
            skipped.push(json!({ "file": src, "reason": "不是音频文件" }));
            continue;
        }
        if !src_path.exists() {
            skipped.push(json!({ "file": src, "reason": "源文件不存在" }));
            continue;
        }
        if same_path(&src_path.parent().unwrap_or(media), &work_dir) {
            skipped.push(json!({ "file": src, "reason": "已经在这个作品里" }));
            continue;
        }
        let base = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let mut dst = work_dir.join(&base);
        if dst.exists() {
            let ext = Path::new(&base).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            let stem = &base[..base.len() - ext.len()];
            let mut i = 2;
            loop {
                let cand = work_dir.join(format!("{stem} ({i}){ext}"));
                if !cand.exists() {
                    dst = cand;
                    break;
                }
                i += 1;
            }
            renamed += 1;
        }
        let result = if mode == "move" {
            move_file_safe(&src_path, &dst)
        } else {
            fs::copy(&src_path, &dst).map(|_| ()).map_err(|e| format!("写入失败：{e}"))
        };
        match result {
            Ok(()) => {
                added += 1;
                landed.push(dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
            }
            Err(e) => skipped.push(json!({ "file": src, "reason": format!("写入失败：{e}") })),
        }
    }
    let mut audio: Vec<Value> = Vec::new();
    if let Some(meta) = read_work_meta(&work_dir) {
        let mut names = media_files_in(&work_dir);
        names.retain(|n| !is_attach_audio(n));
        let scanned = scan_attach_audio(&work_dir, &names);
        audio = merge_audio(
            meta.get("audio"),
            &scanned,
            Some(|a: &Value| {
                let file = a.get("file").and_then(Value::as_str).unwrap_or("");
                !file.is_empty() && !file.contains('/') && work_dir.join(file).exists()
            }),
        );
        let mut patch = meta;
        patch.insert("schema".into(), json!(WORK_META_SCHEMA));
        patch.insert("audio".into(), Value::Array(audio.clone()));
        patch.insert("updatedAt".into(), json!(now_ms()));
        let _ = write_work_meta(&work_dir, &patch);
    }
    handled(200, json!({
        "ok": true, "added": added, "renamed": renamed, "skipped": skipped, "audio": audio, "landed": landed,
    }))
}

fn bgm_remove(media: &Path, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let body = match body_map(body) {
        Ok(m) => m,
        Err(o) => return o,
    };
    let name = Path::new(&str_field(&body, "file"))
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let work_abs = abs_of(media, &str_field(&body, "rel"));
    if !work_abs.starts_with(media) {
        return fail(400, "作品路径越界");
    }
    let work_dir = work_abs.parent().map(Path::to_path_buf).unwrap_or_else(|| media.to_path_buf());
    if !is_attach_audio(&name) {
        return fail(400, "不是音频文件");
    }
    let target = work_dir.join(&name);
    if !target.exists() {
        return fail(400, "文件不存在");
    }
    if fs::remove_file(&target).is_err() {
        return fail(500, "删除失败：文件被占用");
    }
    let mut audio: Vec<Value> = Vec::new();
    if let Some(meta) = read_work_meta(&work_dir) {
        let names = media_files_in(&work_dir);
        let scanned = scan_attach_audio(&work_dir, &names);
        audio = merge_audio(
            meta.get("audio"),
            &scanned,
            Some(|a: &Value| {
                let file = a.get("file").and_then(Value::as_str).unwrap_or("");
                !file.is_empty() && !file.contains('/') && work_dir.join(file).exists()
            }),
        );
        let mut patch = meta;
        patch.insert("schema".into(), json!(WORK_META_SCHEMA));
        patch.insert("audio".into(), Value::Array(audio.clone()));
        patch.insert("updatedAt".into(), json!(now_ms()));
        let _ = write_work_meta(&work_dir, &patch);
    }
    handled(200, json!({ "ok": true, "audio": audio }))
}

fn query_param(query: &str, key: &str) -> String {
    for part in query.split('&') {
        if let Some((k, v)) = part.split_once('=') {
            if k == key {
                return percent_encoding::percent_decode_str(v)
                    .decode_utf8_lossy()
                    .to_string();
            }
        }
    }
    String::new()
}

fn bgm_upload(media: &Path, query: &str, body: &[u8]) -> Outcome {
    if !media.is_dir() {
        return fail(400, "未配置有效的媒体目录");
    }
    let rel = query_param(query, "rel");
    let raw_name = query_param(query, "name");
    let name = Path::new(&raw_name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let work_abs = abs_of(media, &rel);
    if !inside(media, &work_abs) {
        return fail(400, "作品路径越界");
    }
    if !work_abs.exists() {
        return fail(400, "作品文件不存在");
    }
    if !is_attach_audio(&name) {
        return fail(400, "不是音频文件");
    }
    if name.is_empty() {
        return fail(400, "缺少文件名");
    }
    if body.is_empty() {
        return fail(400, "文件内容为空");
    }
    let work_dir = work_abs.parent().map(Path::to_path_buf).unwrap_or_else(|| media.to_path_buf());
    let mut dst = work_dir.join(&name);
    if dst.exists() {
        let ext = Path::new(&name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let stem = &name[..name.len() - ext.len()];
        let mut i = 2;
        loop {
            let cand = work_dir.join(format!("{stem} ({i}){ext}"));
            if !cand.exists() {
                dst = cand;
                break;
            }
            i += 1;
        }
    }
    let part = dst.with_extension(format!("{}.part", dst.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()));
    if let Err(e) = fs::write(&part, body) {
        return fail(500, format!("写入失败：{e}"));
    }
    if let Err(e) = fs::rename(&part, &dst) {
        let _ = fs::remove_file(&part);
        return fail(500, format!("写入失败：{e}"));
    }
    let mut audio: Vec<Value> = Vec::new();
    if let Some(meta) = read_work_meta(&work_dir) {
        let names = media_files_in(&work_dir);
        let scanned = scan_attach_audio(&work_dir, &names);
        audio = merge_audio(
            meta.get("audio"),
            &scanned,
            Some(|a: &Value| {
                let file = a.get("file").and_then(Value::as_str).unwrap_or("");
                !file.is_empty() && !file.contains('/') && work_dir.join(file).exists()
            }),
        );
        let mut patch = meta;
        patch.insert("schema".into(), json!(WORK_META_SCHEMA));
        patch.insert("audio".into(), Value::Array(audio.clone()));
        patch.insert("updatedAt".into(), json!(now_ms()));
        let _ = write_work_meta(&work_dir, &patch);
    }
    handled(200, json!({
        "ok": true,
        "file": dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        "audio": audio,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_seq_prefix_and_id_tail() {
        assert_eq!(strip_seq_prefix("3.3_Hello"), "Hello");
        assert_eq!(strip_seq_prefix("2.0_uim"), "uim");
        assert_eq!(strip_seq_prefix("12-好"), "好");
        assert_eq!(strip_seq_prefix("3.3 Hello"), "3.3 Hello");

        let (name, id) = parse_author_folder_name("3.3_张三 抖音号: abc_123");
        assert_eq!((name.as_str(), id.as_str()), ("张三", "abc_123"));

        let (name, id) = parse_author_folder_name("0.1_张三 douyin id: zz99");
        assert_eq!((name.as_str(), id.as_str()), ("张三", "zz99"));

        let (name, id) = parse_author_folder_name("张三（abc_123）");
        assert_eq!((name.as_str(), id.as_str()), ("张三", "abc_123"));

        let (name, id) = parse_author_folder_name("\u{feff}普通作者名");
        assert_eq!((name.as_str(), id.as_str()), ("普通作者名", ""));
    }

    #[test]
    fn natural_sort_orders_numbers_numerically() {
        let mut names = vec!["作品_10.mp4", "作品_2.mp4", "作品_1.mp4"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, vec!["作品_1.mp4", "作品_2.mp4", "作品_10.mp4"]);
    }

    #[test]
    fn work_id_is_stable_and_prefixed() {
        let parsed = json!({ "date": "2024-01-02", "time": "12.30.00", "author": "张三" });
        let a = make_work_id(Some(&parsed), "2024-01-02 12.30.00-图文-张三-文案");
        let b = make_work_id(Some(&parsed), "2024-01-02 12.30.00-图文-张三-文案");
        assert_eq!(a, b);
        assert!(a.starts_with("w_20240102_123000_"));
    }

    #[test]
    fn safe_paths_stay_inside_media_root() {
        let media = Path::new("C:/lib/media");
        assert!(inside(media, &media.join("a").join("b.mp4")));
        assert!(!inside(media, Path::new("C:/lib/media2/x.mp4")));
    }
    fn temp_library(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("lumen-admin-test-{tag}-{nonce}"));
        fs::create_dir_all(root.join("server")).unwrap();
        fs::create_dir_all(root.join("media")).unwrap();
        fs::write(
            root.join("server/config.json"),
            br#"{"mediaDir":"media"}"#,
        )
        .unwrap();
        let reg = crate::writes::normalize_registry(Map::new());
        crate::writes::save_registry(&root, &reg).unwrap();
        root
    }

    fn touch(dir: &Path, name: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, b"media-bytes").unwrap();
        p
    }

    fn call_admin(root: &Path, method: &str, path: &str, body: Value) -> Value {
        match handle(root, method, path, &serde_json::to_vec(&body).unwrap()) {
            Outcome::Handled(_, v) => v,
            Outcome::Fallback => panic!("route not handled: {method} {path}"),
        }
    }

    #[test]
    fn archive_apply_moves_scattered_work_into_author_folder() {
        let root = temp_library("archive");
        let media = root.join("media");
        touch(&media.join("散装"), "2024-01-02 12.00.00-图文-张三-文案.mp4");

        let scan = call_admin(&root, "GET", "/api/archive/scan", json!({}));
        assert_eq!(scan.get("ok").and_then(Value::as_bool), Some(true));
        let authors = scan.get("authors").and_then(Value::as_array).unwrap();
        assert!(authors.iter().any(|a| value_str(Some(a), "name") == "张三"));

        let res = call_admin(&root, "POST", "/api/archive/apply", json!({ "authors": ["张三"] }));
        assert_eq!(res.get("ok").and_then(Value::as_bool), Some(true));
        assert_eq!(res.get("moved").and_then(Value::as_u64), Some(1));
        let work_dir = media.join("张三").join("2024-01-02 12.00.00-图文-张三-文案");
        assert!(work_dir.join("2024-01-02 12.00.00-图文-张三-文案.mp4").is_file());
        let meta = read_work_meta(&work_dir).unwrap();
        assert_eq!(meta.get("author").map(js_string).unwrap(), "张三");
        assert_eq!(meta.get("title").map(js_string).unwrap(), "文案");
        assert_eq!(meta.get("files").and_then(Value::as_array).unwrap().len(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn work_edit_renames_files_and_moves_dir() {
        let root = temp_library("edit");
        let media = root.join("media");
        let dir = media.join("张三").join("2024-01-02 12.00.00-图文-张三-文案");
        let file = touch(&dir, "2024-01-02 12.00.00-图文-张三-文案.mp4");
        let rel = rel_of(&media, &file);

        let res = call_admin(
            &root,
            "POST",
            "/api/work/edit",
            json!({ "rel": rel, "title": "新标题", "author": "王五" }),
        );
        assert_eq!(res.get("ok").and_then(Value::as_bool), Some(true));
        assert_eq!(res.get("renamedDirs").and_then(Value::as_u64), Some(1));
        assert_eq!(res.get("renamedFiles").and_then(Value::as_u64), Some(1));

        let new_dir = media.join("王五").join("新标题");
        assert!(new_dir.join("新标题.mp4").is_file());
        assert!(!dir.exists());
        let meta = read_work_meta(&new_dir).unwrap();
        assert_eq!(meta.get("title").map(js_string).unwrap(), "新标题");
        assert_eq!(meta.get("author").map(js_string).unwrap(), "王五");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dups_clean_removes_copy_but_keeps_original() {
        let root = temp_library("dups");
        let media = root.join("media");
        let dir = media.join("李四");
        let original = touch(&dir, "2024-01-03 09.00.00-视频-李四-另一条.mp4");
        let copy = touch(&dir, "2024-01-03 09.00.00-视频-李四-另一条_2.mp4");

        let list = call_admin(&root, "GET", "/api/dups", json!({}));
        assert!(list.get("dupCount").and_then(Value::as_u64).unwrap_or(0) >= 1);
        let copy_rel = rel_of(&media, &copy);
        let res = call_admin(&root, "POST", "/api/dups/clean", json!({ "rels": [copy_rel] }));
        assert_eq!(res.get("removed").and_then(Value::as_u64), Some(1));
        assert!(original.is_file());
        assert!(!copy.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_shelf_cleans_bindings() {
        let root = temp_library("shelf");
        let media = root.join("media");
        let file = touch(&media.join("张三"), "2024-01-02 12.00.00-图文-张三-文案.mp4");
        let rel = rel_of(&media, &file);
        let mut reg = load_registry(&root).unwrap();
        reg.insert("shelves".into(), json!([{ "id": "s1", "name": "收藏" }]));
        reg.insert("bindings".into(), json!({ rel.clone(): { "shelves": ["s1"] } }));
        save_registry(&root, &reg).unwrap();

        let res = call_admin(&root, "DELETE", "/api/shelves/s1", json!({}));
        assert_eq!(res.get("ok").and_then(Value::as_bool), Some(true));
        let reg = load_registry(&root).unwrap();
        assert!(as_array(reg.get("shelves")).unwrap().is_empty());
        assert!(reg.get("bindings").and_then(Value::as_object).unwrap().is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn import_apply_lands_files_into_archive() {
        let root = temp_library("import");
        let media = root.join("media");
        let src = root.join("incoming");
        touch(&src, "2024-01-04 10.00.00-图文-赵六-导入作品.mp4");

        let preview = call_admin(
            &root,
            "POST",
            "/api/import/preview",
            json!({ "src": src.to_string_lossy() }),
        );
        assert_eq!(preview.get("count").and_then(Value::as_u64), Some(1));
        let authors = preview.get("authors").and_then(Value::as_array).unwrap();
        assert_eq!(value_str(Some(&authors[0]), "name"), "赵六");

        let res = call_admin(
            &root,
            "POST",
            "/api/import/apply",
            json!({ "src": src.to_string_lossy(), "mode": "move", "target": "archive" }),
        );
        assert_eq!(res.get("ok").and_then(Value::as_bool), Some(true));
        assert_eq!(res.get("moved").and_then(Value::as_u64), Some(1));
        assert!(media
            .join("赵六")
            .join("导入作品")
            .join("2024-01-04 10.00.00-图文-赵六-导入作品.mp4")
            .is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn import_move_removes_source_work_folder_and_stale_meta() {
        let root = temp_library("import-move");
        let media = root.join("media");
        let src = root.join("incoming");
        let work = src.join("赵六").join("作品A");
        touch(&work, "2024-01-04 10.00.00-图文-赵六-作品A.mp4");
        fs::write(
            work.join(WORK_META_FILE),
            r#"{"schema":3,"files":["2024-01-04 10.00.00-图文-赵六-作品A.mp4"]}"#.as_bytes(),
        )
        .unwrap();
        fs::write(work.join("说明.txt"), b"note").unwrap();

        let res = call_admin(
            &root,
            "POST",
            "/api/import/apply",
            json!({ "src": src.to_string_lossy(), "mode": "move", "target": "archive" }),
        );
        assert_eq!(res.get("moved").and_then(Value::as_u64), Some(1));
        assert!(!work.join("2024-01-04 10.00.00-图文-赵六-作品A.mp4").exists());
        // 媒体搬走后，记录这些文件的 work.json 已成死壳，应一并清掉
        assert!(!work.join(WORK_META_FILE).exists());
        assert_eq!(res.get("cleanedSourceMeta").and_then(Value::as_u64), Some(1));
        // 用户自己的非媒体文件不删，但要如实报出来
        assert!(work.join("说明.txt").is_file());
        assert_eq!(res.get("leftoverCount").and_then(Value::as_u64), Some(1));
        assert_eq!(res.get("remainingSources").and_then(Value::as_u64), Some(0));
        assert!(src.is_dir());
    }

    #[test]
    fn import_move_removes_emptied_source_root() {
        let root = temp_library("import-move-root");
        let media = root.join("media");
        let src = root.join("incoming");
        touch(&src.join("赵六").join("作品B"), "2024-01-05 10.00.00-图文-赵六-作品B.mp4");

        let res = call_admin(
            &root,
            "POST",
            "/api/import/apply",
            json!({ "src": src.to_string_lossy(), "mode": "move", "target": "archive" }),
        );
        assert_eq!(res.get("moved").and_then(Value::as_u64), Some(1));
        assert!(!src.exists());
        assert_eq!(res.get("leftoverCount").and_then(Value::as_u64), Some(0));
        assert!(media.join("赵六").exists());
    }

    #[test]
    fn author_delete_refuses_unknown_content() {
        let root = temp_library("author-delete");
        let media = root.join("media");
        let dir = media.join("张三").join("2024-01-02 12.00.00-图文-张三-文案");
        touch(&dir, "2024-01-02 12.00.00-图文-张三-文案.mp4");
        call_admin(&root, "GET", "/api/archive/scan", json!({ "fresh": 1 }));

        let res = call_admin(&root, "POST", "/api/author/delete", json!({ "name": "张三" }));
        assert_eq!(res.get("ok").and_then(Value::as_bool), Some(true));
        assert!(!media.join("张三").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn authors_rename_moves_work_and_rewrites_files() {
        let root = temp_library("rename");
        let media = root.join("media");
        let dir = media.join("小号").join("2024-01-02 12.00.00-图文-小号-文案");
        touch(&dir, "2024-01-02 12.00.00-图文-小号-文案.mp4");

        let res = call_admin(
            &root,
            "POST",
            "/api/authors/rename",
            json!({ "from": "小号", "to": "大号" }),
        );
        assert_eq!(res.get("ok").and_then(Value::as_bool), Some(true));
        assert_eq!(res.get("moved").and_then(Value::as_u64), Some(1));
        assert_eq!(res.get("renamedFiles").and_then(Value::as_u64), Some(1));

        let new_dir = media.join("大号").join("2024-01-02 12.00.00-图文-大号-文案");
        assert!(new_dir.join("2024-01-02 12.00.00-图文-大号-文案.mp4").is_file());
        assert!(!media.join("小号").exists());
        let meta = read_work_meta(&new_dir).unwrap();
        assert_eq!(meta.get("author").map(js_string).unwrap(), "大号");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn binding_creates_base_meta_for_scattered_file() {
        let root = temp_library("binding-meta");
        let media = root.join("media");
        let file = touch(&media.join("散装"), "2024-01-02 12.00.00-图文-张三-文案.mp4");
        let rel = rel_of(&media, &file);
        let mut reg = load_registry(&root).unwrap();
        reg.insert("shelves".into(), json!([{ "id": "s1", "name": "收藏" }]));
        save_registry(&root, &reg).unwrap();

        let body = serde_json::to_vec(&json!({ "rel": rel, "shelves": ["s1"] })).unwrap();
        match crate::writes::handle(&root, "POST", "/api/bindings", &body) {
            Outcome::Handled(status, value) => {
                assert_eq!(status, 200, "{value}");
                assert_eq!(value.get("ok").and_then(Value::as_bool), Some(true));
            }
            Outcome::Fallback => panic!("binding should be handled"),
        }
        let meta = read_work_meta(&media.join("散装")).expect("base work.json created");
        assert_eq!(meta.get("author").map(js_string).unwrap(), "张三");
        assert_eq!(
            meta.get("module")
                .and_then(|m| m.get("shelves"))
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|s| s.get("id"))
                .and_then(Value::as_str),
            Some("s1")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rehydrate_creates_meta_and_restores_shelf_bindings() {
        let root = temp_library("heal");
        let media = root.join("media");
        let dir = media.join("张三").join("2024-01-02 12.00.00-图文-张三-文案");
        let file = touch(&dir, "2024-01-02 12.00.00-图文-张三-文案.mp4");
        let rel = rel_of(&media, &file);

        let mut reg = load_registry(&root).unwrap();
        reg.insert("shelves".into(), json!([{ "id": "s1", "name": "收藏" }]));
        save_registry(&root, &reg).unwrap();
        let mut meta = Map::new();
        meta.insert("schema".into(), json!(WORK_META_SCHEMA));
        meta.insert("author".into(), json!("张三"));
        meta.insert("files".into(), json!(["2024-01-02 12.00.00-图文-张三-文案.mp4"]));
        meta.insert(
            "module".into(),
            json!({
                "classified": true,
                "shelves": [{ "id": "s1", "name": "收藏" }],
                "category": null,
            }),
        );
        write_work_meta(&dir, &meta).unwrap();

        assert!(rehydrate_bindings(&root) >= 1);
        let reg = load_registry(&root).unwrap();
        let binding = reg
            .get("bindings")
            .and_then(Value::as_object)
            .and_then(|b| b.get(&rel))
            .cloned()
            .unwrap();
        assert_eq!(binding.get("shelves"), Some(&json!(["s1"])));
        assert!(binding
            .get("added")
            .and_then(Value::as_object)
            .and_then(|a| a.get("s1"))
            .map(Value::is_number)
            .unwrap_or(false));

        // 新作品文件夹（层级 ≥2）缺身份牌时自动补建
        let new_dir = media.join("张三").join("2024-01-05 08.00.00-视频-张三-新作品");
        touch(&new_dir, "2024-01-05 08.00.00-视频-张三-新作品.mp4");
        rehydrate_bindings(&root);
        assert!(new_dir.join(WORK_META_FILE).is_file());

        let _ = fs::remove_dir_all(&root);
    }

}
