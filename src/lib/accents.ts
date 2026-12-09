/** 主题强调色：纯数据，供 store 与设置页共用。 */

export type AccentId =
  | "clay" | "olive" | "ochre" | "slate"
  | "rose" | "indigo" | "forest" | "plum" | "teal" | "sand";

export const ACCENTS: Array<{ id: AccentId; label: string; color: string; deep: string; soft: string }> = [
  { id: "clay", label: "陶土", color: "#bf5a3c", deep: "#9e452c", soft: "rgba(191, 90, 60, 0.12)" },
  { id: "olive", label: "橄榄", color: "#6d7756", deep: "#545d41", soft: "rgba(109, 119, 86, 0.14)" },
  { id: "ochre", label: "赭金", color: "#ad7a31", deep: "#8b5e1f", soft: "rgba(173, 122, 49, 0.14)" },
  { id: "slate", label: "青灰", color: "#557482", deep: "#3f5d6b", soft: "rgba(85, 116, 130, 0.14)" },
  { id: "rose", label: "玫瑰", color: "#b05a6d", deep: "#8d4254", soft: "rgba(176, 90, 109, 0.14)" },
  { id: "indigo", label: "靛青", color: "#566b9e", deep: "#3f527f", soft: "rgba(86, 107, 158, 0.14)" },
  { id: "forest", label: "墨绿", color: "#4f7057", deep: "#3a5741", soft: "rgba(79, 112, 87, 0.14)" },
  { id: "plum", label: "梅紫", color: "#7d5a86", deep: "#62426b", soft: "rgba(125, 90, 134, 0.14)" },
  { id: "teal", label: "湖蓝", color: "#3f7a7d", deep: "#2f5f62", soft: "rgba(63, 122, 125, 0.14)" },
  { id: "sand", label: "暖沙", color: "#9a7b50", deep: "#7a5f39", soft: "rgba(154, 123, 80, 0.14)" }
];

