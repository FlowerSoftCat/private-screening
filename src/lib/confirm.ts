import { reactive } from "vue";

export interface ConfirmOptions {
  title?: string;
  message: string;
  confirmText?: string;
  cancelText?: string;
  danger?: boolean;
}

type ConfirmState = Required<Omit<ConfirmOptions, "title">> & {
  title: string;
  open: boolean;
  resolve?: (value: boolean) => void;
};

/** 全局确认框状态：避免使用系统 window.confirm 破坏客户端风格。 */
export const confirmState = reactive<ConfirmState>({
  open: false,
  title: "请确认",
  message: "",
  confirmText: "确认",
  cancelText: "取消",
  danger: false,
  resolve: undefined
});

export function askConfirm(options: ConfirmOptions): Promise<boolean> {
  confirmState.resolve?.(false);
  confirmState.title = options.title || "请确认";
  confirmState.message = options.message;
  confirmState.confirmText = options.confirmText || "确认";
  confirmState.cancelText = options.cancelText || "取消";
  confirmState.danger = options.danger === true;
  confirmState.open = true;
  return new Promise((resolve) => {
    confirmState.resolve = resolve;
  });
}

export function settleConfirm(value: boolean) {
  const resolve = confirmState.resolve;
  confirmState.open = false;
  confirmState.resolve = undefined;
  resolve?.(value);
}
