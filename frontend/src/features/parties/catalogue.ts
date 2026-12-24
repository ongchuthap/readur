import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { Field, PartyCatalogue, PartyKind } from '../../types/generated';
import { once } from './once';

/** The field named by the fact's own label. */
export const CUSTOM_FIELD = 'record.custom';

const catalogue = once(() => partyService.catalogue());

/** For tests. */
export const forgetCatalogue = catalogue.forget;

export interface Catalogue extends PartyCatalogue {
  /** A label in the interface language: Vietnamese, or English for every other one. */
  say: (label: { vi: string; en: string }) => string;
  find: (kind: PartyKind, key: string) => Field | undefined;
  fieldName: (kind: PartyKind, key: string, custom?: string | null) => string;
  roleName: (key: string) => string;
}

/** Every field and role there is, with its name. Null until loaded. */
export function useCatalogue(): Catalogue | null {
  const { i18n } = useTranslation();
  const data = catalogue.use();
  const vietnamese = (i18n.language ?? '').startsWith('vi');
  return useMemo(() => {
    if (!data) return null;
    const say = (label: { vi: string; en: string }) => (vietnamese ? label.vi : label.en);
    const find = (kind: PartyKind, key: string) => data.fields.find((f) => f.kind === kind && f.key === key);
    const named = (label: { vi: string; en: string } | undefined, key: string) => (label ? say(label) : key);
    return {
      ...data,
      say,
      find,
      fieldName: (kind, key, custom) => (key === CUSTOM_FIELD && custom ? custom : named(find(kind, key), key)),
      roleName: (key) => named(data.roles.find((r) => r.key === key), key),
    };
  }, [data, vietnamese]);
}
