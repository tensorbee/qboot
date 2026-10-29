// Display formatting for snapshot values.

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** `2026-10-25T16:40:00Z` → `Oct 25 16:40` (UTC, as written in state files). */
export function shortTime(rfc3339: string): string {
  const m = /^\d{4}-(\d{2})-(\d{2})T(\d{2}:\d{2})/.exec(rfc3339);
  if (!m) return rfc3339;
  return `${MONTHS[Number(m[1]) - 1] ?? m[1]} ${m[2]} ${m[3]}`;
}

export function shortDate(rfc3339: string): string {
  return shortTime(rfc3339).slice(0, 6);
}

export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** `32768` → `32K`, `131072` → `128K`. */
export function contextShort(tokens: number): string {
  return tokens >= 1024 ? `${Math.round(tokens / 1024)}K` : String(tokens);
}

/** `640` → `640 ms`, `81200` → `81.2 s`. */
export function duration(ms: number): string {
  return ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`;
}

/** `/Users/me/.config/qboot` → `~/.config/qboot`. */
export function homePath(path: string): string {
  return path.replace(/^\/(Users|home)\/[^/]+(?=\/|$)/, "~");
}

/** `http://127.0.0.1:11434/v1` → `127.0.0.1:11434`. */
export function hostOf(url: string): string {
  return url.replace(/^https?:\/\//, "").replace(/\/v1\/?$/, "");
}
