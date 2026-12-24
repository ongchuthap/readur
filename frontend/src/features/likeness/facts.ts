import type { DocumentBrief } from '../../services/api';
import { formatDateTime } from '../document/format';

/** What kind of paper it is, from whom and of which day, as far as known. */
export function facts(document: DocumentBrief): string {
  const { document_type, correspondent, document_date } = document;
  return [document_type, correspondent, document_date].filter(Boolean).join(', ');
}

export const addedAt = (document: DocumentBrief, language: string) => formatDateTime(document.created_at, language);
