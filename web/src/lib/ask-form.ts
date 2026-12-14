export function usableIndex(chosen: string, indexes: { id: string }[] | undefined): string {
  return indexes?.some((i) => i.id === chosen) ? chosen : "";
}

export function submitsQuestion(e: { key: string; shiftKey: boolean; nativeEvent: { isComposing?: boolean } }): boolean {
  return e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing;
}
