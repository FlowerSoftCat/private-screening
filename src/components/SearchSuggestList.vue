<script setup lang="ts">
import type { Author, Work } from "../lib/types";

defineProps<{ works: Work[]; authors: Author[] }>();
const emit = defineEmits<{ pickWork: [Work]; pickAuthor: [Author] }>();
</script>

<template>
  <div v-if="works.length || authors.length" class="search-suggest" role="listbox" aria-label="搜索候选">
    <template v-if="authors.length">
      <div class="search-suggest-title">作者</div>
      <button
        v-for="a in authors"
        :key="'a-' + a.id"
        type="button"
        class="search-suggest-row"
        role="option"
        @mousedown.prevent
        @click.stop="emit('pickAuthor', a)"
      >
        <span class="search-suggest-kind is-author">作者</span>
        <b>{{ a.name }}</b>
        <small>{{ a.count }} 件作品</small>
      </button>
    </template>
    <template v-if="works.length">
      <div class="search-suggest-title">作品</div>
      <button
        v-for="w in works"
        :key="'w-' + w.id"
        type="button"
        class="search-suggest-row"
        role="option"
        @mousedown.prevent
        @click.stop="emit('pickWork', w)"
      >
        <span class="search-suggest-kind">作品</span>
        <b>{{ w.title || "（无标题）" }}</b>
        <small>{{ w.authorName }}<template v-if="w.date"> · {{ w.date }}</template></small>
      </button>
    </template>
  </div>
</template>
