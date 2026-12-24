/** What a rule's name may contain; `services::rules` on the server knows the same ones. */
export const VARIABLES = [
  { id: 'date', key: 'library.filters.dated', fallback: 'Document date' },
  { id: 'type', key: 'knowledge.type', fallback: 'Type' },
  { id: 'number', key: 'knowledge.number', fallback: 'Number' },
  { id: 'issuer', key: 'library.filters.issuer', fallback: 'Issued by' },
  { id: 'subject', key: 'rules.variables.subject', fallback: 'Subject' },
  { id: 'signer', key: 'knowledge.signer', fallback: 'Signed by' },
  { id: 'due', key: 'knowledge.due', fallback: 'Due' },
  { id: 'year', key: 'rules.variables.year', fallback: 'Year' },
  { id: 'month', key: 'rules.variables.month', fallback: 'Month' },
  { id: 'name', key: 'knowledge.sourceName', fallback: 'Original file name' },
] as const;

const KNOWN: readonly string[] = VARIABLES.map((v) => v.id);

export type TemplateProblem = { kind: 'unknown'; variable: string } | { kind: 'open' } | { kind: 'fixed' };

/** Why the server would refuse a name template; null when it would not, or when there is none. */
export function templateProblem(template: string): TemplateProblem | null {
  if (!template.trim()) return null;
  const used = [...template.matchAll(/\{([^}]*)\}/g)].map((m) => (m[1] ?? '').trim());
  if (template.replace(/\{[^}]*\}/g, '').includes('{')) return { kind: 'open' };
  const unknown = used.find((v) => !KNOWN.includes(v));
  if (unknown !== undefined) return { kind: 'unknown', variable: unknown };
  return used.length === 0 ? { kind: 'fixed' } : null;
}

/** `template` with a variable at its end, a space before it when one is missing. */
export function withVariable(template: string, id: string): string {
  const gap = template === '' || /[\s([\-_]$/.test(template) ? '' : ' ';
  return `${template}${gap}{${id}}`;
}
