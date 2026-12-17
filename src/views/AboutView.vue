<script setup lang="ts">
import { BookOpen, GitCommitHorizontal, Settings } from "lucide-vue-next";
import { openSettings } from "../lib/store";

interface Release { version: string; date: string; items: string[] }
const releases: Release[] = [
  {
    version: "0.7.0",
    date: "2026-12-09",
    items: [
      "导入解析：支持连续分隔符、无「视频/图集」类型段的中文作者名；导入后按源文件名补写作者、日期、类型，作者面板可正常归类。",
      "导入移动：等待预览缩略图释放句柄，增加长路径、PowerShell Move-Item、Shell.Application.MoveHere 多重移动回退；移动与复制结果分开统计。",
      "导入体验：默认跳过媒体库已有重复，路径历史可点击跳转，导入/移动/删除/保存/清理统一显示进度弹窗。",
      "重复清理：作品库自动扫描并提示；扫描结果展示每份缩略图、保留原件与将删除副本，支持分组勾选和清理确认。",
      "作者列表：包含只有 1 件作品的作者；数字、符号等非字母作者会进入 # 分组，并可通过作者搜索找到。",
      "刷新与排序：刷新作品库会真正重扫媒体目录并显示旋转/完成提示；默认排序可在设置修改，也可在全部作品用星标快速设为默认。",
      "启动与窗口：启动时改为最大化并保留任务栏；设置中可切换，不再隐藏任务栏。",
      "排序与权限：最近入库使用导入时间，最新日期使用拍摄日期；发布版申请管理员权限，详情页路径/定位文件提供打开反馈。",
      "实况播放：默认选中实况里的视频文件，不再把封面图当视频解码。",
      "管理员启动：WebView2 数据目录固定使用真实项目 .runtime，不再落到 subst 映射盘（如 L:），修复“无法读取和写入数据目录”；启动脚本会先结束旧实例，避免重复开客户端。",
      "实况文件：切到封面 JPEG 时使用图片渲染，不再把图片塞进 video 解码器。",
      "标题栏显示当前运行权限：管理员或普通权限，悬停可看说明。",
      "快速置顶：作品卡悬停可直接置顶作品，作者卡悬停可直接置顶作者；快捷键 P 按当前页面上下文切换，再按取消。"
    ]
  },
  {
    version: "0.6.0",
    date: "2026-12-01",
    items: [
      "播放器去掉多余底色/边框，改用模糊背景；媒体按比例完整显示并保留顶/底边距。",
      "作者栏 3/4/5 列卡片按 3:4 完整排布，不再重叠；点击作者名可进入作者主页。",
      "全屏收敛为「网页全屏」按钮（保留任务栏）；F11 客户端整屏改为全局快捷键，从播放器按钮移除。",
      "沉浸模式只保留作品，隐藏进度条/控件/文案，快捷键 I；与 F11 分离。",
      "搜索框在总览常驻、其他页面折叠为图标；排序/列数移入页面内容区，设置与刷新收进设置页。",
      "侧边栏模块拖拽增加浮起与阴影反馈；tooltip 层级修正。"
    ]
  },
  {
    version: "0.5.0",
    date: "2026-12-01",
    items: [
      "侧边栏「更多」改为向上手风琴与向上悬浮菜单，父项固定在组底部；面板标题字号整体放大。",
      "全站作者名去掉 @，统一为昵称写法；播放页移除 4/21 计数与常驻快捷键提示。",
      "播放器：左右箭头仅图集显示并垂直居中；新增自动连播开关；全屏菜单区分「播放器全屏 / 客户端全屏」，退出只还原播放器。",
      "播放器：拖拽切作品改为整舞台跟手（所有作品类型），阈值切换 + 回弹 + 画面/模糊背景淡入淡出。",
      "作者栏改为整条右侧栏：上下顶满、外框固定，列数只改变卡片尺寸（3:4）。",
      "新增快捷键弹窗（默认 ?，可在设置改键），补回静音键 m；设置新增静音启动、默认音量、记住沉浸、显示文案、图集轮播间隔。",
      "移除网页式面包屑与右上角统计，统计移入设置页；打开文件夹走系统资源管理器。"
    ]
  },
  {
    version: "0.4.0",
    date: "2026-12-01",
    items: [
      "播放器：沉浸模式可进可退（Esc 分层 / 右下角胶囊），换作品自动回到默认显示。",
      "播放器：作者栏固定 3:4 卡片，列数真正切换；纵向拖拽切作品 + 淡入淡出。",
      "播放器：进度条默认细线、悬停加粗、高精度拖拽；文案与进度条之间去掉空档。",
      "侧边栏：独立折叠按钮、滑动选中指示器、可拖拽调宽并持久化。",
      "作者主页：补齐抖音号 / 主页链接 / 简介的编辑与回显。",
      "新增关于页与版本迭代记录；补齐 Toast / Tooltip / Modal / Message / Popover 统一组件。",
      "总览页重写：压缩无效留白，切换模块后内容完整可见。"
    ]
  },
  {
    version: "0.3.0",
    date: "2026-12-01",
    items: [
      "管理：板块新建/改名/删除/拖拽排序，作品加入/移出板块。",
      "管理：作品与作者置顶、作品改名/改作者/删除、背景音乐、按作者归档、导入、重复清理、作者合并/关联/分类。",
      "全部管理写接口（板块、置顶、归属、作者资料/改名/合并、归档、导入、重复清理、作品编辑/删除、背景音乐）均由 Rust 直接读写 data.json / work.json / 媒体文件，桌面端不依赖外部后端。",
      "作者主页与板块页合并重复头部，统一作者名写法。"
    ]
  },
  {
    version: "0.2.0",
    date: "2026-11-30",
    items: [
      "修复启动链路：Vite 真路径启动 + 仅映射 CARGO_TARGET_DIR，消除依赖扫描重启与 EBUSY。",
      "作品读取：筛选跨页归零、搜索支持文件名、id 去重，全库 4922 件完整载入。",
      "网格列数 2–16 自定义并按页面作用域隔离；首页板块切换行。"
    ]
  },
  {
    version: "0.1.0",
    date: "2026-11-29",
    items: ["首个可用版本：Tauri + Vue 桌面外壳，本地库读取、虚拟网格、播放器、详情面板、偏好设置。"]
  }
];
</script>

<template>
  <div class="about" data-scroll-root>
    <header class="about-head">
      <div class="about-head-row">
        <div>
          <div class="bh-kicker">ABOUT</div>
          <h1>关于 Private Screening</h1>
          <p>本地影像资料库的桌面外壳 · 只读播放，管理操作写回作品库。</p>
        </div>
        <button class="icon-btn" title="设置" @click="openSettings()"><Settings :size="16" /></button>
      </div>
    </header>

    <section class="about-meta">
      <div class="about-card"><BookOpen :size="16" /><b>版本记录</b><span>从 0.1.0 开始积累每次改动</span></div>
      <div class="about-card"><GitCommitHorizontal :size="16" /><b>当前版本</b><span>{{ releases[0].version }} · {{ releases[0].date }}</span></div>
    </section>

    <section class="about-timeline">
      <article v-for="r in releases" :key="r.version" class="about-release">
        <div class="ar-dot"></div>
        <div class="ar-head"><b>v{{ r.version }}</b><span>{{ r.date }}</span></div>
        <ul><li v-for="(item, i) in r.items" :key="i">{{ item }}</li></ul>
      </article>
    </section>
  </div>
</template>

<style scoped>
.about { height: 100%; overflow: auto; padding: 26px 34px 48px; }
.about-head h1 { margin-top: 3px; font-family: var(--serif); font-size: 30px; font-weight: 600; }
.about-head p { margin-top: 5px; font-size: 11px; color: var(--muted); }
.about-meta { display: flex; gap: 10px; margin: 20px 0 24px; }
.about-card { flex: 1; display: grid; grid-template-columns: auto 1fr; align-items: center; gap: 3px 9px; padding: 13px 15px; border: 1px solid var(--line-soft); border-radius: 10px; background: var(--surface); }
.about-card svg { grid-row: span 2; color: var(--accent); }
.about-card b { font-size: 11px; font-weight: 600; }
.about-card span { font-size: 9.5px; color: var(--muted); }
.about-timeline { position: relative; padding-left: 18px; border-left: 1px solid var(--line); }
.about-release { position: relative; padding: 0 0 22px 10px; }
.ar-dot { position: absolute; left: -25px; top: 4px; width: 9px; height: 9px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 14%, transparent); }
.ar-head { display: flex; align-items: baseline; gap: 10px; }
.ar-head b { font-family: var(--serif); font-size: 16px; }
.ar-head span { font-family: var(--mono); font-size: 9px; color: var(--muted); }
.about-release ul { margin-top: 7px; padding-left: 16px; display: flex; flex-direction: column; gap: 4px; }
.about-release li { font-size: 10.5px; line-height: 1.7; color: var(--ink-2); }
</style>