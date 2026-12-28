export type ExportResult = { saved: string[]; failed: string[] };

export function exportFeedback({ saved, failed }: ExportResult) {
  const count = saved.length;
  const summary =
    count === 0
      ? "No PNGs saved."
      : failed.length
        ? `Saved ${count} of ${count + failed.length} PNGs.`
        : `Saved ${count} PNG${count === 1 ? "" : "s"}.`;
  return {
    failure: count === 0 || failed.length > 0,
    message: [summary, ...failed, ...saved].join("\n"),
  };
}
