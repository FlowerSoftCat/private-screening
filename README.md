<div align="center">
  <img src="docs/assets/banner.jpg" alt="Private Screening" width="100%" />
</div>

<br/>

<p align="center">
  <b>你的影像，安静地陈列在这里。</b><br/>
  一个只在本机运行、不联网、不上传的私人影像库。
</p>

<p align="center">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-10%20%2F%2011-1C1916?style=flat-square">
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-2C2A26?style=flat-square&logo=tauri&logoColor=EADFCC">
  <img alt="Vue" src="https://img.shields.io/badge/Vue-3-2C2A26?style=flat-square&logo=vue.js&logoColor=EADFCC">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-2C2A26?style=flat-square&logo=rust&logoColor=EADFCC">
  <img alt="Version" src="https://img.shields.io/badge/version-0.6.0-CEAC7A?style=flat-square">
  <img alt="Local first" src="https://img.shields.io/badge/local--first-no%20upload-CEAC7A?style=flat-square">
</p>

<p align="center">
  <a href="#为什么叫-private-screening">命名</a> · 
  <a href="#总览">总览</a> · 
  <a href="#截屏">截屏</a> · 
  <a href="#特性">特性</a> · 
  <a href="#快速开始">快速开始</a> · 
  <a href="#架构">架构</a> · 
  <a href="#构建与发布">构建</a> · 
  <a href="docs/BUILD_REQUIREMENTS.md">依赖清单</a>
</p>

---
## 起点

很多作品第一次看时，以为随时都能再看一遍。

但在短视频平台上，作者可能因为各种原因删除、下架，账号也可能消失。某天再点开收藏，只剩一条灰色的提示。那些反复看过的视频和图片，就这样留在了过去。

这个项目最初只是为了把已经保存到本地的文件收拢起来：按作者、作品整理好，离线也能慢慢翻看。它不抓取、不上传、不做社交，只是给舍不得丢掉的东西，一个安静的存放处。

后来，它变成了只属于自己的放映室，于是有了现在的名字——Private Screening。

## 为什么叫 Private Screening

Private Screening 是电影工业里的「私人放映」：不对外售票，只给一小撮人看。
这个项目也是一样——它不托管你的影像，不上传、不转码、不做社交，只在你自己的电脑上，
把本地文件整理成一座安静、私人的放映室。

## 总览

Private Screening 是一个 Windows 桌面应用：Vue 3 负责界面，Tauri 2 / Rust 负责窗口、
本地媒体服务与写操作。启动时扫描作品库目录，运行时不需要任何外部后端。

- **本地优先**：媒体、身份牌、索引全部留在磁盘上，没有账号，没有云端。
- **目录即数据库**：作品库就是一组文件夹，换机器时复制目录即可。
- **写操作内置**：导入、归档、改名、合并、去重、编辑全部由 Rust 直接落盘。
- **为观看而生**：虚拟滚动、影院播放器、自动连播、可改键位。

## 截屏

<img src="docs/assets/screens/overview.jpg" alt="总览" width="100%" />

| 全部作品 | 作者 | 播放器 |
| :---: | :---: | :---: |
| <img src="docs/assets/screens/browse.jpg" alt="全部作品" width="100%" /> | <img src="docs/assets/screens/authors.jpg" alt="作者" width="100%" /> | <img src="docs/assets/screens/player.jpg" alt="播放器" width="100%" /> |

> 截图使用虚构的示例作品库生成，不包含真实媒体或作者信息。

## 特性

| | |
| --- | --- |
| **本地优先**<br/>媒体不上传、不转码、不生成云端副本，断网也能完整使用。 | **作品库即目录**<br/>media / identities / server 三段式结构，可被脚本与其他工具复用。 |
| **万级虚拟滚动**<br/>只渲染视口附近的卡片，大库也能保持顺滑。 | **影院播放器**<br/>沉浸模式、自动连播、进度记忆、作者作品栏、可改键位。 |
| **作者档案**<br/>按作者聚合作品，支持置顶、分类、改名与合并。 | **导入与归档**<br/>按作者/作品自动落位，同名文件自动编号，不覆盖。 |
| **重复清理**<br/>按内容指纹扫描重复件，每组保留一份，回收磁盘。 | **可改键位**<br/>播放器与全局快捷键都能逐键改绑、加备用键、恢复默认。 |

## 快速开始

### 你需要

| 依赖 | 版本 | 备注 |
| --- | --- | --- |
| Windows | 10 / 11 x64 | WebView2 运行时通常已自带 |
| Node.js | 20 LTS+ | 仅开发与构建需要 |
| Rust | stable | 推荐 MSVC，也支持 GNU / w64devkit |
| ffmpeg | 可选 | 视频封面缩略图需要 |

完整版本要求、GNU 工具链配置与常见问题见 **[构建依赖清单](docs/BUILD_REQUIREMENTS.md)**。

### 运行

日常使用请启动 **release 版**（没有 Vite 热更新、没有额外的开发终端窗口）：

~~~powershell
git clone <your-repo-url> private-screening
cd private-screening
npm ci

# 首次需要构建正式版（后续改代码后再重建）
npm run desktop:build -- --no-bundle

# 仅启动已构建的 release（不会起 Vite / tauri dev）
powershell -ExecutionPolicy Bypass -File scripts\start-lumen.ps1
~~~

也可以直接运行 `src-tauri\target\release\private-screening.exe`（同目录需保留 WebView2Loader.dll）。

下面仅用于开发调试：会保留一个终端窗口并启用 Vite HMR。

~~~powershell
# 浏览器预览前端
npm run dev

# 桌面窗口 + Vite HMR（开发用，不推荐日常运行）
npm run desktop:dev
~~~

### 第一次打开

程序目录就是作品库。首次启动会在 exe 同级自动创建 `media/`、`identities/`、`config/`、`data/`；
之后导入作品、添加作者都会直接写入这些目录，不再从其他位置索引。

## 架构

~~~mermaid
flowchart LR
  A["Vue 3 界面"] -->|Tauri IPC| B["Rust 命令层"]
  A -->|本地 HTTP| C["axum · 127.0.0.1"]
  B --> C
  C --> D[("作品库<br/>程序目录 media / identities")]
  C --> E[("config/ 设置<br/>data/ 缩略图 / WebView2")]
~~~

- 前端不直接读写磁盘，所有写操作通过 Tauri invoke 进入 Rust；
- 本地 HTTP 服务只绑定 127.0.0.1，负责静态页、媒体 Range 与缩略图；
- 作品库与运行缓存分离，删除 config/ 或 data/ 不会影响媒体。

## 项目结构

~~~text
private-screening/
├─ src/                      Vue 3 前端（组件 / 视图 / 样式 / lib）
├─ src-tauri/                Tauri 2 + Rust
│  ├─ src/                   窗口、HTTP、作品库扫描、写接口
│  ├─ capabilities/          窗口权限声明
│  ├─ icons/                 应用图标
│  └─ tauri.conf.json        打包与窗口配置
├─ docs/
│  ├─ BUILD_REQUIREMENTS.md  构建 / 运行依赖清单
│  ├─ DEVELOPMENT_GUIDE.md   架构与目录详解
│  └─ assets/                README 图片
├─ scripts/start-lumen.ps1   本地启动 / 检查脚本
├─ .cargo/config.toml.example  GNU 工具链示例配置
└─ package.json
~~~

## 程序目录（作品库 + 运行数据）

正式版把作品库与运行数据都放在程序目录，安装包 / 绿色版解压后目录本身就是完整作品库：

~~~text
Private Screening/
├─ private-screening.exe
├─ WebView2Loader.dll
├─ media/
│  └─ <作者>/<作品>/*.jpg|*.png|*.mp4
├─ identities/
│  ├─ registry.json
│  └─ <分类>/<作者>/...
├─ config/
│  ├─ settings.json
│  └─ overrides.json
└─ data/
   ├─ thumb-cache/
   └─ webview2/
~~~

- 首次启动自动创建 media/、identities/、config/、data/；
- 导入作品、添加作者、编辑归属都会直接写入程序目录下的 media/ 与 identities/；
- 不再读取源码树、安装目录之外的作品库；
- 旧版的 .runtime/ 会在首次启动时自动迁移到 config/ 与 data/；
- 开发模式仍使用项目内 .runtime/ 与项目根作品库，方便调试。

## 备份与迁移

- **导出配置备份**：`config/` + `identities/` + `server/data.json` + 界面偏好，不含媒体；
- **导出完整备份**：在配置备份基础上加上 `media/`，适合换机或整库迁移；
- **导入备份**：覆盖当前 `config/` 与 `identities/`；备份里如果有 `media/`，同名媒体也会被覆盖；
- 导入前会自动把当前配置备份到程序目录的 `backup-before-import-<时间戳>/`。

导入时自动识别：可以直接选备份文件夹，也可以选包含备份的上级文件夹；也识别旧作品库根（`media/` + `identities/` 或 `server/data.json`）。备份里的 `backup.json` 有则校验，没有也能按目录结构导入。

> 旧版导出的单个 JSON 只包含界面偏好与 registry（板块/作者登记），不包含 `media/`、`author.json`、`work.json`。设置页保留“导入旧版 JSON”作为兼容入口，完整恢复请使用文件夹备份。

## 构建与发布

一键产出「NSIS 安装包 + 绿色版 ZIP」：

```powershell
# 在项目根目录，先安装依赖 npm install 并确保 cargo 在 PATH
powershell -ExecutionPolicy Bypass -File scripts\package-release.ps1
# 已经构建过、只重新整理 release/ 下的文件：
powershell -ExecutionPolicy Bypass -File scripts\package-release.ps1 -SkipBuild
```

等价的手工步骤：

```powershell
npm run desktop:build
# 安装包：src-tauri\target\release\bundle\nsis\Private Screening_<版本>_x64-setup.exe
# 绿色版：把 src-tauri\target\release\private-screening.exe 和 WebView2Loader.dll 复制到同一文件夹，再打 zip
```

最终产物在 `release\PrivateScreening-<版本>\` 与 `release\PrivateScreening-<版本>-portable.zip`。

~~~powershell
# 安装包 + 绿色版原料
npm run desktop:build

# 只出绿色版原料，跳过安装包
npm run desktop:build -- --no-bundle
~~~

产物：

~~~text
src-tauri/target/release/
├─ private-screening.exe
├─ WebView2Loader.dll
└─ bundle/nsis/Private Screening_0.6.0_x64-setup.exe
~~~

绿色版 = private-screening.exe + WebView2Loader.dll，二者必须同目录。

NSIS 安装包默认安装到 `D:\Program Files\Private Screening`（perMachine，会请求管理员权限）；如果电脑没有 D 盘，则从 C 盘之后按顺序找第一个存在的盘符，安装到其 `Program Files\Private Screening`。
目标机器需要 WebView2 Runtime（Windows 11 与较新的 Windows 10 已自带）。

### 路径含空格

Rust 的 windres 对含空格的 target 路径不友好。开发脚本会自动把 `CARGO_TARGET_DIR` 指向无空格的系统盘目录：

```text
%LOCALAPPDATA%\PrivateScreening\cargo-target
```

不需要手动创建 `subst` 虚拟盘，也不会再占盘符。如果电脑里还有旧脚本留下的 `L:` 映射，可用下面的命令删除（新版脚本启动时也会自动清掉）：

```powershell
subst L: /D
```

## 环境变量

| 变量 | 作用 |
| --- | --- |
| LUMEN_LIBRARY_ROOT | 仅开发模式有效；正式版作品库固定在程序目录 |
| LUMEN_DATA_DIR | 覆盖 config/ 与 data/ 的基础目录；正式版不建议设置 |
| LUMEN_FFMPEG | ffmpeg 可执行文件路径 |
| LUMEN_WEBVIEW_ARGS | 额外 WebView2 参数，例如远程调试端口 |

> 前缀沿用 LUMEN_ 是内部兼容命名，不影响最终用户。

## 开发约定

~~~powershell
npm run typecheck   # 类型检查
npm test            # 单元测试
npm run build       # 前端产物
~~~

- 提交前至少跑 typecheck 与 test；
- 不提交 media/、identities/、config/、data/、.runtime/、node_modules/、target/；
- 修改 Rust 写接口时，同时检查 admin / writes / server 三处的副作用。

## 路线图

- 更细的导入预览与冲突策略；
- 作品库跨盘迁移与校验；
- 可选的本地播放列表 / 标签体系。

## 贡献

欢迎 issue 与 pull request。提交前请先开 issue 描述动机与范围，避免大改动返工。

## License

本项目采用 [Apache License 2.0](LICENSE) 授权，可自由使用、修改、分发，包括商业用途。

再分发时请保留版权声明、许可证文本与 NOTICE 文件（如有）。

---

<p align="center"><sub>Private Screening · 私人放映 · 本地影像库</sub></p>
