# Private Screening 桌面客户端开发与目录说明

这份文档面向“熟悉 Vue、网页、小程序，但没有桌面客户端开发经验”的读者。目标不是解释每一行代码，而是说明：

- 一个网页项目怎样变成 Windows 桌面程序。
- 为什么目录里有 Vue、Rust、Tauri、本地 HTTP 服务几层。
- 每个目录和关键文件为什么放在那里。
- 运行、构建、调试、清理分别依赖什么。
- 哪些东西是源码，哪些是可再生成产物，哪些绝对不能乱删。

> **0.6.0 起的程序目录**：正式版把作品库与运行数据都固定在 exe 同级：
> `media/`（作品媒体）、`identities/`（作者/作品身份牌）、`config/`（settings.json / overrides.json）、`data/`（thumb-cache / webview2）。
> 首次启动自动创建，添加作品/作者直接写入这里，不再读取程序目录之外的作品库；旧版 `.runtime/` 会自动迁移。
> 开发模式仍使用项目根作品库与项目内 `.runtime/`。本文后续出现 `.runtime/` 或“选择作品库根目录”的段落，如无特别说明，指的是开发模式或旧版行为。

## 1. 先建立整体印象

可以把 Private Screening 理解成三层：

```text
┌──────────────────────────────────────────────┐
│ Vue 3 前端                                   │
│ 页面、卡片、播放器、作者页、偏好设置         │
│ 对应网页项目里的 src/                        │
└──────────────────────┬───────────────────────┘
                       │ Tauri IPC + 本地 HTTP
┌──────────────────────▼───────────────────────┐
│ Rust / Tauri 桌面外壳                        │
│ 创建 Windows 窗口、读取本地作品库、起本地服务│
│ 对应 src-tauri/                              │
└──────────────────────┬───────────────────────┘
                       │ 读写
┌──────────────────────▼───────────────────────┐
│ 外部作品库（数据目录）                       │
│ data.json、media/、work.json                │
│ 默认位于 douyin-offline-preview              │
└──────────────────────────────────────────────┘
```

它不是把网页放进浏览器，而是：

1. Rust 创建一个原生 Windows 窗口。
2. 窗口内部使用 WebView2 显示 Vue 页面。
3. Rust 同时在本机 `127.0.0.1` 上启动一个临时 HTTP 服务。
4. Vue 通过这个 HTTP 服务读取作品库、封面和媒体文件，并通过 `/api/write/*` 执行管理操作。
5. 管理操作（归档、导入、改名、删除等）由 Rust 直接读写磁盘，均需用户在前端确认；播放与浏览保持只读。

对熟悉网页的人来说，最容易混淆的一点是：

> `src/` 仍然是前端，但最终运行环境不是普通浏览器，而是 Tauri 包起来的 WebView2。

所以 `src/` 里可以写 Vue，但不能假设有外部后端、Express、数据库或公网接口。

## 2. 和网页 / 小程序概念的对应关系

| 你熟悉的网页 / 小程序概念 | Private Screening 里的位置 | 说明 |
| --- | --- | --- |
| 页面 | `src/views/` | 总览、全部作品、作者、单片、搜索 |
| 组件 | `src/components/` | 卡片、播放器、详情抽屉、标题栏 |
| 全局状态 | `src/lib/store.ts` | 当前视图、筛选、排序、播放器、最近播放 |
| 请求封装 | `src/lib/api.ts` | Tauri invoke + 本地 HTTP 地址 |
| 本地缓存 | `.runtime/webview2/` | WebView2 自己的 localStorage / Cache |
| 后端 API | `src-tauri/src/server.rs` | `/api/library`、`/thumb`、`/media`、`/api/write/*` |
| 数据模型 | `src-tauri/src/library.rs` | 扫描媒体目录 + 解析 `data.json`，生成作品、作者、板块 |
| 写接口 | `src-tauri/src/writes.rs`、`admin.rs` | 板块/归属/资料/归档/导入/导入/删除/重复清理等 |
| 应用入口 | `src-tauri/src/main.rs`、`src-tauri/src/lib.rs` | 创建窗口、启动服务 |
| 打包配置 | `src-tauri/tauri.conf.json` | 前端产物路径、窗口、安装包 |
| 构建产物 | `dist/`、`src-tauri/target/` | 可再生成，不是手写源码 |
| 路由 | `store.ts` 里的 `view` | 没引入 vue-router，视图切换由状态驱动 |

## 3. 项目定位

Private Screening desktop 是一个**独立项目**，按标准 Tauri 布局组织（前端在根目录，Rust 在 `src-tauri/`），不是任何其他仓库的子目录，也不是从零重写全部业务逻辑。

`D:\Project Collection\douyin-offline-preview` 只是**作品库数据目录**与功能参考来源（网页版如何组织浏览、作者、播放与详情），**不是本项目的代码依赖**，本项目也不修改它的业务代码。桌面端直接扫描其中的媒体目录并读写 `server/data.json`，不启动或调用网页版服务。

它的基本思路是：

- 作品库的数据格式（`data.json`、`work.json`、文件名规则）与网页版保持一致。
- Private Screening 自己完成扫描、归档、导入、改库等操作，运行时不需要外部后端。
- 桌面端专注浏览、筛选、作者页、播放器；播放记录只保留给详情面板的“上次播放”。

这样做的原因：

- 管理操作由 Rust 直接完成，少一个运行时进程，也没有外部后端回退路径。
- 扫描与缓存由 Rust 控制，数据量大时仍只做必要遍历。
- 所有写操作串行化并带原子写 / Windows 占用重试，降低损坏风险。

## 4. 顶层目录

```text
lumen-desktop/
├─ .cargo/                     Rust 构建配置
├─ .runtime/                   运行时数据（首次启动自动创建，可整体删除）
├─ .toolchain/                 Windows 本地构建工具链
├─ dist/                       Vite 前端构建产物
├─ docs/                       开发文档
├─ 前端依赖目录（npm 安装）
├─ scripts/                    开发与测试脚本
├─ src/                        Vue 3 前端源码
├─ src-tauri/                  Rust / Tauri 桌面端源码
├─ .gitignore                  忽略构建产物、运行数据和临时文件
├─ app-icon.png                应用图标源文件
├─ app-icon.svg                图标矢量源文件
├─ index.html                  Vite / WebView 的 HTML 入口
├─ package.json                前端依赖和 npm 脚本
├─ package-lock.json           npm 依赖锁定文件
├─ README.md                   使用说明和当前状态
├─ tsconfig.json               TypeScript 配置
└─ vite.config.ts              Vite 配置
```

### 为什么源码和构建产物混在一个根目录

这是 Tauri + Vite 的标准布局：

- 前端工程在根目录。
- Rust 工程在 `src-tauri/`。
- `tauri.conf.json` 默认从 `src-tauri/` 往上一层找前端产物。
- 根目录放 `package.json`，方便 npm、Vite、Tauri CLI 协作。

它不是“后端目录 + 前端目录”的传统 Web 项目，而是“一个前端工程 + 一个 Rust 外壳”。

## 5. 前端 `src/`

### 5.1 入口与布局

```text
src/
├─ main.ts
├─ App.vue
├─ styles.css
├─ vite-env.d.ts
├─ lib/
├─ components/
├─ views/
└─ styles/
```

#### `src/main.ts`

最小入口，只负责把 `App.vue` 挂到 `index.html` 的节点上。

它相当于 Vue 网页项目里的：

```ts
createApp(App).mount("#app");
```

#### `src/App.vue`

应用总布局和生命周期入口。

它负责：

- 组装标题栏、侧栏、顶栏、内容区、播放器、详情抽屉。
- 根据 `store.ts` 的 `view` 切换页面。
- 注册全局快捷键。
- 调用 `boot()` 加载作品库。
- 给页面切换加过渡动画。

视图切换没有使用 vue-router，而是：

```text
store.view = "board" | "authors" | "singles" | "overview" | ...
```

原因：

- 这是一个单窗口桌面工具，不是需要 URL 路由的网站。
- 返回栈由 `navStack` 自己维护，逻辑更直接。
- 不需要处理浏览器前进后退和地址栏。

#### `index.html`

Vite 的 HTML 入口。

普通网页部署时，它会被服务器直接返回；桌面端构建时，它会被 Vite 处理，最终产物进入 `dist/`，再由 Tauri 嵌入可执行文件。

### 5.2 状态与请求

#### `src/lib/store.ts`

这是前端最核心的文件，接近网页项目里的“全局 store”。

它管理：

- 作品库数据：作品、作者、板块、统计。
- 当前视图：总览、全部作品、作者、单片。
- 当前板块和作者。
- 搜索词、类型筛选、排序、列数。
- 播放器状态、播放列表。
- 播放记录只保留给详情面板的“上次播放”。
- 偏好设置和键位。
- toast 提示。

播放器有两套切换范围：从板块打开时使用板块作品列表；按 `F` 进入作者作品栏后，切换范围改成当前作者的全部作品，标题计数也使用作者作品数。收起作者栏时，如果当前作品仍在原板块内，会恢复原板块列表，避免“作者栏顺序”和“板块顺序”互相串。

详情抽屉和右键菜单也遵循同一原则：打开动作发生时就记录来源列表，之后“立即播放”或“查看档案”都复用这份列表；右键菜单关闭后不能再读取实时的 `visibleWorks`，否则总览等没有卡片列表的页面会退化成全库。相关状态是 `store.ts` 的 `detailList`，右键菜单则在计算菜单项时快照来源列表。

其中偏好与播放记录存在 WebView 的 `localStorage`。因为这些数据属于 WebView2 用户配置，所以实际文件会落在：

```text
.runtime/webview2/
```

这样项目内删除 `.runtime/` 就能同时重置界面偏好、播放记录和 WebView 缓存。

#### `src/lib/wheel.ts`

全局滚轮路由。窗口是“多层 flex + 各自的 `overflow:auto`”结构，滚轮事件只落在指针正下方的元素上；当指针停在标题区、卡片间隙或详情遮罩这类不可滚动区域时，浏览器找不到可滚动祖先，滚轮就静默失效。

它的处理顺序是：

1. 指针下方有可滚动祖先 → 完全交给浏览器原生滚动。
2. 没有可滚动祖先 → 把滚动量转交给当前界面的主滚动容器（`.stage [data-scroll-root]`，即总览、网格、作者列表）。
3. 偏好设置打开时，只滚动弹层自己的列表。
4. 影院播放器内没有页面滚动 → 滚轮按阈值切换上一个 / 下一个作品；指针落在作者作品栏时仍然滚动该栏。

所有滚动容器都带 `data-scroll-root` 标记，新增页面时记得加上，否则滚轮回退不到它。

#### `src/lib/api.ts`

前端和 Rust 之间的桥。

它做三类事：

1. 通过 Tauri `invoke` 调用 Rust 命令：
   - `api_port`：拿到本地 HTTP 服务端口。
   - `reload_library`：重新读取快照。
   - `reveal_path`：在资源管理器里定位文件。
   - `toggleMaximize`：最大化 / 还原窗口。
2. 拼接本地 HTTP 地址：
   - `/thumb?rel=...` 封面缩略图。
   - `/media/...` 原图 / 视频。
3. 判断当前是否运行在 Tauri 里：
   - 普通浏览器没有 `__TAURI_INTERNALS__`，不能直接调用这些能力。

#### `src/lib/types.ts`

TypeScript 类型定义，和 Rust 返回的 JSON 结构对齐。

例如：

- `Work`
- `Author`
- `Shelf`
- `Stats`
- `Library`

如果 Rust 端改了字段名，这里通常也要同步。

#### `src/lib/format.ts`

纯展示逻辑：

- 日期格式。
- 文件大小。
- 时长。
- 作者首字母。
- 排序。
- 类型元数据。

把这类函数独立出来，避免每个组件各写一份。

### 5.3 组件 `src/components/`

组件按“桌面上能看到什么”拆分：

| 文件 | 作用 |
| --- | --- |
| `TitleBar.vue` | 自绘标题栏，最小化、最大化、关闭、拖动 |
| `Sidebar.vue` | 左侧导航和板块入口 |
| `TopBar.vue` | 当前页面标题、搜索、排序、列数、设置 |
| `VirtualWorkGrid.vue` | 虚拟滚动网格，只渲染视口附近的卡片 |
| `WorkCard.vue` | 单个作品卡片、封面、悬停档案层 |
| `DetailPanel.vue` | 右侧作品详情抽屉 |
| `PlayerOverlay.vue` | 影院播放器 |
| `SettingsPanel.vue` | 偏好设置 |
| `ContextMenu.vue` | 右键菜单 |
| `Dropdown.vue` | 轻量下拉菜单 |
| `Toasts.vue` | 右下角提示 |
| `EmptyState.vue` | 空状态 |

其中 `VirtualWorkGrid.vue` 是桌面端性能和网页项目差别最大的地方之一。

作品库有几千件作品。如果一次性渲染所有 `<img>`：

- DOM 节点太多。
- 图片请求太多。
- 首次切换会很慢。

所以网格只渲染当前视口和上下少量缓冲行，其他卡片等滚动时再创建。

### 5.4 页面 `src/views/`

| 文件 | 页面 |
| --- | --- |
| `OverviewView.vue` | 总览、今日放映、最近入库、高产作者 |
| `BrowseView.vue` | 全部作品、作者主页、单片、板块、搜索结果 |
| `AuthorsView.vue` | 多片作者列表 |

页面只负责组合数据和组件。真正的状态和业务动作放在 `store.ts`，避免页面之间复制逻辑。

### 5.5 样式 `src/styles/`

```text
styles/
├─ base.css       tokens、reset、字体、背景、reduced-motion
├─ layout.css     标题栏、侧栏、顶栏、按钮、页面切换
├─ cards.css      作品卡片、封面、悬停层
├─ views.css      总览、作者页、最近播放页等内容布局
└─ overlays.css   播放器、详情、设置、右键菜单、toast
```

样式拆分原则是“按界面职责分”，不是每个组件一个 CSS 文件。

原因：

- 整体视觉系统只有一个。
- 颜色、圆角、阴影、动画曲线集中在 `base.css`。
- 页面布局和浮层分开，避免一个文件几千行。

## 6. Rust / Tauri `src-tauri/`

```text
src-tauri/
├─ capabilities/
│  └─ default.json
├─ gen/
│  └─ schemas/
├─ icons/
├─ src/
│  ├─ main.rs
│  ├─ lib.rs
│  ├─ library.rs
│  └─ server.rs
├─ build.rs
├─ Cargo.lock
├─ Cargo.toml
└─ tauri.conf.json
```

### 6.1 `src/main.rs`

只有几行，是 Windows 可执行程序的入口：

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    private_screening_lib::run()
}
```

`windows_subsystem = "windows"` 的作用：

- Release 构建不额外创建控制台窗口。
- 用户双击 exe 时只看到应用窗口。

### 6.2 `src/lib.rs`

桌面端真正的启动编排：

1. 计算项目运行数据目录：
   - 默认是项目根目录下的 `.runtime/`。
   - 如果设置了 `LUMEN_DATA_DIR`，使用该目录。
2. 创建：
   - `.runtime/webview2/`
   - `.runtime/thumb-cache/`
3. 创建主窗口，设置 WebView2 数据目录。
4. 读取作品库快照。
5. 启动本地 axum 服务。
6. 把服务端口和作品库状态交给 Tauri 管理。

为什么窗口不在 `tauri.conf.json` 里直接创建？

因为这里需要在建窗口前准备项目内的运行目录，并把它传给 WebView2。因此配置里使用：

```json
"create": false
```

窗口由 `lib.rs` 手工创建。

### 6.3 `src/library.rs`

负责把外部作品库的 JSON 转换成前端能用的结构。

主要输入：

```text
<作品库>/server/data.json
<作品库>/server/config.json（可选，mediaDir）
<作品库>/media/
```

作品库扫描完全由 Rust 完成：遍历 `media/`、读取 `work.json`，并执行身份牌自愈。

输出：

- `works`
- `authors`
- `shelves`
- `stats`

它处理的细节包括：

- 把作者、作品目录、文件名拼成相对路径。
- 识别视频、图片、实况、音频。
- 从解析字段、meta、文件名推断日期和标题。
- 合并板块、置顶、作者分组。
- 计算作品数、作者数、单片作者、总大小。

这一层是“数据适配层”，前端不需要理解原始快照的全部格式。

### 6.4 `src-tauri/src/server.rs`

这是桌面端最关键的 Rust 文件。

它启动一个只绑定本机的 axum HTTP 服务：

```text
127.0.0.1:<随机端口>
```

主要接口：

| 接口 | 作用 |
| --- | --- |
| `/api/health` | 启动状态、作品数、作者数 |
| `/api/library` | 完整作品库 JSON |
| `/thumb?rel=...` | 封面缩略图 |
| `/media/{*rel}` | 原图 / 视频，支持 Range |

#### 为什么要本地 HTTP，而不是全部用 Tauri IPC

因为媒体播放和封面读取不适合普通 IPC：

- `<video>` 需要 HTTP 地址。
- 视频拖动进度需要 HTTP Range。
- 图片和 WebP 是二进制流。
- 大文件不适合整块经过 IPC。

所以 Rust 起一个临时本地服务，前端像访问普通网站一样访问它。

安全边界：

- 只绑定 `127.0.0.1`，不监听局域网。
- 端口是临时的。
- 所有路径经过 `safe_join`，阻止 `..` 目录穿越。
- 媒体只读打开，不写回作品库。

#### 缩略图逻辑

封面请求顺序：

1. 先查项目缓存 `.runtime/thumb-cache/`。
2. 如果项目缓存没有，再只读查找旧作品库缓存 `<作品库>/server/thumb-cache/`。
3. 旧缓存命中时复制到项目缓存，以后从项目缓存读取。
4. 都没有时用 ffmpeg 生成 WebP，写入项目缓存。

ffmpeg 的注意点：

- Windows 下必须使用 `CREATE_NO_WINDOW`，否则每次生成都会闪控制台窗口。
- 同一封面的并发请求会合并，避免重复生成。
- 生成失败后 60 秒内退避，避免模块切换时反复启动进程。
- 生成失败不会把提示做成弹窗。

### 6.5 `src-tauri/tauri.conf.json`

Tauri 的主配置。

关键字段：

| 字段 | 含义 |
| --- | --- |
| `beforeBuildCommand` | 构建前先执行 `npm run build` |
| `frontendDist` | 前端产物目录，指向 `../dist` |
| `app.windows[].create` | `false`，窗口由 Rust 手工创建 |
| `decorations` | `false`，使用自绘标题栏 |
| `bundle.targets` | Windows NSIS 安装包配置 |

### 6.6 `src-tauri/capabilities/default.json`

Tauri 2 的权限配置。

网页里的 JavaScript 不能随便调用系统窗口能力。这里显式允许主窗口：

- 最小化。
- 最大化 / 还原。
- 关闭。
- 拖动。

如果以后新增系统能力，例如打开文件选择器、系统通知、剪贴板写入，需要在这里补权限。

### 6.7 `src-tauri/Cargo.toml` 和 `Cargo.lock`

`Cargo.toml` 定义 Rust 包和依赖：

- `tauri`：桌面窗口和 IPC。
- `tokio`：异步运行时。
- `axum`：本地 HTTP 服务。
- `serde` / `serde_json`：JSON。
- `sha1`：缩略图缓存 key。
- `mime_guess`：媒体 MIME 类型。
- `tower-http`：CORS 和压缩。

`Cargo.lock` 锁定实际依赖版本。应用项目应该提交它，保证不同机器构建版本一致。

### 6.8 `build.rs`、`gen/`、`icons/`

- `build.rs` 调用 `tauri_build::build()`，生成 Windows 资源和 Tauri 构建信息。
- `gen/schemas/` 是 Tauri 自动生成的配置 schema，不要手写业务代码。
- `icons/` 是打包图标，`tauri.conf.json` 会引用。

## 7. 程序目录：作品库与运行数据

正式版固定以程序目录（exe 同级）为作品库，首次启动自动创建：

```text
Private Screening/
├─ private-screening.exe
├─ WebView2Loader.dll
├─ media/                 作品媒体文件
│  └─ <作者>/<作品>/
├─ identities/            作者 / 作品身份牌
│  ├─ registry.json
│  └─ <分类>/<作者>/...
├─ config/
│  ├─ settings.json
│  └─ overrides.json
└─ data/
   ├─ thumb-cache/
   └─ webview2/
```

- 导入作品、添加作者、编辑归属直接写入 `media/` 与 `identities/`；
- 不再读取程序目录之外的作品库，也不依赖源码树；
- `config/` 只属于桌面端，不会写入作品库的 `server/data.json`；
- 删除 `config/` 或 `data/` 只重置设置 / 缓存，不影响媒体；
- 旧版 `.runtime/` 首次启动自动迁移到 `config/` 与 `data/`。

开发模式（`npm run desktop:dev`）为了不污染安装目录，仍使用项目根作品库和项目内 `.runtime/`；`settings.json`、`LUMEN_LIBRARY_ROOT` 的解析只在这个模式下保留。

### 7.1 配置备份与恢复

设置页提供三种操作：

- **导出配置备份**：复制 `config/`、`identities/`、`server/data.json`，以及界面偏好到 `config/ui-preferences.json`；不含媒体。
- **导出完整备份**：在上述内容上再复制 `media/`，用于换机或整库迁移。
- **导入备份**：选定文件夹后自动识别——本身是备份/作品库根，或它的直接/二级子文件夹里恰好有一个；`backup.json` 有则校验，没有则按 `config/`、`identities/`、`media/`、`server/data.json` 结构识别。导入会覆盖当前 `config/` 与 `identities/`；备份里如果有 `media/`，同名媒体也会被覆盖；导入前自动把当前配置备份到 `backup-before-import-<时间戳>/`。

备份不会包含 `data/`（缩略图/WebView2 缓存）和 `server/dup-cache.json`，这些可重新生成。

旧版导出的单个 JSON 只含界面偏好与 `registry`，不含 `media/`、`author.json`、`work.json`；设置页保留“导入旧版 JSON”兼容入口，它只会写 `identities/registry.json` 并恢复界面偏好，完整恢复必须用文件夹备份。

## 8. 运行链路

一次正常启动的流程：

```text
用户运行 private-screening.exe
  ↓
main.rs
  ↓
lib.rs 找到项目根目录，创建 .runtime/
  ↓
创建 WebView2 窗口，数据目录 = .runtime/webview2/
  ↓
library.rs 读取作品库快照
  ↓
server.rs 在 127.0.0.1 随机端口启动 axum
  ↓
Vue App.vue 执行 boot()
  ↓
api.ts invoke("api_port") 拿到端口
  ↓
fetch("/api/library") 拿到作品、作者、板块
  ↓
VirtualWorkGrid 渲染可见作品卡片
  ↓
WorkCard 请求 /thumb 获取封面
  ↓
PlayerOverlay 播放时请求 /media，支持 Range
```

## 9. 运行与构建的必要条件

这里要区分两件事：

- **运行已经编译好的程序**：只需要 Windows、WebView2、作品库和 ffmpeg。
- **从源码重新构建**：还需要 npm 工具链、Rust 和 C 链接器。

### 9.1 运行已编译程序需要什么

| 条件 | 是否必需 | 说明 |
| --- | --- | --- |
| Windows 10 / 11 x64 | 必需 | 当前只验证了 Windows；macOS / Linux 分支没有实机验证 |
| WebView2 Runtime | 必需 | Windows 11 通常自带；Windows 10 可能没有，需要安装 Evergreen Runtime |
| `private-screening.exe` | 必需 | 主程序 |
| 同目录的 `WebView2Loader.dll` | 必需 | WebView2 的加载器，不能只拷 exe |
| 外部作品库 | 必需 | 至少包含 `server/data.json` 和 `media/` |
| ffmpeg | 可选但强烈建议 | 没有时视频封面无法生成；原视频播放不受影响 |
| 前端工具链 / Rust | 不需要 | 运行 release exe 不依赖开发工具链 |

release 目录里的最小运行组合是：

```text
src-tauri/target/release/
├─ private-screening.exe
└─ WebView2Loader.dll
```

如果只把 `private-screening.exe` 单独拷走，程序通常无法启动，或者启动后窗口空白。

### 9.2 从源码构建需要什么

| 条件 | 用途 |
| --- | --- |
| npm 工具链 | 安装前端依赖、执行 Vite 构建 |
| Rust stable、Cargo | 编译 Tauri / Rust 部分 |
| GNU 目标链接器（w64devkit） | 当前使用 `x86_64-pc-windows-gnu`，需要 `gcc`、`ar`、`windres` |
| 网络 | 第一次安装 npm 包和 Rust crate 时需要 |
| WebView2 Runtime | 构建后启动验证时需要 |

项目把 Windows 构建工具放在：

```text
.toolchain/
├─ w64devkit/
├─ 7zr.exe
├─ rustup-init.exe
└─ w64devkit.exe
```

`.toolchain/` 不是业务源码，但是当前机器能稳定构建的必要条件。它体积较大，已被 `.gitignore` 忽略；换机器时可以不提交，但需要重新准备同样的工具链。

## 10. 构建链路：从 Vue 文件到 exe

### 10.1 两层产物

```text
src/ 下的 .vue / .ts / .css
  │
  │ npm run build（Vite）
  ▼
dist/index.html + dist/assets/*.js + dist/assets/*.css
  │
  │ cargo build --release（Tauri 构建脚本把 dist 嵌进二进制）
  ▼
src-tauri/target/release/private-screening.exe
```

关键点：

- `dist/` 是前端编译结果，不是手写目录。
- Tauri 会把 `dist/` 作为资源嵌进 exe，所以最终运行不依赖项目里的 `dist/`。
- `WebView2Loader.dll` 不会嵌进去，必须跟 exe 放在一起。
- 修改 `src/` 后只跑 `cargo build` 不会更新界面；必须先重新 `npm run build`。
- 只修改 Rust 文件时，可以只跑 `cargo build --release`。

### 10.2 npm 脚本分别做什么

| 命令 | 作用 | 是否创建桌面窗口 |
| --- | --- | --- |
| `npm run dev` | 只启动 Vite，浏览器访问 `http://localhost:5183` | 否 |
| `npm run build` | 生成 `dist/` | 否 |
| `npm run desktop:dev` | Tauri 开发模式，启动 Vite + Rust 调试程序 | 是 |
| `npm run desktop:build` | 完整 Tauri 打包，生成安装包 | 否，构建完成后运行才打开 |

`src-tauri/tauri.conf.json` 里的 `build.devUrl` 固定为 `http://localhost:5183`，必须和 `vite.config.ts` 的 `server.port` 一致。缺这一项时，Tauri 默认去连 1420 端口，窗口会停在空白页，于是只能退回“改一次 → 打包一次”的慢流程。

开发模式的工作方式是：

- 前端（`src/**`）由 Vite 提供，改动通过 HMR 直接刷新到已打开的窗口，**不重新编译 Rust，也不重新生成 release**。
- 只有改动 `src-tauri/**`（Rust）才会触发 `cargo` 增量编译。
- 调试版首次编译需要几分钟，之后产物留在 `src-tauri/target/debug/`，再次启动只等增量。

普通浏览器打开 `npm run dev` 时，`window.__TAURI_INTERNALS__` 不存在，因此 `api.ts` 会进入“浏览器预览”分支；作品库读取、窗口控制、在文件夹中显示等能力不可用。这是预期行为，不是前端坏了。

### 10.3 为什么构建要用 `subst L:`

项目路径是：

```text
D:\Project Collection\lumen-desktop
```

路径里有空格。Windows GNU 工具链在部分资源编译步骤里对含空格路径处理不稳定，可能出现 `windres`、链接器或临时文件路径错误。

所以当前可靠构建方式是先把父目录映射成无空格盘符：

```powershell
subst L: "D:\Project Collection"
```

之后所有构建命令都走 `L:\lumen-desktop\...`。这个映射只在当前 Windows 会话有效，重启后需要重新执行。

### 10.4 当前可用的完整构建命令

在 PowerShell 中执行：

```powershell
subst L: "D:\Project Collection"
New-Item -ItemType Directory -Force L:\lumen-desktop\.tmp | Out-Null

$env:PATH = "L:\lumen-desktop\.toolchain\w64devkit\w64devkit\bin;C:\Users\Paris\.cargo\bin;$env:PATH"
$env:TMP = "L:\lumen-desktop\.tmp"
$env:TEMP = "L:\lumen-desktop\.tmp"
$env:CARGO_TARGET_DIR = "L:\lumen-desktop\src-tauri\target"

Set-Location L:\lumen-desktop
npm run build

Set-Location L:\lumen-desktop\src-tauri
cargo build --release
```

每行的目的：

| 设置 | 为什么需要 |
| --- | --- |
| `subst L:` | 避开路径空格 |
| `.tmp` 放到项目内 | 避免 Cargo / 链接器把大量临时文件写到 C 盘用户临时目录 |
| `PATH` 加入 w64devkit | 找到 `gcc`、`ar`、`windres` |
| `PATH` 加入 `C:\Users\Paris\.cargo\bin` | 找到 `cargo`、`rustc` |
| `CARGO_TARGET_DIR` | 让编译产物仍落在项目 `src-tauri/target/`，不要生成一份到 L 盘根目录 |

`cargo build --release` 成功后，exe 仍在：

```text
D:\Project Collection\lumen-desktop\src-tauri\target\release\private-screening.exe
```

### 10.5 `.cargo/config.toml` 为什么要跟着项目走

当前配置写的是绝对路径：

```toml
[target.x86_64-pc-windows-gnu]
linker = "D:/Project Collection/lumen-desktop/.toolchain/w64devkit/w64devkit/bin/gcc.exe"
ar = "D:/Project Collection/lumen-desktop/.toolchain/w64devkit/w64devkit/bin/ar.exe"
```

这表示：

- 项目移动位置后，这两行必须同步修改，否则找不到链接器。
- 它只影响构建，不影响已编译 exe 的运行。
- 如果改用了 MSVC 工具链，这一段需要整体调整，不能混用 GNU 和 MSVC 产物。

## 11. 运行程序

### 11.1 运行已构建的 release 程序

```powershell
Set-Location "D:\Project Collection\lumen-desktop"
# 正式版作品库固定在程序目录，不需要设置 LUMEN_LIBRARY_ROOT / LUMEN_DATA_DIR
Remove-Item Env:LUMEN_LIBRARY_ROOT -ErrorAction SilentlyContinue
Remove-Item Env:LUMEN_DATA_DIR -ErrorAction SilentlyContinue
& ".\src-tauri\target\release\private-screening.exe"
```

正常时，终端或调试输出会出现类似日志：

```text
[lumen] config dir: <程序目录>\config
[lumen] data dir: <程序目录>\data
[lumen] library loaded: ... works, ... authors, err=None
[lumen] server on 12345
```

其中端口每次启动随机，不应写死。

### 11.2 开发模式（改界面时不重新构建）

日常改界面 / 交互，用开发模式：

```powershell
cd "D:\Project Collection\lumen-desktop"
powershell -NoProfile -ExecutionPolicy Bypass -File ".\scripts\start-lumen.ps1" -Dev
# 方式二：直接用 npm 脚本（需自己保证 PATH 里有 cargo 与 w64devkit）
npm run desktop:dev
```

开发模式会：

1. 执行 `beforeDevCommand: npm run dev`，Vite 起在 `http://localhost:5183`。
2. 编译 Rust 调试版本（仅首次或改了 `src-tauri/**` 时才耗时）。
3. 创建 WebView2 窗口并加载 `devUrl`。
4. `src/**` 的改动走 HMR，保存即生效。

`scripts/start-lumen.ps1 -Dev` 额外处理了三件在建链路上容易踩的事：

- 把 `.toolchain/w64devkit/w64devkit/bin` 和 `%USERPROFILE%\.cargo\bin` 补进 `PATH`，否则会出现 `dlltool.exe: program not found`。
- 项目路径含空格时自动 `subst` 一个空闲盘符，并把 `TMP` / `TEMP` 指到映射盘下的 `.tmp`；退出时自动删除映射。
- 只在显式传入 `-DataDir` 时设置 `LUMEN_DATA_DIR`；只有显式传入 `-LibraryRoot` 时才设置 `LUMEN_LIBRARY_ROOT`。不传时 release 使用程序目录，dev 使用项目根作品库与项目内 `.runtime/`。

注意：开发模式与 release 使用不同的数据目录，可以同时打开；只有同一个 `data/webview2` 被两个进程占用时才会冲突。

### 11.3 双击 exe 与命令行启动的区别

- 双击 exe（正式版）：作品库固定在程序目录，首次启动自动创建 `media/`、`identities/`、`config/`、`data/`，不读取其他位置。
- 命令行启动（正式版）：`LUMEN_LIBRARY_ROOT` 不再生效；作品库始终是程序目录。
- 开发模式：为了调试方便，仍按 `settings.json` → `LUMEN_LIBRARY_ROOT` → 向上搜索解析。
- 双击时如果窗口一闪而过，先用 PowerShell 启动，才能看到 stderr 里的错误。

### 11.4 测试启动脚本

项目提供了一个独立脚本：

```text
scripts/start-lumen.ps1
```

它做四件事：

1. 检查 `private-screening.exe` 和 `WebView2Loader.dll` 是否存在（`-Dev` 时改为检查前端依赖与 `cargo`）。
2. 仅当传入 `-LibraryRoot` 时检查该目录的 `server/data.json` 或 `media/`（缺 `data.json` 只告警，视为空库）；未传入则跳过，交给应用内设置。
3. 准备项目内的 `webview2/`、`thumb-cache/` 目录。
4. 设置本次进程的环境变量，启动 release exe（或 `tauri dev`），退出时恢复原环境。

最常用的命令：

```powershell
cd "D:\Project Collection\lumen-desktop"
powershell -NoProfile -ExecutionPolicy Bypass -File ".\scripts\start-lumen.ps1"
```

参数说明：

| 参数 | 作用 |
| --- | --- |
| `-LibraryRoot` | 显式指定作品库根目录；默认为空（在应用内设置，或依赖 env / 搜索） |
| `-DataDir` | 指定运行数据目录；相对路径按项目根解析；默认 `.runtime/` |
| `-DebugPort` | 自动追加 `--remote-debugging-port=<端口>` |
| `-WebViewArgs` | 直接追加自定义 WebView2 参数 |
| `-CheckOnly` | 只检查路径和目录，不启动窗口 |
| `-Dev` | 开发模式：跑 `tauri dev`（Vite HMR + 调试版 Rust），不启动 release exe |

为什么用脚本而不是每次手敲命令：

- 统一运行目录与启动日志；不再依赖写死的库路径。
- 避免把 `LUMEN_DATA_DIR` 指到用户目录。
- 测试结束后环境变量自动恢复，不污染当前 PowerShell 会话。
- `-CheckOnly` 可以在启动前快速排除缺 exe、缺 DLL、缺快照的问题。

## 12. 环境变量

| 变量 | 默认值 | 作用 | 普通使用是否要设 |
| --- | --- | --- | --- |
| `LUMEN_LIBRARY_ROOT` | 空 | 仅开发模式指定作品库；正式版固定程序目录 | 正式版不用设 |
| `LUMEN_DATA_DIR` | 程序目录 `config/` + `data/` | 覆盖 config/data 基础目录 | 不建议设；只在调试或搬移数据时用 |
| `LUMEN_WEBVIEW_ARGS` | 空 | 追加 WebView2 启动参数，如 CDP 调试端口 | 只在调试时设 |
| `LUMEN_FFMPEG` | `ffmpeg` | 指定 ffmpeg 可执行文件 | ffmpeg 不在 PATH 时设 |

`LUMEN_DATA_DIR` 是一个“高级逃生口”。正常使用时不要设置，否则运行数据可能离开项目目录。当前默认策略是：

1. 向上查找含 `package.json` 和 `src-tauri/Cargo.toml` 的项目根，使用 `<项目根>/.runtime/`。
2. 找不到项目根时，使用 exe 同级的 `.runtime/`。
3. 再找不到才使用当前工作目录的 `.runtime/`。

这保证不会主动往 `%LOCALAPPDATA%`、`%APPDATA%` 或 C 盘用户目录写 WebView2 数据。

## 13. 日常开发应该改哪里

### 13.1 改界面、布局、交互

主要改：

```text
src/components/
src/views/
src/styles/
src/App.vue
```

然后：

```powershell
npm run build
```

如果只是看效果，用 `npm run dev` 在浏览器里调样式最快。涉及 Tauri IPC、窗口按钮、播放本地媒体时，必须用 `npm run desktop:dev` 或 release exe。

### 13.2 改筛选、排序、播放列表、偏好设置

主要改：

```text
src/lib/store.ts
src/lib/format.ts
```

判断标准：

- 只影响“怎么展示、怎么筛选、怎么排序” → 前端。
- 需要读取磁盘、解析快照、提供媒体流 → Rust。

### 13.3 改作品数据字段

通常要同时改三处：

```text
src-tauri/src/library.rs    Rust 解析与输出
src/lib/types.ts            前端类型
src/components/...          实际展示
```

如果只改 `types.ts`，运行时不会多出字段；如果只改 Rust，前端类型和展示不会自动跟上。

### 13.4 新增 Tauri 命令

例如新增“打开设置目录”：

1. 在 `src-tauri/src/lib.rs` 写 `#[tauri::command]`。
2. 加入 `generate_handler![]`。
3. 在 `src/lib/api.ts` 包装 `invoke`。
4. 如果是系统窗口 / 文件系统能力，检查 `src-tauri/capabilities/default.json` 是否需要权限。

Tauri 2 的权限是显式的。没有在 capabilities 里声明的窗口能力，前端调用会被拒绝。

### 13.5 新增或修改本地 HTTP 接口

改：

```text
src-tauri/src/server.rs
```

注意：

- 新路径仍要用 `safe_join`，不能直接把用户传的路径拼到磁盘。
- 媒体响应要保留 Range 支持，否则视频拖动进度会失效。
- 新接口只应绑定 `127.0.0.1`。
- 不要在前端拼接绝对文件路径；前端只传作品库内的相对路径。

### 13.6 改窗口、图标、安装包

| 目标 | 文件 |
| --- | --- |
| 窗口默认大小、标题、是否无边框 | `src-tauri/src/lib.rs` 和 `src-tauri/tauri.conf.json` |
| 安装包目标、NSIS 模式 | `src-tauri/tauri.conf.json` |
| 应用图标 | `app-icon.svg` / `app-icon.png`，再生成 `src-tauri/icons/` |
| 权限 | `src-tauri/capabilities/default.json` |

窗口目前是 `create: false`，由 `lib.rs` 手工创建。只改 `tauri.conf.json` 里的窗口宽高，不一定会生效；要同步改 `lib.rs` 里的 `inner_size` / `min_inner_size`。

## 14. 数据、产物与清理

### 14.1 目录分类

| 路径 | 类型 | 能否删除 | 删除后果 |
| --- | --- | --- | --- |
| `src/` | 源码 | 不能 | 前端代码丢失 |
| `src-tauri/src/` | 源码 | 不能 | 桌面端逻辑丢失 |
| `src-tauri/Cargo.toml`、`Cargo.lock` | 构建定义 | 不能 | 依赖和版本不稳定 |
| `package.json`、`package-lock.json` | 前端构建定义 | 不能 | 无法复现依赖 |
| `src-tauri/tauri.conf.json` | 打包配置 | 不能 | 无法正确构建 |
| `src-tauri/capabilities/` | 权限配置 | 不能 | 窗口能力失效 |
| `src-tauri/icons/` | 打包资源 | 不能 | 安装包 / exe 图标缺失 |
| `docs/` | 文档 | 不能 | 说明丢失 |
| 前端依赖目录 | npm 依赖 | 能 | 需要重新 `npm install` |
| `dist/` | 前端产物 | 能 | 需要重新 `npm run build` |
| `src-tauri/target/` | Rust 产物 | 能 | 需要重新编译，耗时较长 |
| `.tmp/` | 构建临时文件 | 能 | 下次构建自动重建 |
| `.runtime/` | 运行数据 | 能 | 界面偏好、最近播放记录、WebView 缓存、缩略图缓存重置 |
| `.toolchain/` | 本机构建工具 | 能，但不建议 | 下次构建要重新准备工具链 |
| 外部作品库 | 用户数据 | 绝对不能由客户端删除 | 媒体和快照丢失 |

### 14.2 安全清理顺序

应用关闭后，按需要删除：

```text
.tmp/                        构建临时文件
dist/                        前端产物，删后重新 npm run build
src-tauri/target/debug/      调试构建
src-tauri/target/release/    release 构建，删后重新 cargo build
.runtime/                    运行数据，删后下次启动重建
前端依赖目录              npm 依赖，删后重新 npm install
```

清理 `.runtime/` 前必须先退出 Private Screening，否则 WebView2 仍占用里面的文件。

### 14.3 项目里为什么不保留测试脚本

这个项目的约定是“测试即清理”：

- 测试脚本、夹具、截图、探针、临时媒体只放在临时目录。
- 用完立即删除。
- 不把 `*.ps1`、`shots-*`、`test-*` 这类一次性文件留在源码目录。
- npm 依赖目录中的 `.bin/*.ps1` 是安装依赖时生成的合法包装器，不属于项目自写脚本，不能按“清理 ps1”一起删。

## 15. 为什么这样分层

### 15.1 为什么前端仍然用 Vue

桌面客户端不等于必须重写 UI。WebView2 本质上是一个受控的浏览器运行时，Vue 组件、CSS、虚拟滚动、动画都可以继续用。

这样做的好处：

- 复用网页版已有的界面和交互经验。
- 前端调试仍然可以用浏览器 DevTools。
- 不需要学习一套全新的桌面 UI 框架。

代价：

- 仍然受 WebView2 能力限制。
- 需要处理本地文件协议、窗口权限和打包。
- 不能用“随便起一个外部后端”的网页思维。

### 15.2 为什么需要 Rust

Rust 负责浏览器页面做不到或不该做的事：

- 创建原生窗口、无边框拖动、窗口按钮。
- 读取本地作品库快照。
- 扫描文件系统元数据。
- 启动本地 HTTP 服务。
- 生成缩略图。
- 提供视频 Range 流。

可以把 Rust 看成“桌面端的主进程 / 本地后端”，Vue 看成“渲染进程 / 前端”。

### 15.3 为什么媒体不全部走 Tauri IPC

Tauri IPC 适合小消息，不适合大文件流：

- `<video src="...">` 需要一个 URL。
- 视频拖动需要 HTTP Range（`206 Partial Content`）。
- 图片、WebP 是二进制。
- 大文件整块经过 IPC 会占内存，也不好做流式传输。

本地 HTTP 服务让前端继续用最熟悉的 `<img>`、`<video>`、`fetch`，同时把文件访问限制在 `127.0.0.1` 和作品库根目录内。

### 15.4 为什么作品库放项目外

作品库可能有几十 GB 媒体。它不属于客户端源码，也不应该跟着客户端一起打包。放项目外的好处：

- 客户端目录可以独立清理、重建。
- 网页版和桌面端共用同一份数据。
- 不会因为删 `target/` 或前端依赖目录误删媒体。
- 未来换作品库只需要改一个环境变量。

### 15.5 为什么运行数据放项目内

WebView2 默认会把 localStorage、GPU 缓存、网络缓存写到用户目录。对开发机来说，这会带来两个问题：

- C 盘空间被大量缓存占用，难以定位。
- 清理项目时不知道还有哪些数据留在别处。

所以现在显式设置：

```text
WebView2 数据目录 = <项目>/.runtime/webview2/
缩略图缓存目录   = <项目>/.runtime/thumb-cache/
```

整个 `.runtime/` 可整体删除，不污染用户目录。

### 15.6 为什么不用 vue-router

这是单窗口工具，不是需要分享 URL 的网站。视图只有几个固定状态：

```text
overview / board / authors / singles / author / search
```

用 `store.view` 管理更直接，也不需要处理浏览器前进后退、刷新丢失路由等问题。代价是以后要做深链接或多窗口时，需要补一层路由抽象。

### 15.7 为什么网格要虚拟滚动

真实库有约 4922 件作品、302 位作者。一次性渲染全部卡片会导致：

- DOM 节点数量过大。
- 图片请求瞬间打满。
- 切换模块明显卡顿。

`VirtualWorkGrid.vue` 只渲染视口和少量缓冲区内的卡片。滚动时复用位置、按需创建，因此切换模块时不需要重建整个作品库的 DOM。

## 16. 只读边界与安全

桌面端当前的设计原则是“只读浏览，不整理库”。

具体表现：

- 媒体通过只读文件句柄打开。
- 不移动、不改名、不转码、不删除作品文件。
- 缩略图只写入项目 `.runtime/thumb-cache/`。
- 旧作品库 `server/thumb-cache/` 只作为只读兼容来源，命中后复制到项目缓存。
- 不监听局域网，只绑定 `127.0.0.1`。
- 所有媒体路径经过 `safe_join`，拒绝 `..` 和绝对路径穿越。
- 前端只传相对路径，不掌握作品库绝对路径。

仍然需要注意：

- 本地 HTTP 服务虽然只绑定本机，但同机其他程序理论上可以访问随机端口；当前没有额外 token 鉴权。
- `tauri.conf.json` 里 `csp` 暂时为 `null`，因为当前页面完全本地、没有远程脚本；如果以后加载远程内容，应补 CSP。
- 整理、导入、删除、作者合并等写操作仍然只在网页版做。桌面端不应偷偷补这些能力。

## 17. 快速排错

| 现象 | 最可能原因 | 处理 |
| --- | --- | --- |
| 双击 exe 没窗口 / 一闪而过 | 缺 WebView2 Runtime 或 `WebView2Loader.dll` | 用 PowerShell 启动看 stderr；补齐 DLL / 安装 WebView2 |
| `PermissionDenied (os error 5)` | WebView2 数据目录不可写 | 确认 `.runtime/` 在可写磁盘；不要指向受保护用户目录 |
| 窗口打开但空白 | `dist/` 缺失或过期 | `npm run build` 后重新 `cargo build --release` |
| 作品数 0 / 作者数 0 | `LUMEN_LIBRARY_ROOT` 错，或媒体目录为空 | 检查 `<库>/server/data.json`、`<库>/media/` 与 `config.json` 的 `mediaDir` |
| 封面一直是占位 | ffmpeg 不在 PATH，或视频无可用帧 | 设置 `LUMEN_FFMPEG`；检查 `.runtime/thumb-cache/` |
| 切换模块又闪控制台 | 运行的是旧 exe | 确认 `server.rs` 有 `CREATE_NO_WINDOW`，重新构建 release |
| `cargo` 不是内部或外部命令 | PATH 没加 Cargo | 把 `C:\Users\Paris\.cargo\bin` 加到 PATH |
| `windres` / 链接失败 | 路径含空格或工具链不完整 | 用 `subst L:`，确认 w64devkit 的 `bin` 在 PATH |
| 改了代码但程序没变 | 只编了 Rust，没重编前端，或 mtime 缓存 | 先 `npm run build`，必要时 `cargo clean -p private-screening` 后重编 |
| 删除 `.runtime` 失败 | 程序仍在运行，WebView2 占用文件 | 先完全退出 Private Screening，再删 |
| 端口被占用 | 极少见，端口是系统随机分配 | 重启程序；不要写死端口 |

排错原则：

1. 先看 stderr，不要只看窗口。
2. 先确认跑的是哪个 exe、哪个作品库、哪个运行目录。
3. 再确认 `dist/` 和 `target/release/` 是否是同一次构建。
4. 最后才怀疑系统环境。

### 17.1 本次验证记录

2026-11-30 使用 release 构建、真实作品库和 WebView2 CDP 验证：

| 项目 | 结果 |
| --- | --- |
| 构建 | `cargo build --release` 通过，耗时 50.03s |
| 启动 | 窗口正常创建，运行目录为项目 `.runtime/` |
| 作品库 | 4922 件作品 / 302 位作者，无加载错误 |
| 模块切换 | 全部作品 ↔ 作者 ↔ 单片 3 轮共 9 次，没有 toast / dialog |
| 冷缓存 ffmpeg | 观测到 93 个 ffmpeg 进程，最大并发 2，可见窗口样本 0 |
| 缓存位置 | 项目 `.runtime/thumb-cache/`；旧库缓存只读命中后复制，没有写用户目录 |

这组结果验证的是“当前构建不再闪控制台”，而不是承诺所有机器、所有视频格式都能成功生成封面。封面生成依赖 ffmpeg 和视频本身是否可解码；失败时会静默回退，不会用弹窗打扰。

## 18. 一句话总结

Private Screening 是一个“Vue 负责界面、Rust 负责桌面能力和本地媒体服务、外部作品库负责数据、项目内 `.runtime/` 负责运行缓存”的只读桌面客户端；源码、构建产物、运行数据和用户媒体必须分开管理，才能既方便开发，又不会把 C 盘和作品库搞乱。
