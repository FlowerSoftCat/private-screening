<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from "vue";
import { Copy, FolderOpen, Info, Layers, Pin, Play, Settings2, UserRound } from "lucide-vue-next";
import { mediaAbsPath } from "../lib/api";
import {
  closeContext, contextPos, contextWork, coverUrl, openAuthor, openWorkManage, play,
  revealPath, selectWork, toast, todayWorks, toggleWorkPin, view, visibleWorks, works
} from "../lib/store";

const work = computed(() => contextWork.value);
const list = computed(() => {
  const w = work.value;
  if (w && view.value === "overview") {
    const today = todayWorks.value.slice(0, 4);
    if (today.some((item) => item.id === w.id)) return today;
    const recent = works.value.slice(0, 8);
    if (recent.some((item) => item.id === w.id)) return recent;
  }
  return visibleWorks.value.length ? visibleWorks.value : works.value;
});

const items = computed(() => {
  const w = work.value;
  if (!w) return [];
  const source = list.value;
  return [
    { id: "play", label: "播放作品", hint: "空格 / 回车", icon: Play, run: () => play(w, source) },
    { id: "detail", label: "查看作品档案", hint: "详情", icon: Info, run: () => selectWork(w, source) },
    { id: "pin", label: Number(w.pinnedAt) > 0 ? "取消置顶作品" : "置顶作品", hint: "P", icon: Pin, run: () => { void toggleWorkPin(w); } },
    { id: "author", label: "查看 " + w.authorName, hint: "作者主页", icon: UserRound, run: () => openAuthor(w.authorName) },
    { id: "shelves", label: "加入 / 移出板块", hint: "归属", icon: Layers, run: () => openWorkManage(w) },
    { id: "manage", label: "管理作品（置顶 / 改名 / 删除 / BGM）", hint: "写盘", icon: Settings2, run: () => openWorkManage(w) },
    { id: "reveal", label: "在文件夹中显示", hint: "资源管理器", icon: FolderOpen, run: () => revealPath(w.rel).catch((e) => toast(e instanceof Error ? e.message : String(e), "error")) },
    { id: "copy", label: "复制完整路径", hint: "Ctrl C", icon: Copy, run: async () => {
      try {
        const absolute = await mediaAbsPath(w.rel);
        await navigator.clipboard.writeText(absolute || w.rel);
        toast("完整路径已复制", "ok");
      } catch { toast("复制失败", "error"); }
    } }
  ];
});

function run(item: { run: () => void }) {
  closeContext();
  item.run();
}
function onDoc(e: PointerEvent) {
  if (!contextWork.value) return;
  if ((e.target as Element | null)?.closest(".ctx-menu")) return;
  closeContext();
}
function onKey(e: KeyboardEvent) {
  if (e.key !== "Escape" || !contextWork.value) return;
  e.preventDefault();
  closeContext();
}
onMounted(() => {
  document.addEventListener("pointerdown", onDoc, true);
  window.addEventListener("keydown", onKey);
  window.addEventListener("blur", closeContext);
});
onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", onDoc, true);
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("blur", closeContext);
});
</script>

<template>
  <Teleport to="body">
    <Transition name="fade">
      <div
        v-if="work"
        class="ctx-menu"
        :style="{ left: contextPos.x + 'px', top: contextPos.y + 'px' }"
        @pointerdown.stop
        @contextmenu.prevent
      >
        <div class="ctx-work">
          <img :src="coverUrl(work)" alt="" />
          <div>
            <b>{{ work.title || "未命名作品" }}</b>
            <span>{{ work.authorName }} · {{ work.date || "日期未知" }}</span>
          </div>
        </div>
        <div class="ctx-items">
          <button v-for="item in items" :key="item.id" class="ctx-item" @click="run(item)">
            <component :is="item.icon" :size="15" />
            <span>{{ item.label }}</span>
            <kbd v-if="item.hint">{{ item.hint }}</kbd>
          </button>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
