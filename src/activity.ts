export type Task =
  "capture" | "export" | "drag" | "storage" | "folder" | "window";
export type Activity = {
  message: string;
  issues: Partial<Record<Task, string>>;
};

// Keep unresolved failures visible through unrelated successes. There is only
// one current result per failed task, with no persisted activity history.
export function reportActivity(
  current: Activity,
  task: Task,
  message: string,
  failed: boolean,
): Activity {
  const issues = { ...current.issues };
  if (failed) issues[task] = message;
  else delete issues[task];
  return { message: failed ? "" : message, issues };
}
