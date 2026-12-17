fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut attrs = tauri_build::Attributes::new();
        // 使用 asInvoker（清单里配置）：本地媒体客户端只需要读用户自己的目录，
        // 提权反而会让 explorer 的打开请求被普通权限资源管理器丢弃（表现为点了没反应），
        // 拖放/剪贴板等也会受 UIPI 限制。确实需要写受保护目录时可右键「以管理员身份运行」。
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            let windows = tauri_build::WindowsAttributes::new()
                .app_manifest(include_str!("windows-app-manifest.xml"));
            attrs = attrs.windows_attributes(windows);
        }
        tauri_build::try_build(attrs).expect("failed to run tauri build script");
    }
    #[cfg(not(target_os = "windows"))]
    {
        tauri_build::build()
    }
}
