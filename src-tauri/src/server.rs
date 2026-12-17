use crate::admin;
use crate::library::Library;
use crate::writes;
use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::TcpListener;
use tokio::sync::{RwLock, Semaphore};
use tokio_util::io::ReaderStream;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
struct ApiState {
    library: Arc<RwLock<Library>>,
    thumb_dir: PathBuf,
    legacy_thumb_dir: Option<PathBuf>,
    sem: Arc<Semaphore>,
    thumb_locks: Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
    thumb_failures: Arc<tokio::sync::Mutex<HashMap<String, Instant>>>,
    /// 串行化所有写请求，避免同时读改写 data.json。
    write_lock: Arc<tokio::sync::Mutex<()>>,
    /// 本地 HTTP 服务端口（用于状态面板展示）。
    port: u16,
}

const THUMB_FAIL_TTL: Duration = Duration::from_secs(60);
static LAST_WRITE: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);
/// 最近一次「导入预览」的源目录；仅用于给预览网格提供缩略图，避免把任意路径暴露成可读接口。
static LAST_IMPORT_SRC: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
/// 全部由 Rust 内置处理的写接口（不再依赖任何外部进程）。
const WRITE_PATHS: &[&str] = &[
    "/api/pins",
    "/api/shelves",
    "/api/shelves/meta",
    "/api/shelves/:id (PATCH/DELETE)",
    "/api/shelves/order",
    "/api/bindings",
    "/api/bindings/bulk",
    "/api/profiles",
    "/api/aliases",
    "/api/aliases/:id",
    "/api/aliases/switch-main",
    "/api/work/pin",
    "/api/author-groups",
    "/api/authors/rename",
    "/api/authors/merge",
    "/api/work/edit",
    "/api/work/delete",
    "/api/author/delete",
    "/api/archive/scan",
    "/api/archive/apply",
    "/api/archive/clean-orphans",
    "/api/classify/scan",
    "/api/classify/apply",
    "/api/dups",
    "/api/dups/clean",
    "/api/scan",
    "/api/media/stat",
    "/api/import/preview",
    "/api/import/apply",
    "/api/work/bgm",
    "/api/work/bgm/remove",
    "/api/work/bgm/upload",
    "/api/registry",
];

#[derive(Deserialize)]
struct ThumbQuery {
    rel: String,
}

#[derive(Deserialize)]
struct ImportThumbQuery {
    rel: String,
}

pub async fn start(
    library: Library,
    preferred_thumb_dir: Option<PathBuf>,
) -> Result<(u16, Arc<RwLock<Library>>), String> {
    let root = PathBuf::from(&library.root);
    let legacy_thumb_dir = root.join("server/thumb-cache");
    let preferred = preferred_thumb_dir.unwrap_or_else(|| legacy_thumb_dir.clone());
    let thumb_dir = resolve_thumb_dir(preferred);
    let legacy_thumb_dir = (thumb_dir != legacy_thumb_dir).then_some(legacy_thumb_dir);
    let library = Arc::new(RwLock::new(library));
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("绑定本地端口失败：{e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let state = ApiState {
        library: library.clone(),
        thumb_dir,
        legacy_thumb_dir,
        sem: Arc::new(Semaphore::new(2)),
        thumb_locks: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        thumb_failures: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        port: addr.port(),
    };
    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/library", get(library_json))
        .route("/thumb", get(thumb))
        .route("/import-thumb", get(import_thumb))
        .route("/media/{*rel}", get(media))
        // 管理类写操作全部由 Rust 本地处理。
        .route("/api/write/{*path}", any(proxy_write))
        .route("/api/backend", get(backend_status))
        .layer(CorsLayer::permissive())
        .layer(CompressionLayer::new())
        .with_state(state);

    tauri::async_runtime::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            eprintln!("[lumen] media server stopped: {e}");
        }
    });
    Ok((addr.port(), library))
}

async fn backend_status(State(s): State<ApiState>) -> Json<serde_json::Value> {
    let root = { let lib = s.library.read().await; PathBuf::from(&lib.root) };
    let data = crate::writes::registry_path(&root);
    Json(serde_json::json!({
        "builtin": true,
        "running": true,
        "reachable": true,
        "identity": true,
        "occupied": false,
        "port": s.port,
        "available": data.is_file(),
        "rustWritePaths": WRITE_PATHS,
        "lastWrite": LAST_WRITE.lock().ok().and_then(|v| v.clone()),
    }))
}

/// /api/write/<path>：Rust 内置处理全部管理接口；未命中的路径返回 404。
async fn proxy_write(
    State(s): State<ApiState>,
    method: Method,
    AxumPath(path): AxumPath<String>,
    req: Request<Body>,
) -> Response {
    let root = { let lib = s.library.read().await; PathBuf::from(&lib.root) };
    let query = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    let body = match axum::body::to_bytes(req.into_body(), 256 * 1024 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(e) => {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "ok": false, "reason": format!("读取请求体失败：{e}") }))).into_response();
        }
    };
    let target = format!("/{}{}", path.trim_start_matches('/'), query);
    // 记录预览源目录：导入缩略图接口只服务这一个目录，不开放任意路径读取。
    if target.starts_with("/api/import/preview") {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) {
            if let Some(src) = v.get("src").and_then(|x| x.as_str()) {
                if let Ok(mut slot) = LAST_IMPORT_SRC.lock() {
                    *slot = Some(PathBuf::from(src));
                }
            }
        }
    }
    // 所有写请求串行，避免同时读改写 data.json / 同时搬同一批文件。
    let _write_guard = s.write_lock.lock().await;
    let outcome = match writes::handle(&root, method.as_str(), &target, &body) {
        writes::Outcome::Handled(status, payload) => writes::Outcome::Handled(status, payload),
        writes::Outcome::Fallback => admin::handle(&root, method.as_str(), &target, &body),
    };
    match outcome {
        writes::Outcome::Handled(status, payload) => {
            // 写操作可能改变媒体目录 / work.json：清空扫描缓存，下一次载入重新计算。
            if method != Method::GET {
                crate::plan::invalidate_plan_cache();
            }
            if let Ok(mut last) = LAST_WRITE.lock() {
                *last = Some((target, "rust".into()));
            }
            (StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), Json(payload)).into_response()
        }
        writes::Outcome::Fallback => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "ok": false, "reason": "未知接口（桌面端由 Rust 内置处理）" })),
        ).into_response(),
    }
}


async fn health(State(s): State<ApiState>) -> Json<serde_json::Value> {
    let lib = s.library.read().await;
    Json(serde_json::json!({
        "ok": true,
        "works": lib.stats.works,
        "authors": lib.stats.authors,
        "generatedAt": lib.generated_at,
        "error": lib.error,
    }))
}

async fn library_json(State(s): State<ApiState>) -> Json<serde_json::Value> {
    let lib = s.library.read().await;
    Json(serde_json::to_value(&*lib).unwrap_or_else(|_| serde_json::json!({ "error": "serialize failed" })))
}

fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', "/");
    let rel = rel.trim_start_matches('/');
    let path = Path::new(rel);
    if path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let abs = root.join(path);
    let root_str = root.to_string_lossy().to_lowercase();
    let abs_str = abs.to_string_lossy().to_lowercase();
    let root_prefix = format!("{}{}", root_str, std::path::MAIN_SEPARATOR);
    if abs_str == root_str || abs_str.starts_with(&root_prefix) {
        Some(abs)
    } else {
        None
    }
}

fn mtime_ms(md: &std::fs::Metadata) -> u64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| (d.as_secs_f64() * 1000.0).round() as u64)
        .unwrap_or(0)
}

fn thumb_key(rel: &str, md: &std::fs::Metadata) -> String {
    let mut h = Sha1::new();
    h.update(format!("{}|{}|{}", rel, mtime_ms(md), md.len()).as_bytes());
    hex::encode(h.finalize())
}

fn is_video(rel: &str) -> bool {
    let ext = Path::new(rel)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "mp4" | "mov" | "webm" | "m4v" | "avi" | "mkv")
}

fn is_image(rel: &str) -> bool {
    let ext = Path::new(rel)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "heic" | "avif")
}

fn dir_writable(path: &Path) -> bool {
    if std::fs::create_dir_all(path).is_err() {
        return false;
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = path.join(format!(".lumen-write-{}-{nonce}", std::process::id()));
    match std::fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn resolve_thumb_dir(preferred: PathBuf) -> PathBuf {
    if dir_writable(&preferred) {
        return preferred;
    }
    eprintln!("[lumen] thumb cache not writable: {}", preferred.display());
    preferred
}

async fn thumb_key_lock(s: &ApiState, key: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut locks = s.thumb_locks.lock().await;
    locks
        .entry(key.to_string())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

async fn release_thumb_key(s: &ApiState, key: &str, lock: &Arc<tokio::sync::Mutex<()>>) {
    let mut locks = s.thumb_locks.lock().await;
    let removable = locks
        .get(key)
        .map(|current| Arc::ptr_eq(current, lock) && Arc::strong_count(lock) == 2)
        .unwrap_or(false);
    if removable {
        locks.remove(key);
    }
}

async fn thumb_failed_recently(s: &ApiState, key: &str) -> bool {
    let mut failures = s.thumb_failures.lock().await;
    match failures.get(key) {
        Some(at) if at.elapsed() < THUMB_FAIL_TTL => true,
        Some(_) => {
            failures.remove(key);
            false
        }
        None => false,
    }
}

async fn read_thumb(s: &ApiState, key: &str) -> Option<Vec<u8>> {
    let out = s.thumb_dir.join(format!("{key}.webp"));
    if let Ok(bytes) = tokio::fs::read(&out).await {
        return Some(bytes);
    }
    let legacy = s.legacy_thumb_dir.as_ref()?.join(format!("{key}.webp"));
    let bytes = tokio::fs::read(legacy).await.ok()?;
    let _ = tokio::fs::create_dir_all(&s.thumb_dir).await;
    let _ = tokio::fs::write(&out, &bytes).await;
    Some(bytes)
}

fn thumb_fallback(rel: &str) -> Response {
    if is_image(rel) {
        Response::builder()
            .status(StatusCode::FOUND)
            .header(header::LOCATION, media_location(rel))
            .header(header::CACHE_CONTROL, "no-store")
            .body(Body::empty())
            .unwrap()
    } else {
        (StatusCode::NOT_FOUND, "thumbnail unavailable").into_response()
    }
}

async fn thumb(
    State(s): State<ApiState>,
    Query(q): Query<ThumbQuery>,
) -> Response {
    let rel = q.rel.replace('\\', "/").trim_start_matches('/').to_string();
    // media_dir 来自共享 library，切库后自动同步，无需重启服务。
    let media_dir = s.library.read().await.media_dir.clone();
    let Some(abs) = safe_join(Path::new(&media_dir), &rel) else {
        return (StatusCode::FORBIDDEN, "bad path").into_response();
    };
    let md = match std::fs::metadata(&abs) {
        Ok(v) => v,
        Err(_) => return (StatusCode::NOT_FOUND, "not found").into_response(),
    };
    if !md.is_file() {
        return (StatusCode::NOT_FOUND, "not a file").into_response();
    }
    let key = thumb_key(&rel, &md);
    let out = s.thumb_dir.join(format!("{key}.webp"));
    if let Some(bytes) = read_thumb(&s, &key).await {
        return thumb_response(bytes);
    }
    if thumb_failed_recently(&s, &key).await {
        return thumb_fallback(&rel);
    }
    let key_lock = thumb_key_lock(&s, &key).await;
    let _key_guard = key_lock.lock().await;
    if let Some(bytes) = read_thumb(&s, &key).await {
        release_thumb_key(&s, &key, &key_lock).await;
        return thumb_response(bytes);
    }
    if thumb_failed_recently(&s, &key).await {
        release_thumb_key(&s, &key, &key_lock).await;
        return thumb_fallback(&rel);
    }
    let _permit = match s.sem.acquire().await {
        Ok(v) => v,
        Err(_) => {
            release_thumb_key(&s, &key, &key_lock).await;
            return (StatusCode::SERVICE_UNAVAILABLE, "busy").into_response();
        }
    };
    if let Some(bytes) = read_thumb(&s, &key).await {
        release_thumb_key(&s, &key, &key_lock).await;
        return thumb_response(bytes);
    }
    let _ = tokio::fs::create_dir_all(&s.thumb_dir).await;
    let part = s.thumb_dir.join(format!("{key}.part"));
    let ffmpeg = std::env::var("LUMEN_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let mut cmd = tokio::process::Command::new(&ffmpeg);
    if is_video(&rel) {
        cmd.args(["-ss", "0"]);
    }
    cmd.args([
        "-i",
        &abs.to_string_lossy(),
        "-frames:v",
        "1",
        "-vf",
        "scale=640:1138:force_original_aspect_ratio=decrease:force_divisible_by=2",
        "-c:v",
        "libwebp",
        "-q:v",
        "78",
        "-f",
        "webp",
        "-y",
        &part.to_string_lossy(),
    ]);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let ok = matches!(cmd.status().await, Ok(st) if st.success());
    let mut result = None;
    if ok {
        if tokio::fs::rename(&part, &out).await.is_ok() {
            result = tokio::fs::read(&out).await.ok();
        }
    }
    let _ = tokio::fs::remove_file(&part).await;
    {
        let mut failures = s.thumb_failures.lock().await;
        if result.is_some() {
            failures.remove(&key);
        } else {
            failures.insert(key.clone(), Instant::now());
        }
    }
    release_thumb_key(&s, &key, &key_lock).await;
    match result {
        Some(bytes) => thumb_response(bytes),
        None => thumb_fallback(&rel),
    }
}

fn image_mime(rel: &str) -> &'static str {
    match Path::new(rel)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .as_str()
    {
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "heic" | "heif" => "image/heic",
        _ => "image/jpeg",
    }
}

/// 导入预览缩略图：只允许读「最近一次预览的源目录」里的图片/视频。
/// 图片直接回原图（浏览器缩放），视频用 ffmpeg 抽第一帧并缓存。
async fn import_thumb(State(s): State<ApiState>, Query(q): Query<ImportThumbQuery>) -> Response {
    let src = match LAST_IMPORT_SRC.lock().ok().and_then(|v| v.clone()) {
        Some(v) => v,
        None => return (StatusCode::NOT_FOUND, "no import preview").into_response(),
    };
    let rel = q.rel.replace('\\', "/");
    if rel.is_empty() || rel.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return (StatusCode::BAD_REQUEST, "bad path").into_response();
    }
    let abs = src.join(&rel);
    let Ok(md) = std::fs::metadata(&abs) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if !md.is_file() {
        return (StatusCode::NOT_FOUND, "not a file").into_response();
    }
    if is_image(&rel) {
        return match tokio::fs::read(&abs).await {
            Ok(bytes) => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, image_mime(&rel))
                .header(header::CACHE_CONTROL, "no-store")
                .body(Body::from(bytes))
                .unwrap(),
            Err(_) => (StatusCode::NOT_FOUND, "read failed").into_response(),
        };
    }
    if !is_video(&rel) {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "not media").into_response();
    }
    let mut h = Sha1::new();
    h.update(abs.to_string_lossy().as_bytes());
    h.update(format!("|{}|{}", mtime_ms(&md), md.len()).as_bytes());
    let key = hex::encode(h.finalize());
    let _ = tokio::fs::create_dir_all(&s.thumb_dir).await;
    let out = s.thumb_dir.join(format!("{key}.webp"));
    if let Ok(bytes) = tokio::fs::read(&out).await {
        return thumb_response(bytes);
    }
    let part = s.thumb_dir.join(format!("{key}.part"));
    let ffmpeg = std::env::var("LUMEN_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let mut cmd = tokio::process::Command::new(&ffmpeg);
    cmd.args([
        "-ss", "0",
        "-i", &abs.to_string_lossy(),
        "-frames:v", "1",
        "-vf", "scale=640:800:force_original_aspect_ratio=decrease:force_divisible_by=2",
        "-c:v", "libwebp",
        "-q:v", "78",
        "-f", "webp",
        "-y",
        &part.to_string_lossy(),
    ]);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let ok = matches!(cmd.status().await, Ok(st) if st.success());
    let result = if ok && tokio::fs::rename(&part, &out).await.is_ok() {
        tokio::fs::read(&out).await.ok()
    } else {
        None
    };
    let _ = tokio::fs::remove_file(&part).await;
    match result {
        Some(bytes) => thumb_response(bytes),
        None => (StatusCode::NOT_FOUND, "thumbnail unavailable").into_response(),
    }
}

fn thumb_response(bytes: Vec<u8>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/webp")
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .body(Body::from(bytes))
        .unwrap()
}

fn media_location(rel: &str) -> String {
    let mut out = String::from("/media/");
    for (i, seg) in rel.split('/').enumerate() {
        if i > 0 { out.push('/'); }
        out.push_str(&percent_encoding::utf8_percent_encode(seg, percent_encoding::NON_ALPHANUMERIC).to_string());
    }
    out
}

fn parse_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let v = value.trim();
    let v = v.strip_prefix("bytes=")?;
    let (a, b) = v.split_once('-')?;
    if a.is_empty() {
        let suffix: u64 = b.parse().ok()?;
        if suffix == 0 { return None; }
        let start = size.saturating_sub(suffix);
        return Some((start, size.saturating_sub(1)));
    }
    let start: u64 = a.parse().ok()?;
    if start >= size { return None; }
    let end = if b.is_empty() {
        size - 1
    } else {
        b.parse::<u64>().ok()?.min(size - 1)
    };
    if end < start { return None; }
    Some((start, end))
}

async fn media(
    State(s): State<ApiState>,
    AxumPath(rel): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let rel = rel.replace('\\', "/").trim_start_matches('/').to_string();
    // media_dir 来自共享 library，切库后自动同步，无需重启服务。
    let media_dir = s.library.read().await.media_dir.clone();
    let Some(abs) = safe_join(Path::new(&media_dir), &rel) else {
        return (StatusCode::FORBIDDEN, "bad path").into_response();
    };
    let md = match std::fs::metadata(&abs) {
        Ok(v) => v,
        Err(_) => return (StatusCode::NOT_FOUND, "not found").into_response(),
    };
    if !md.is_file() {
        return (StatusCode::NOT_FOUND, "not a file").into_response();
    }
    let size = md.len();
    let mime = mime_guess::from_path(&abs).first_or_octet_stream().to_string();
    let mut file = match File::open(&abs).await {
        Ok(f) => f,
        Err(_) => return (StatusCode::NOT_FOUND, "open failed").into_response(),
    };
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| parse_range(v, size));
    let (status, start, len) = match range {
        Some((start, end)) => (StatusCode::PARTIAL_CONTENT, start, end - start + 1),
        None => (StatusCode::OK, 0, size),
    };
    if status == StatusCode::PARTIAL_CONTENT {
        if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return (StatusCode::INTERNAL_SERVER_ERROR, "seek failed").into_response();
        }
    }
    let stream = ReaderStream::new(file.take(len));
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, len.to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        // 媒体文件会被“去除背景音”等操作原地替换；不能给浏览器长缓存，
        // 否则 reloadKey 变了也可能拿到旧的视频范围。本地文件直接 no-store。
        .header(header::CACHE_CONTROL, "no-store");
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{size}", start + len - 1),
        );
    }
    builder.body(Body::from_stream(stream)).unwrap()
}


