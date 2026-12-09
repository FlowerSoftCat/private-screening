# 构建与运行依赖清单

> Private Screening 是一个 Windows 桌面应用：Vue 3 前端 + Tauri 2（Rust）外壳。
> 前端资源会嵌入 exe，运行时不需要 Node.js；Node.js 只在开发与构建时需要。

## 1. 最终用户（只运行发布版）

| 依赖 | 要求 | 检查方式 |
|---|---|---|
| 操作系统 | Windows 10 1809+ / Windows 11，x64 | winver |
| WebView2 Runtime | Evergreen 运行时 | 见下方“检查 WebView2” |
| ffmpeg | 可选；视频缩略图需要 | ffmpeg -version |

**检查 WebView2**

~~~powershell
Test-Path "C:\Program Files (x86)\Microsoft\EdgeWebView\Application"
~~~

返回 False 时，安装微软官方 Evergreen Runtime：
<https://developer.microsoft.com/microsoft-edge/webview2/>

绿色版解压后包含两个必需文件，缺一不可：

~~~text
Private Screening/
├─ private-screening.exe
└─ WebView2Loader.dll
~~~

ffmpeg 可选。需要视频缩略图时，把 ffmpeg.exe 放进 PATH，或设置 LUMEN_FFMPEG：

~~~powershell
$env:LUMEN_FFMPEG = "D:\Tools\ffmpeg\bin\ffmpeg.exe"
~~~

## 2. 开发者 / 从源码构建

| 依赖 | 建议版本 | 用途 |
|---|---|---|
| Node.js | 20 LTS 或更高（本项目在 26.x 上构建） | Vite / vue-tsc / vitest |
| npm | 10+ | 依赖安装 |
| Rust | stable（本项目使用 1.100.1） | Tauri / Rust 后端 |
| Tauri CLI | 由 devDependency 提供，无需全局安装 | 打包 |
| WebView2 Runtime | 最新 Evergreen | 运行窗口 |
| GNU 或 MSVC 工具链 | w64devkit 或 VS Build Tools | 链接 Rust 产物 |
| PowerShell 7（可选） | 7.x | 启动脚本 / 文件选择器 |
| ffmpeg（可选） | 6.x+ | 视频缩略图 |
| 磁盘 | 约 10 GB（target + node_modules） | 构建缓存 |

### 2.1 工具链二选一

**方案 A：MSVC（推荐大多数开发者）**

1. 安装 Visual Studio Build Tools，勾选“使用 C++ 的桌面开发”和 Windows SDK。
2. rustup default stable-x86_64-pc-windows-msvc
3. 不需要 .cargo/config.toml 的 linker 配置。

**方案 B：GNU / w64devkit（本仓库作者使用）**

1. 下载 w64devkit 并解压，例如 D:\Tools\w64devkit。
2. rustup default stable-x86_64-pc-windows-gnu
3. 复制示例配置：

~~~powershell
Copy-Item .cargo/config.toml.example .cargo/config.toml
~~~

4. 把其中的 linker / ar 改成自己的 gcc.exe / ar.exe 路径。
5. 构建时把 w64devkit 的 bin 加进 PATH。

> .cargo/config.toml 已被 .gitignore 忽略，避免提交个人路径；仓库只保留 config.toml.example。

### 2.2 安装与运行

~~~powershell
git clone <your-repo-url> private-screening
cd private-screening

npm ci

# 浏览器里开发前端
npm run dev

# 桌面窗口 + Vite HMR（推荐日常开发）
npm run desktop:dev

# 类型检查与单元测试
npm run typecheck
npm test

# 发布构建（安装包 + 绿色版原料）
npm run desktop:build
~~~

构建产物：

~~~text
src-tauri/target/release/
├─ private-screening.exe
├─ WebView2Loader.dll
└─ bundle/nsis/Private Screening_0.6.0_x64-setup.exe
~~~

只想要绿色版、跳过安装包：

~~~powershell
npm run desktop:build -- --no-bundle
~~~

### 2.3 路径含空格

Rust 的 windres 对含空格的 target 路径不友好。项目路径含空格时，先把父目录映射为盘符再构建：

~~~powershell
subst L: "D:\Project Collection"
cd L:\lumen-desktop
npm run desktop:build
~~~

## 3. 作品库目录

应用读取的是“作品库根目录”，结构如下：

~~~text
library-root/
├─ media/
│  └─ <作者>/<作品>/*.jpg|*.png|*.mp4
├─ identities/            # 可选：作者/作品身份牌
│  ├─ registry.json
│  └─ <分类>/<作者>/...
└─ server/
   └─ data.json           # 可选：板块/归属/资料
~~~

- server/data.json 缺失是允许的，会按空库处理；
- 至少要存在 media/ 或 server/ 之一，目录才会被识别为作品库；
- 首次启动可在「偏好设置 → 作品库」里选择根目录，路径写入 exe 同目录的 config/settings.json。

## 3.1 运行目录（正式版）

~~~
Private Screening/
├─ private-screening.exe
├─ WebView2Loader.dll
├─ config/            settings.json / overrides.json
└─ data/              thumb-cache / webview2
~~~

旧版 .runtime/ 首次启动会自动迁移到 config/ 与 data/；开发模式仍使用项目内 .runtime/。

## 4. 环境变量

| 变量 | 作用 |
|---|---|
| LUMEN_LIBRARY_ROOT | 作品库根目录（低于应用内设置） |
| LUMEN_DATA_DIR | 覆盖运行数据根目录；默认使用 exe 同目录的 config/ 与 data/ |
| LUMEN_FFMPEG | ffmpeg 可执行文件路径 |
| LUMEN_WEBVIEW_ARGS | 传给 WebView2 的额外参数，例如 --remote-debugging-port=9222 |

> 环境变量前缀沿用 LUMEN_，属于内部兼容命名；对最终用户不可见，暂不改动。

## 5. 常见问题

| 现象 | 原因 | 处理 |
|---|---|---|
| 启动白屏 / 闪退 | 缺少 WebView2 Runtime | 安装 Evergreen Runtime |
| dlltool.exe: program not found | GNU 工具链未进 PATH | 把 w64devkit bin 加进 PATH |
| windres 报路径错误 | 项目路径含空格 | 用 subst 映射盘符后构建 |
| 视频没有封面 | 未安装 ffmpeg | 安装 ffmpeg 或设置 LUMEN_FFMPEG |
| npm ci 失败 | Node 版本过低 | 升级到 Node 20+ |
| 修改 Rust 后没变化 | 只编了前端 | 跑 npm run desktop:build 或 cargo build |
