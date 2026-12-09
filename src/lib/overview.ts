/** 总览随机批次：与 store 解耦，便于单测。 */
import { ref } from "vue";

/** 总览随机批次：每次启动、切回总览、退出播放都会换一个新种子。 */
export const overviewEpoch = ref(Date.now() >>> 0);
export function bumpOverview() {
  overviewEpoch.value = (overviewEpoch.value + 0x9e3779b9) >>> 0;
}
function overviewHash(id: string, seed: number): number {
  let h = (2166136261 ^ seed) >>> 0;
  for (let i = 0; i < id.length; i++) {
    h ^= id.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h >>> 0;
}
/** 按当前种子稳定地挑一批作品；同一次渲染内不会抖动。 */
export function pickOverview<T extends { id: string }>(items: T[], count: number): T[] {
  const seed = overviewEpoch.value;
  return items
    .slice()
    .sort((a, b) => overviewHash(a.id, seed) - overviewHash(b.id, seed))
    .slice(0, count);
}

