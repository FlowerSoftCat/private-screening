<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { X, Pin, Trash2, Save, Music2, FolderOpen, VolumeX } from "lucide-vue-next";
import { manage } from "../lib/manage";
import { removeWorkAudio, revealPath, thumbUrl } from "../lib/api";
import { beginOperation, closeWorkManage, endOperation, refreshAfterWrite, shelves, toast, workManage, works } from "../lib/store";
import { askConfirm } from "../lib/confirm";

const busy = ref("");
const title = ref("");
const author = ref("");
const renameFiles = ref(true);
const applyAuthorToAll = ref(true);
const bgmPath = ref("");
const bgmRemove = ref("");
const confirmDelete = ref(false);
const shelfBusy = ref("");
watch([busy, shelfBusy], ([b, s]) => {
  const label = b || (s ? "更新板块归属" : "");
  if (!label) {
    endOperation();
    return;
  }
  const detail = label.includes("删除")
    ? "正在删除作品并清理关联文件，请稍候…"
    : label.includes("背景音")
      ? "正在重新封装视频流，可能需要几秒…"
      : label.includes("保存")
        ? "正在写入作品信息和文件，请稍候…"
        : "正在更新作品库，请稍候…";
  beginOperation(label, detail);
});

// 刷新作品库后 workManage 仍是旧对象；始终按 id 取最新一份，置顶/板块状态才不会回退。
const work = computed(() => {
  const target = workManage.value;
  if (!target) return null;
  return works.value.find((w) => w.id === target.id) || target;
});
const pinned = computed(() => !!(work.value && Number(work.value.pinnedAt) > 0));

watch(work, (w) => {
  title.value = w?.title || "";
  author.value = w?.authorName || "";
  confirmDelete.value = false;
  bgmPath.value = "";
  bgmRemove.value = "";
});

function fail(e: unknown) {
  toast(typeof e === "string" ? e : e instanceof Error ? e.message : String(e), "error");
}
async function run(label: string, fn: () => Promise<any>, rescan = false, close = false, success?: string) {
  if (busy.value) return;
  busy.value = label;
  try {
    const r = await fn();
    if (r && r.ok === false) throw new Error(r.reason || label + "失败");
    await refreshAfterWrite(rescan);
    toast(success || label + "完成", "ok");
    if (close) closeWorkManage();
  } catch (e) {
    fail(e);
  } finally {
    busy.value = "";
  }
}
function inShelf(id: string) {
  return !!work.value?.shelves.includes(id);
}
async function toggleShelf(id: string) {
  const w = work.value;
  if (!w || shelfBusy.value) return;
  const next = inShelf(id) ? w.shelves.filter((s) => s !== id) : [...w.shelves, id];
  shelfBusy.value = id;
  try {
    const r = await manage.setShelfBinding(w.rel, next);
    if (r && r.ok === false) throw new Error(r.reason || "保存板块归属失败");
    await refreshAfterWrite(false);
    toast((inShelf(id) ? "已加入" : "已移出") + "板块", "ok");
  } catch (e) {
    fail(e);
  } finally {
    shelfBusy.value = "";
  }
}
async function togglePin() {
  if (!work.value) return;
  await run(pinned.value ? "取消置顶" : "置顶", () => manage.setWorkPin(work.value!.rel, !pinned.value), true, false, pinned.value ? "已取消置顶" : "已置顶");
}
async function saveEdit() {
  const w = work.value;
  if (!w) return;
  await run("保存作品信息", () => manage.editWork({
    rel: w.rel,
    title: title.value.trim() || undefined,
    author: author.value.trim() || undefined,
    renameFiles: renameFiles.value,
    applyAuthorToAll: applyAuthorToAll.value
  }), true, true, "作品信息已更新");
}
async function removeWork() {
  const w = work.value;
  if (!w) return;
  await run("删除作品", () => manage.deleteWork(w.rel), true, true, "作品已删除");
}
async function addBgm() {
  const w = work.value;
  const p = bgmPath.value.trim();
  if (!w || !p) return;
  await run("添加背景音乐", () => manage.addWorkBgm(w.rel, [p], "copy"), true, false, "背景音乐已添加");
  bgmPath.value = "";
}
async function removeBgm() {
  const w = work.value;
  const f = bgmRemove.value.trim();
  if (!w || !f) return;
  await run("移除背景音乐", () => manage.removeWorkBgm(w.rel, f), true, false, "背景音乐已移除");
  bgmRemove.value = "";
}

async function stripAudio() {
  const w = work.value;
  if (!w || w.audioRemoved) return;
  const ok = await askConfirm({
    title: "去除背景音",
    message: "将永久移除这个视频/实况文件中的音轨。\n\n· 视频画面会用流复制，不重新编码，画质无损；\n· 文件体积会减少（少掉的只是音频轨）；\n· 操作不可逆，不能恢复原音频。",
    confirmText: "永久去除",
    cancelText: "取消",
    danger: true
  });
  if (!ok) return;
  await run(
    "去除背景音",
    () => removeWorkAudio(w.rel, w.files.map((f) => f.name)),
    true,
    false,
    "背景音已永久去除"
  );
}
async function reveal() {
  if (!work.value) return;
  try { await revealPath(work.value.rel); } catch (e) { fail(e); }
}
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div v-if="work" class="settings-scrim" @pointerdown.self="closeWorkManage"></div>
    </Transition>
    <Transition name="settings">
      <section v-if="work" class="settings wm" role="dialog" aria-label="作品管理">
        <aside class="settings-rail">
          <div class="settings-kicker">WORK</div>
          <h2>作品管理</h2>
          <div class="wm-cover"><img :src="thumbUrl(work.coverRel || work.rel)" alt="" /></div>
          <p class="settings-rail-hint">{{ work.authorName }}<br />{{ work.date }} {{ work.time }}</p>
          <p class="settings-rail-hint wm-rel">{{ work.rel }}</p>
        </aside>
        <div class="settings-main">
          <header class="settings-head">
            <div>
              <div class="settings-kicker">EDIT</div>
              <h2 class="wm-title">{{ work.title || "未命名作品" }}</h2>
              <p>板块归属、置顶、改名、删除与背景音乐都会真实写回作品库。</p>
            </div>
            <button class="icon-btn" title="关闭" @click="closeWorkManage"><X :size="17" /></button>
          </header>

          <div class="settings-scroll" data-scroll-root>
            <section class="settings-block">
              <div class="settings-label"><FolderOpen :size="14" />板块归属</div>
              <div class="wm-shelves">
                <label v-for="s in shelves" :key="s.id" class="wm-shelf" :class="{ 'is-on': inShelf(s.id) }">
                  <input type="checkbox" :checked="inShelf(s.id)" :disabled="!!shelfBusy" @change="toggleShelf(s.id)" />
                  <i :style="{ background: s.color || 'var(--accent)' }"></i>
                  <span>{{ s.name }}</span>
                </label>
              </div>
            </section>

            <section class="settings-block is-split">
              <div>
                <div class="settings-label"><Pin :size="14" />作品置顶</div>
                <p class="settings-hint">置顶写入作品自己的 work.json，改名/换目录也会保留。</p>
              </div>
              <button class="switch" :class="{ 'is-on': pinned }" :aria-pressed="pinned" @click="togglePin"><span></span></button>
            </section>

            <section class="settings-block">
              <div class="settings-label"><Save :size="14" />改名 / 改作者</div>
              <div class="wm-field"><label>作品名</label><input v-model="title" class="lib-root-input" /></div>
              <div class="wm-field"><label>作者名</label><input v-model="author" class="lib-root-input" /></div>
              <label class="wm-check"><input v-model="renameFiles" type="checkbox" />同时重命名磁盘文件</label>
              <label class="wm-check"><input v-model="applyAuthorToAll" type="checkbox" />该作者的全部作品一起改</label>
              <button class="btn btn-primary btn-sm" :disabled="!!busy" @click="saveEdit">保存并写盘</button>
            </section>

            <section v-if="work.kind === 'gallery' || work.kind === 'image'" class="settings-block">
              <div class="settings-label"><Music2 :size="14" />背景音乐</div>
              <div class="wm-field"><label>音频路径</label><input v-model="bgmPath" class="lib-root-input" placeholder="绝对路径，复制进作品目录" /></div>
              <button class="btn btn-ghost btn-sm" :disabled="!bgmPath.trim() || !!busy" @click="addBgm">添加（复制）</button>
              <div class="wm-field"><label>移除文件名</label><input v-model="bgmRemove" class="lib-root-input" placeholder="作品目录内的音频文件名" /></div>
              <button class="btn btn-ghost btn-sm" :disabled="!bgmRemove.trim() || !!busy" @click="removeBgm">移除</button>
            </section>

            <section v-if="work.kind === 'video' || work.kind === 'live'" class="settings-block">
              <div class="settings-label"><VolumeX :size="14" />去除背景音</div>
              <p class="settings-hint">永久移除视频/实况文件里的音轨，只保留画面。视频流不重新编码，画质无损；文件体积会减少音频轨那一部分。不可逆，只处理视频类媒体。</p>
              <button
                class="btn btn-ghost btn-sm"
                :disabled="!!busy || !!work.audioRemoved"
                @click="stripAudio"
              >{{ work.audioRemoved ? "已去除背景音" : "去除背景音…" }}</button>
            </section>

            <section class="settings-block">
              <div class="settings-label"><FolderOpen :size="14" />文件位置</div>
              <button class="btn btn-ghost btn-sm" @click="reveal">在文件夹中显示</button>
            </section>

            <section class="settings-block is-toggle">
              <div>
                <div class="settings-label"><Trash2 :size="14" />删除作品</div>
                <p class="settings-hint">永久删除磁盘文件，不可恢复。删除前请确认。</p>
              </div>
              <button v-if="!confirmDelete" class="btn btn-ghost btn-sm" @click="confirmDelete = true">删除…</button>
              <button v-else class="btn btn-primary btn-sm" :disabled="!!busy" @click="removeWork">确认删除</button>
            </section>
          </div>

          <div v-if="busy" class="op-progress">
            <div class="op-progress-label">{{ busy }}…</div>
            <div class="op-progress-track"><i></i></div>
          </div>

          <footer class="settings-foot">
            <span>{{ busy ? "正在执行：" + busy : "修改会直接写入作品库，不做副本。" }}</span>
            <div class="settings-foot-actions"><button class="btn btn-ghost btn-sm" @click="closeWorkManage">关闭</button></div>
          </footer>
        </div>
      </section>
    </Transition>
  </Teleport>
</template>

<style scoped>
.wm { width: min(920px, 92vw); grid-template-columns: 230px minmax(0, 1fr); }
.wm-cover { margin-top: 14px; border-radius: 8px; overflow: hidden; background: var(--surface-3); aspect-ratio: 3/4; }
.wm-cover img { width: 100%; height: 100%; object-fit: cover; }
.wm-rel { word-break: break-all; font-size: 8.5px; }
.wm-title { max-width: 520px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.wm-shelves { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px; }
.wm-shelf { display: inline-flex; align-items: center; gap: 6px; padding: 6px 10px; border: 1px solid var(--line); border-radius: 99px; font-size: 10.5px; color: var(--ink-3); cursor: pointer; }
.wm-shelf.is-on { border-color: var(--accent); background: var(--accent-soft); color: var(--ink); }
.wm-shelf input { display: none; }
.wm-shelf i { width: 7px; height: 7px; border-radius: 50%; }
.wm-field { display: flex; align-items: center; gap: 10px; margin-top: 10px; }
.wm-field label { width: 72px; flex-shrink: 0; font-size: 10px; color: var(--muted); }
.wm-check { display: flex; align-items: center; gap: 6px; margin-top: 8px; font-size: 10px; color: var(--ink-3); }
.settings-block .btn { margin-top: 10px; }
</style>
