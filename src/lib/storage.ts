/** localStorage 读写与键名集中管理。 */

export const UI_KEY = "lumen.ui.v1";
export const HISTORY_KEY = "lumen.history.v1";

export function readJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

export function writeJson(key: string, value: unknown): void {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* 存储不可用时保持内存状态 */ }
}
