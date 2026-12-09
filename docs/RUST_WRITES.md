# Rust 内置写接口（全量迁移完成）

桌面端的所有管理写接口均已由 Rust 直接实现，**运行时不再启动、连接或回退外部服务**。
`server/server.js` 与 `server/routes/*` 只作为行为参照，桌面端启动后与它们无关。

## 1. 架构

- 本地 axum 服务仍是唯一入口：`/api/write/*` → `writes::handle` → `admin::handle`。
- 两者都返回 `Outcome::Handled | Fallback`；全部兜底结束后若仍 `Fallback`，返回 404
  `{ok:false, reason:"未知接口（桌面端由 Rust 内置处理）"}`。
- 所有写请求由 `server.rs` 的 `write_lock` 串行化；`writes::WRITE_LOCK` 再串行化
  第一批写接口，避免并发读改写 `data.json`。
- 读路径：`library.rs` 直接扫描媒体目录（`plan::cached_plan`），并执行与网页版一致的
  身份牌自愈（`admin::rehydrate_bindings`），不再读取 `server/lib-snapshot.json`。

## 2. 接口清单

| 接口 | Rust 实现 | 旧实现对照 | 结果 |
| --- | --- | --- | --- |
| `GET /api/registry` | `admin::handle`（含 `rehydrate_bindings`） | `routes/06` + `healBindingsIfStale` | ✅ 等价 |
| `GET /api/shelves`、`GET /api/shelves/meta` | `admin::handle` | `routes/01` | ✅ 等价 |
| `DELETE /api/shelves/:id` | `admin::handle` | `routes/01` | ✅ 等价（含归属清理 + `syncAllModuleMeta`） |
| `POST /api/shelves`、`PATCH /api/shelves/:id`、`POST /api/shelves/order` | `writes` | `routes/01` | ✅ 等价 |
| `POST /api/bindings`、`/api/bindings/bulk` | `writes` | `routes/02` | ✅ 等价 |
| `POST /api/pins`、`/api/profiles` | `writes` | `routes/01/08` | ✅ 等价 |
| `POST /api/aliases`、`DELETE /api/aliases/:id`、`/api/aliases/switch-main` | `writes` | `routes/03` | ✅ 等价 |
| `POST /api/author-groups` | `admin::handle` | `routes/07` | ✅ 等价 |
| `POST /api/authors/rename` | `admin::merge_author_works` + 注册表迁移 | `routes/03` | ✅ 等价 |
| `POST /api/authors/merge` | `admin::merge_author_works` | `routes/03` | ✅ 等价 |
| `POST /api/work/edit` | `admin::work_edit` | `routes/04` | ✅ 等价 |
| `POST /api/work/delete` | `admin::work_delete` | `routes/04` | ✅ 等价 |
| `POST /api/author/delete` | `admin::author_delete` | `routes/04` | ✅ 等价（含白名单核验） |
| `GET /api/archive/scan` | `admin::handle`（`plan::cached_plan`） | `routes/10` | ✅ 等价 |
| `POST /api/archive/apply` | `admin::archive_apply` | `routes/10` | ✅ 等价 |
| `POST /api/archive/clean-orphans` | `admin::clean_orphans` | `routes/10` | ✅ 等价 |
| `GET /api/classify/scan`、`POST /api/classify/apply` | `admin` / `plan::classify_groups` | `routes/09` | ✅ 等价 |
| `GET /api/dups`、`POST /api/dups/clean` | `admin` / `plan::collect_media` | `routes/05` | ✅ 等价 |
| `POST /api/import/preview`、`/api/import/apply` | `admin::import_preview` / `import_apply` | `routes/05` | ✅ 等价 |
| `GET /api/scan`、`GET /api/media/stat` | `admin::handle` / `plan::collect_media` | `routes/05` | ✅ 等价 |
| `POST /api/work/bgm`、`/api/work/bgm/remove`、`/api/work/bgm/upload` | `admin` | `routes/05` | ✅ 等价 |
| `POST /api/work/pin` | `writes::post_work_pin` | `routes/01` | ✅ 等价 |
| `GET /api/backend` | `server::backend_status` | — | 🔁 改为内置状态（`builtin`/`rustWritePaths`/`lastWrite`） |

未迁移且桌面端不调用、故不实现的网页版接口：`/api/config`、`/api/version`、
`/api/stop`、`/api/restart`、`/api/prefs-check`、`/api/dur`、文件选择器、
`import/preview-files|apply-files`、`archive/stamp|assign`、`authors/backfill-ids`。

## 3. 数据兼容

- `data.json`：已知顶层字段按旧实现 `loadRegistry()` 口径清洗，键顺序保持一致
  （`authors, categories, bindings, profiles, shelves, aliases, pins, authorGroups, authorGroupOf`）；
  未知顶层字段原样保留。
- `work.json` / `author.json`：合并式写入；`schema=3` / `schema=1`，`createdAt`、`updatedAt`
  口径与旧实现相同；`module.shelves` 保持 `{id,name}` 对象数组。
- 文件名与目录规则：`日期 时间-类型-作者-文案`、图集 `_N`、重名 `(N)`、`safeName`、
  `getCoreName`、`makeWorkId` 全部与旧实现同口径。
- 读取自愈：缺 `work.json` 的 `作者/作品/` 目录会补建基础身份牌；`module` 里的板块/类别
  回填到 `bindings`（按 id，再按名字），并回填 `added` 时间、清理无主 `auto` 板块。
- 旧的 `server/lib-snapshot.json` 不再读取，可安全删除。

## 4. 原子写与 Windows 文件占用

- 同目录临时文件 + `sync_all` + `rename`；Windows 共享冲突最多重试 8 次。
- 删除 / 改名前处理只读属性；路径异常时用 `\\?\` 长路径兜底；跨盘移动复制校验大小后删源。
- 读 `data.json` 失败（损坏 / 被占用）时返回 500 并中止，绝不写回空表。
- 进程内写请求串行；跨进程（若仍同时开着其他写程序）最后写入者胜，与旧实现行为一致。

## 5. 验证

```bash
npm run typecheck
npm test
npm run build
cargo test --lib      # 含 27 个 Rust 测试
cargo build
```

Rust 测试覆盖：归档扫描/应用、作品编辑（改名 + 搬目录）、重复清理、板块删除、
导入预览/应用、作者删除、身份牌自愈、作者目录名解析、作品 id、路径边界等。
