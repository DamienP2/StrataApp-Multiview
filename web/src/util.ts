/** Le fuseau du serveur (celui de la page quand il n'est pas connu). */
let zone: string | undefined;

export function setZone(tz: string | null) {
  try {
    new Intl.DateTimeFormat('fr-FR', { timeZone: tz ?? undefined });
    zone = tz ?? undefined;
  } catch {
    zone = undefined;
  }
}

/** « lun. 28 déc. » */
export const day = (ms: number) => new Date(ms).toLocaleDateString('fr-FR', { timeZone: zone, weekday: 'short', day: 'numeric', month: 'short' });
export const hms = (ms: number) => new Date(ms).toLocaleTimeString('fr-FR', { timeZone: zone });

/** « 0:14 », « 1:02:34 ». */
export function span(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, '0');
  return s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
}

/** « 20:45 », « 20:45:00 » (une heure) ; « 26:00 », « 1:26:00 » (une durée) en secondes. */
export function seconds(t: string, hours: boolean): number | null {
  const l = t.trim().split(':').map((p) => (/^\d{1,2}$/.test(p.trim()) ? Number(p) : NaN));
  if (l.length > 3 || l.some(Number.isNaN) || l.slice(1).some((v) => v > 59)) return null;
  const v = l.length === 3 ? l[0] * 3600 + l[1] * 60 + l[2] : (l[0] * 60 + (l[1] ?? 0)) * (hours ? 60 : 1);
  return v < 86400 ? v : null;
}
