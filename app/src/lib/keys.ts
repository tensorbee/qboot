// Shortcut matching with the platform modifier (spec/09 §7.1): `mod` is Cmd on
// macOS and Ctrl elsewhere.

export const isMac = (): boolean =>
  typeof navigator !== "undefined" &&
  /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

/** Canonical name for a key event: "mod+k", "mod+shift+t", "?", "F6", "shift+F6", "Escape". */
export function keyName(
  e: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">,
): string {
  const mod = isMac() ? e.metaKey : e.ctrlKey;
  const parts: string[] = [];
  if (mod) parts.push("mod");
  if (e.altKey) parts.push("alt");
  let key = e.key;
  // Shift is part of printable characters ("?", "D"), named for other keys.
  const printable = key.length === 1;
  if (e.shiftKey && (!printable || mod)) parts.push("shift");
  if (printable) key = mod ? key.toLowerCase() : key;
  parts.push(key);
  return parts.join("+");
}

/** Display form: "⌘K" on macOS, "Ctrl+K" elsewhere. */
export function shortcutLabel(shortcut: string): string {
  const mac = isMac();
  return shortcut
    .split("+")
    .map((p) => {
      switch (p) {
        case "mod":
          return mac ? "⌘" : "Ctrl";
        case "shift":
          return mac ? "⇧" : "Shift";
        case "alt":
          return mac ? "⌥" : "Alt";
        case "Escape":
          return "esc";
        case "Enter":
          return "⏎";
        default:
          return p.length === 1 ? p.toUpperCase() : p;
      }
    })
    .join(mac ? "" : "+");
}

export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}
