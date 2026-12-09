import { reactive } from "vue";

type Resolver = (path: string | null) => void;
export const folderPicker = reactive({
  open: false,
  title: "选择文件夹",
  startPath: "",
  resolver: null as Resolver | null
});

export function pickFolder(title = "选择文件夹", startPath = ""): Promise<string | null> {
  if (folderPicker.open) finishFolderPicker(null);
  folderPicker.title = title;
  folderPicker.startPath = startPath;
  folderPicker.open = true;
  return new Promise((resolve) => { folderPicker.resolver = resolve; });
}

export function finishFolderPicker(path: string | null) {
  const resolve = folderPicker.resolver;
  folderPicker.resolver = null;
  folderPicker.open = false;
  resolve?.(path);
}
