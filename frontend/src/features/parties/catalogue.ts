import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { Field, PartyCatalogue, PartyKind } from '../../types/generated';

/** The field named by the fact's own label. */
export const CUSTOM_FIELD = 'record.custom';

let pending: Promise<PartyCatalogue> | null = null;

/** Loaded once per visit; a failure is tried again by the next caller. */
function loadCatalogue(): Promise<PartyCatalogue> {
  pending ??= partyService
    .catalogue()
    .then((res) => res.data)
    .catch((err) => {
      pending = null;
      throw err;
    });
  return pending;
}

/** For tests. */
export function forgetCatalogue(): void {
  pending = null;
}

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
  const [data, setData] = useState<PartyCatalogue | null>(null);
  useEffect(() => {
    let live = true;
    loadCatalogue()
      .then((loaded) => live && setData(loaded))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, []);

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
