/** Locale-aware formatting helpers for Home. */

export function formatCount(n?: number | null, locale?: string): string {
  return new Intl.NumberFormat(locale).format(n ?? 0);
}
