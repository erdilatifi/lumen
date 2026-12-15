export function listedChoice(chosen: string, options: { id: string }[] | undefined): string {
  return options?.some((o) => o.id === chosen) ? chosen : "";
}

export function submitsQuestion(e: { key: string; shiftKey: boolean; nativeEvent: { isComposing?: boolean } }): boolean {
  return e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing;
}
