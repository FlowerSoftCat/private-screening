import { detailOpen, player, playerNext, settingsOpen } from "./store";

/**
 * 全局滚轮路由。
 *
 * 背景：窗口内是「多层 flex + 各自 overflow:auto」的结构，滚轮事件只落在指针
 * 正下方的元素上。当指针停在不可滚动的区域（页面标题、卡片间隙、详情抽屉的
 * 遮罩、板块头等）时，浏览器找不到可滚动祖先，滚轮就“什么都不做”。这类问题
 * 在打开作者页 / 作品档案后最明显：内容还在，但指针稍微偏上一点滚不动。
 *
 * 处理策略：
 * 1. 指针下方本身有可滚动祖先 —— 交给浏览器原生滚动，不干预。
 * 2. 没有可滚动祖先 —— 把滚动量转交给当前界面的主滚动容器。
 * 3. 影院播放器内没有页面滚动 —— 滚轮按阈值切换上一个 / 下一个作品；
 *    指针在作者作品栏里时仍然滚动该栏。
 */

const LINE_HEIGHT = 32;
const PAGE_HEIGHT = 720;
const STEP_THRESHOLD = 48;
const SWITCH_COOLDOWN = 340;

function normalizeDelta(e: WheelEvent): number {
  if (e.deltaMode === 1) return e.deltaY * LINE_HEIGHT;
  if (e.deltaMode === 2) return e.deltaY * PAGE_HEIGHT;
  return e.deltaY;
}

function isScrollableY(el: HTMLElement): boolean {
  const overflowY = getComputedStyle(el).overflowY;
  if (!/(auto|scroll|overlay)/.test(overflowY)) return false;
  return el.scrollHeight - el.clientHeight > 1;
}

function canScrollY(el: HTMLElement, delta: number): boolean {
  if (!isScrollableY(el)) return false;
  // 到达滚动边界时，显式将事件路由到当前主内容，避免 overflow:hidden 的外层吞掉滚轮。
  if (delta < 0) return el.scrollTop > 1;
  if (delta > 0) return el.scrollTop + el.clientHeight < el.scrollHeight - 1;
  return false;
}

function scrollableAncestor(el: Element | null, delta: number): HTMLElement | null {
  let cur = el as HTMLElement | null;
  while (cur && cur !== document.body && cur !== document.documentElement) {
    if (canScrollY(cur, delta)) return cur;
    cur = cur.parentElement;
  }
  return null;
}

function visibleScroller(selector: string): HTMLElement | null {
  const items = document.querySelectorAll<HTMLElement>(selector);
  for (const item of items) {
    if (item.clientHeight > 0 && isScrollableY(item)) return item;
  }
  return null;
}

function activeStageScroller(): HTMLElement | null {
  return visibleScroller(".stage [data-scroll-root]");
}

let acc = 0;
let lastSwitch = 0;

function handleWheel(e: WheelEvent) {
  if (e.defaultPrevented || e.ctrlKey) return;
  const target = e.target as Element | null;
  const insidePlayerDrawer = !!target?.closest?.(".player-author");

  if (player.open) {
    // 打开作者作品栏时，固定标题 / 底部留白也应滚动列表；列表自身仍使用原生滚动。
    if (insidePlayerDrawer) {
      const list = visibleScroller(".player-author .pa-scroll");
      const delta = normalizeDelta(e);
      if (!list || !delta) return;

      // The author header/footer are outside the list's scroll tree; route their
      // wheel events directly into the list while it can still move.
      if (!list.contains(target) || !canScrollY(list, delta)) {
        e.preventDefault();
        list.scrollTop += delta;
      }
      return;
    }
    const delta = normalizeDelta(e);
    if (!delta) return;
    e.preventDefault();
    const now = performance.now();
    if (now - lastSwitch < SWITCH_COOLDOWN) {
      acc = 0;
      return;
    }
    acc += delta;
    if (Math.abs(acc) < STEP_THRESHOLD) return;
    if (playerNext(acc > 0 ? 1 : -1)) lastSwitch = now;
    acc = 0;
    return;
  }

  acc = 0;
  const delta = normalizeDelta(e);

  if (detailOpen.value && target?.closest?.(".detail")) {
    if (!delta) return;
    const detail = visibleScroller(".detail [data-scroll-root]");
    const insideDetailScroller = !!detail && detail.contains(target);

    // The drawer header and other fixed areas are siblings of the scroll root,
    // so native scrolling cannot move the drawer when the pointer is there.
    if (detail && canScrollY(detail, delta)) {
      if (!insideDetailScroller) {
        e.preventDefault();
        detail.scrollTop += delta;
      }
      return;
    }

    // At the drawer boundary, scroll the underlying page only when the pointer
    // is over the fixed header/footer. Inside the drawer list, let the event stop.
    if (insideDetailScroller) return;
    const stage = activeStageScroller();
    if (stage) {
      e.preventDefault();
      stage.scrollTop += delta;
    }
    return;
  }

  const scroller = scrollableAncestor(target, delta);
  if (scroller) return;

  // 侧栏本身不可滚动时不做兜底：避免鼠标停在侧栏上却滚动主内容。
  if (target?.closest?.(".sidebar")) return;

  // 弹层打开时，只让弹层自己的列表跟随滚轮，不带动背后的页面。
  if (settingsOpen.value) {
    const list = visibleScroller(".settings-scroll");
    if (!list) return;
    e.preventDefault();
    list.scrollTop += normalizeDelta(e);
    return;
  }

  // 作者页有固定标题和右侧字母导航；指针落在这些非滚动区域时也路由到作者列表。
  if (target?.closest?.(".authors")) {
    const authors = visibleScroller(".authors-scroll");
    if (!authors || !delta) return;
    e.preventDefault();
    authors.scrollTop += delta;
    return;
  }

  // 档案抽屉之外（遮罩上）的滚轮，滚动背后的作品列表，而不是静默丢弃。
  const stage = activeStageScroller();
  if (!stage || !delta) return;
  e.preventDefault();
  stage.scrollTop += delta;
}

let installed = false;

export function installWheelRouter() {
  if (installed) return () => {};
  installed = true;
  window.addEventListener("wheel", handleWheel, { passive: false });
  return () => {
    installed = false;
    window.removeEventListener("wheel", handleWheel);
  };
}
