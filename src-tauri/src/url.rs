//! 外链跳转能力：只放行 http/https，校验在 Rust 侧完成（前端校验不算数）。

/// 校验外部链接：只允许 `http://` / `https://`，拒绝 `file:`、`javascript:`、
/// `data:`、`vbscript:` 以及任何无 scheme 的输入。返回规范化后可安全交给系统打开的 URL。
pub fn validate_external_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err("链接为空".into());
    }
    // 拒绝控制字符、空白与双引号：这些会让命令行 / shell 参数产生歧义。
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '"')
    {
        return Err("链接包含非法字符（空白、控制字符或引号）".into());
    }

    let lower = url.to_ascii_lowercase();
    let scheme = match lower.find(':') {
        Some(i) => &lower[..i],
        None => "",
    };
    match scheme {
        "http" | "https" => {}
        "file" => return Err("不允许打开 file: 链接".into()),
        "javascript" => return Err("不允许打开 javascript: 链接".into()),
        "data" => return Err("不允许打开 data: 链接".into()),
        "vbscript" => return Err("不允许打开 vbscript: 链接".into()),
        "" => return Err("链接缺少协议，仅支持 http/https".into()),
        other => return Err(format!("不支持的链接协议：{other}（仅支持 http/https）")),
    }

    // scheme 合法还要求是标准的 `://` 形式，并且 `://` 后要有主机名。
    let rest = if lower.starts_with("https://") {
        &url["https://".len()..]
    } else if lower.starts_with("http://") {
        &url["http://".len()..]
    } else {
        return Err("链接格式无效，仅支持 http:// 或 https://".into());
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err("链接缺少主机名".into());
    }

    Ok(url.to_string())
}

/// 在校验通过后打开外链。
///
/// - 默认浏览器：Windows 交给 explorer.exe（资源管理器）转发，浏览器由普通权限的
///   shell 启动；不再用 cmd /C start，避免提升权限的进程把 Edge 以高权限拉起，
///   与已有的普通权限 Edge 实例冲突。
/// - 指定浏览器：必须是真实存在的可执行文件，直接以 URL 作为参数启动。
pub fn open_external(raw: &str, browser: Option<&str>) -> Result<(), String> {
    let url = validate_external_url(raw)?;

    if let Some(path) = browser.map(str::trim).filter(|p| !p.is_empty()) {
        let exe = std::path::Path::new(path);
        if !exe.is_file() {
            return Err(format!("指定的浏览器不存在：{path}"));
        }
        #[cfg(target_os = "windows")]
        {
            // 关键：用 explorer 的普通权限令牌启动指定浏览器，避免继承客户端的提升权限。
            if crate::win_launch::launch_detached(path, &[&url]) {
                return Ok(());
            }
        }
        std::process::Command::new(exe)
            .arg(&url)
            .spawn()
            .map_err(|e| format!("用指定浏览器打开失败：{e}"))?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        // 默认浏览器：先尝试以 shell 普通权限启动 explorer.exe 转交 URL；
        // 失败再退回 explorer.exe 普通 spawn。
        if crate::win_launch::launch_detached("explorer.exe", &[&url]) {
            return Ok(());
        }
        std::process::Command::new("explorer.exe")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("打开链接失败：{e}"))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("打开链接失败：{e}"))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_external_url;

    #[test]
    fn allows_http_and_https() {
        assert!(validate_external_url("http://example.com/a?b=1&c=2").is_ok());
        assert!(validate_external_url("https://v.douyin.com/abc/").is_ok());
        assert!(validate_external_url("  https://example.com  ").is_ok());
        assert!(validate_external_url("HTTPS://Example.COM/x").is_ok());
    }

    #[test]
    fn rejects_dangerous_or_scheme_less() {
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "file:C:\\x",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "example.com/path",
            "/local/path",
            "",
            "   ",
            "http:/single-slash",
            "http://",
            "https:///path-only",
            "http://exa mple.com",
            "http://example.com/\"",
        ] {
            assert!(
                validate_external_url(bad).is_err(),
                "应拒绝但被放行：{bad:?}"
            );
        }
    }
}
