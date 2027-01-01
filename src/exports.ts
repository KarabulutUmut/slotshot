export type ExportResult = { saved: string[]; failed: string[] };

export function exportFeedback({ saved, failed }: ExportResult) {
  const count = saved.length;
  const total = count + failed.length;
  const summary =
    total === 0
      ? "No PNGs saved."
      : `Saved ${count}${failed.length ? ` of ${total}` : ""} PNG${total === 1 ? "" : "s"}.`;
  return {
    failure: count === 0 || failed.length > 0,
    message: [summary, ...failed, ...saved].join("\n"),
  };
}
