<script setup lang="ts">
import { ChevronLeft, ChevronRight, Pause, Play, Volume2, VolumeX } from "lucide-vue-next";
import { actionKeyLabel } from "../lib/store";

const props = defineProps<{
  hasTimeline: boolean;
  playing: boolean;
  currentLabel: string;
  durationLabel: string;
  kindLabel: string;
  muted: boolean;
  volume: number;
  filesCount: number;
  fileIndex: number;
  activeFileName: string;
  current: number;
  duration: number;
  progress: number;
}>();

defineEmits<{
  togglePlay: [];
  toggleMute: [];
  volume: [Event];
  seek: [Event];
  file: [number];
  fileTo: [number];
}>();
</script>

<template>
  <div class="player-dock">
    <div class="dock-row">
      <div class="dock-left">
        <button
          class="pc-btn is-play"
          :title="playing ? '暂停（' + actionKeyLabel('togglePlay') + '）' : '播放（' + actionKeyLabel('togglePlay') + '）'"
          @click="$emit('togglePlay')"
        >
          <Pause v-if="playing" :size="15" fill="currentColor" />
          <Play v-else :size="15" fill="currentColor" />
        </button>
        <span v-if="hasTimeline" class="pc-time">{{ currentLabel }} <i>/</i> {{ durationLabel }}</span>
        <span v-else class="pc-still">{{ kindLabel }}</span>
        <div v-if="hasTimeline" class="pc-vol">
          <button class="pc-btn" :title="(muted ? '取消静音' : '静音') + ' · ' + actionKeyLabel('toggleMute')" @click="$emit('toggleMute')">
            <VolumeX v-if="muted" :size="15" />
            <Volume2 v-else :size="15" />
          </button>
          <input class="pc-vol-range" title="音量" type="range" min="0" max="1" step="0.01" :value="muted ? 0 : volume" @input="$emit('volume', $event)" @keydown.stop />
        </div>
        <div v-if="filesCount > 1" class="pc-files" :title="activeFileName">
          <button class="pc-btn" :title="'上一个文件（' + actionKeyLabel('filePrev') + '）'" @click="$emit('file', -1)"><ChevronLeft :size="14" /></button>
          <span>{{ fileIndex + 1 }} / {{ filesCount }}</span>
          <button class="pc-btn" :title="'下一个文件（' + actionKeyLabel('fileNext') + '）'" @click="$emit('file', 1)"><ChevronRight :size="14" /></button>
        </div>
      </div>
    </div>
    <div v-if="filesCount > 0 && (filesCount > 1 || !hasTimeline)" class="pc-segments" role="group" aria-label="文件进度">
      <button
        v-for="n in filesCount"
        :key="n"
        class="pc-seg"
        :class="{ 'is-current': n - 1 === fileIndex, 'is-done': n - 1 < fileIndex }"
        :title="'跳到第 ' + n + ' 个文件'"
        :aria-label="'跳到第 ' + n + ' 个文件'"
        @click="$emit('fileTo', n - 1)"
        @keydown.stop
      >
        <span :style="{ width: (n - 1 < fileIndex ? 100 : n - 1 === fileIndex ? progress : 0) + '%' }"></span>
      </button>
    </div>
    <input
      v-if="hasTimeline && filesCount <= 1"
      class="pc-range"
      type="range"
      aria-label="播放进度"
      title="拖动定位播放进度（进度步长可在设置里改）"
      min="0"
      :max="duration || 0"
      step="0.01"
      :value="current"
      :style="{ '--progress': progress + '%' }"
      @input="$emit('seek', $event)"
      @keydown.stop
    />
  </div>
</template>
