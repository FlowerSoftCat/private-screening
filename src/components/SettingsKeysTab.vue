<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted } from "vue";
import { Keyboard, RotateCcw } from "lucide-vue-next";
import {
  KEY_ACTIONS, actionKeyLabel, addKey, assignKey, cancelKeyCapture,
  keyCapture, keyCaptureActive, keyFromEvent, keyLabel,
  removeKey, resetKeymap, startKeyCapture
} from "../lib/store";
import { SETTINGS_DRAFT_KEY } from "../lib/preferences";

const ui = inject(SETTINGS_DRAFT_KEY)!;
const label = (action: any) => actionKeyLabel(action, ui);

const playerActions = computed(() => KEY_ACTIONS.filter((a) => a.scope === "player"));
const globalActions = computed(() => KEY_ACTIONS.filter((a) => a.scope === "global"));

function begin(action: string, slot: number) { startKeyCapture(action as never, slot); }
function remove(action: string, slot: number) { removeKey(action as never, slot, ui); }
function add(action: string) { addKey(action as never); }

function onCapture(e: KeyboardEvent) {
  if (!keyCaptureActive.value) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  if (e.key === "Escape" && keyCapture.action !== "closePlayer") {
    cancelKeyCapture();
    return;
  }
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
  const key = keyFromEvent(e);
  if (!key || !keyCapture.action) return;
  assignKey(keyCapture.action, keyCapture.slot, key, ui);
}

onMounted(() => window.addEventListener("keydown", onCapture, true));
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onCapture, true);
  cancelKeyCapture();
});
</script>

<template>
  <section class="settings-block">
    <div class="settings-label"><Keyboard :size="14" />快捷键 · 完全自定义</div>
    <p class="settings-hint">点任意键位后按下新键即可改绑，Esc 取消。W / S 与 ↑ / ↓ 只切换作品，A / D 与 ← / → 只切换进度，不再占用音量；音量只用播放器里的滑杆。全局键在任意界面生效。</p>

    <div class="key-group-title">播放器内</div>
    <div class="key-rows">
      <div v-for="a in playerActions" :key="a.id" class="key-row">
        <div class="key-copy"><b>{{ a.label }}</b><small>{{ a.hint }}</small></div>
        <div class="key-chips">
          <button
            v-for="(k, i) in ui.keymap[a.id]"
            :key="a.id + '-' + i"
            class="key-chip"
            :class="{ 'is-capturing': keyCapture.action === a.id && keyCapture.slot === i }"
            title="点击后按下新键，Esc 取消"
            @click="begin(a.id, i)"
          >
            <span v-if="keyCapture.action === a.id && keyCapture.slot === i" class="key-wait">按键…</span>
            <span v-else>{{ keyLabel(k) }}</span>
            <i v-if="!a.required || ui.keymap[a.id].length > 1" class="key-remove" title="移除这个键" @click.stop="remove(a.id, i)">×</i>
          </button>
          <button v-if="ui.keymap[a.id].length < 4" class="key-add" title="添加一个备用键" @click="add(a.id)">＋</button>
          <span v-if="!ui.keymap[a.id].length" class="key-empty">未绑定</span>
        </div>
      </div>
    </div>

    <div v-if="globalActions.length" class="key-group-title">全局</div>
    <div v-if="globalActions.length" class="key-rows">
      <div v-for="a in globalActions" :key="a.id" class="key-row">
        <div class="key-copy"><b>{{ a.label }}</b><small>{{ a.hint }}</small></div>
        <div class="key-chips">
          <button
            v-for="(k, i) in ui.keymap[a.id]"
            :key="a.id + '-' + i"
            class="key-chip"
            :class="{ 'is-capturing': keyCapture.action === a.id && keyCapture.slot === i }"
            title="点击后按下新键，Esc 取消"
            @click="begin(a.id, i)"
          >
            <span v-if="keyCapture.action === a.id && keyCapture.slot === i" class="key-wait">按键…</span>
            <span v-else>{{ keyLabel(k) }}</span>
            <i v-if="!a.required || ui.keymap[a.id].length > 1" class="key-remove" title="移除这个键" @click.stop="remove(a.id, i)">×</i>
          </button>
          <button v-if="ui.keymap[a.id].length < 4" class="key-add" title="添加一个备用键" @click="add(a.id)">＋</button>
          <span v-if="!ui.keymap[a.id].length" class="key-empty">未绑定</span>
        </div>
      </div>
    </div>

    <div class="key-foot">
      <span>当前：{{ label('prevWork') }} / {{ label('nextWork') }} 切换作品 · {{ label('seekBack') }} / {{ label('seekForward') }} 切换进度</span>
      <button class="btn btn-ghost btn-sm" @click="resetKeymap(ui)"><RotateCcw :size="12" />恢复默认按键</button>
    </div>
  </section>
</template>
