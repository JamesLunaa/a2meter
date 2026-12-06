const intl = new Intl.NumberFormat("en-US");

/** 1234567 → "1,234,567" */
export const num = (n: number) => intl.format(Math.round(n));

/** 1234567 → "1.23M", 12345 → "12.3k" */
export function short(n: number): string {
  const a = Math.abs(n);
  if (a >= 1e9) return `${(n / 1e9).toFixed(2)}B`;
  if (a >= 1e6) return `${(n / 1e6).toFixed(2)}M`;
  if (a >= 1e4) return `${(n / 1e3).toFixed(1)}k`;
  return num(n);
}

/** 0.256 → "26%" */
export const pct = (x: number) => `${Math.round(x * 100)}%`;

/** 75 → "1:15" */
export function dur(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  const m = Math.floor(s / 60);
  return `${m}:${String(s % 60).padStart(2, "0")}`;
}

/** Local wall-clock time of a unix-ms timestamp. */
export const clock = (ms: number) =>
  new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });

/** Local date and time of a unix-ms timestamp, e.g. "Dec 6, 20:41". */
export const when = (ms: number) =>
  new Date(ms).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
