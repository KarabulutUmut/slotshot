import { useCallback, useLayoutEffect, useRef } from "react";

// Chromium blurs a button as soon as it becomes disabled. Restore keyboard
// focus on completion only if the user hasn't moved to a different control.
export function useActionFocus(busy: boolean) {
  const trigger = useRef<HTMLButtonElement | null>(null);
  useLayoutEffect(() => {
    if (busy) return;
    if (document.activeElement?.matches("body, dialog"))
      trigger.current?.focus();
    trigger.current = null;
  }, [busy]);
  return useCallback(() => {
    if (document.activeElement instanceof HTMLButtonElement)
      trigger.current = document.activeElement;
  }, []);
}
