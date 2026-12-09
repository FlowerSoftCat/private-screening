import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  // 注意：dev 启动脚本只把 cargo 的 target 目录映射到无空格盘符（windres 限制），
  // Vite 本身必须从真实项目路径启动。若整个进程 chdir 到 subst 盘，
  // 模块解析的 realpath 会把符号链接还原成真实路径，依赖扫描会陷入重启循环。
  // 固定 127.0.0.1：WebView2 的 devUrl 与 Vite 必须走同一个地址族，
  // 否则 localhost 可能解析到 [::1] 而 Vite 只监听了 IPv4，窗口会白屏。
  server: {
    host: "127.0.0.1",
    port: 5183,
    strictPort: true,
    watch: {
      // WebView2 把用户数据写进 .runtime/webview2，Windows 会锁住其中的
      // Preferences 临时文件；不排除会让整个 dev server 因 EBUSY 直接退出。
      // 编辑器的原子写会在源码目录里建临时目录；Windows 上 chokidar 会 EBUSY
      // 直接崩掉整个 dev server，这里一并排除。
      ignored: ["**/.runtime/**", "**/.tmp/**", "**/src-tauri/target/**", "**/*.tmpdir/**", "**/*.tmp"]
    }
  },
  // 默认会扫描整个项目里的 *.html；src-tauri/target 下的 codegen 页面会拖慢
  // 依赖预构建并报 “Failed to scan for dependencies”。这里只保留应用入口。
  optimizeDeps: { entries: ["index.html"] },
  build: { target: "chrome110", cssCodeSplit: false, sourcemap: false }
});
