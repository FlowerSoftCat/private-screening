/** 播放记录状态与持久化；只存作品 id，不上传、不扫描。 */
import { ref } from "vue";
import type { HistoryEntry } from "./types";
import { HISTORY_KEY, readJson, writeJson } from "./storage";

export const HISTORY_LIMIT = 80;

export const history = ref<HistoryEntry[]>(readJson(HISTORY_KEY, [] as HistoryEntry[]));

export function recordHistory(workId: string) {
  if (!workId) return;
  history.value = [{ workId, at: Date.now() }, ...history.value.filter((h) => h.workId !== workId)]
    .slice(0, HISTORY_LIMIT);
  writeJson(HISTORY_KEY, history.value);
}
