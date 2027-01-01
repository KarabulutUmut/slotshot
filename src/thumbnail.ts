/** One mounted preview owns one URL. Ignore reads that outlive the preview. */
export function loadThumbnail(
  request: Promise<ArrayBuffer>,
  display: (url: string) => void,
  unavailable: (failed: boolean) => void,
) {
  let disposed = false;
  let url: string | undefined;
  let failed = false;
  void request
    .then((bytes) => {
      if (disposed) return;
      url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
      display(url);
    })
    .catch(() => {
      if (disposed) return;
      failed = true;
      unavailable(true);
    });
  return () => {
    disposed = true;
    if (url) URL.revokeObjectURL(url);
    if (failed) unavailable(false);
  };
}
