import { useMemo, type ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { relationService } from '../../services/api';
import type { NetworkParty } from '../../types/generated';
import { partyHref } from './party';
import { useLoaded } from './useLoaded';
import styles from './WikiText.module.css';

export interface KnownNames {
  parties: NetworkParty[];
  /** Where they stand in the text; `name` is an index into `parties`. */
  spans: { start: number; end: number; name: number }[];
}

/** The names in a document's text that have a record. */
export function useNamesInText(documentId: string | null): KnownNames {
  const { data } = useLoaded(documentId, () => relationService.namesIn(documentId as string));
  return useMemo(() => {
    const known = (data?.names ?? []).flatMap((n) => (n.party ? [{ party: n.party, spans: n.spans }] : []));
    return { parties: known.map((n) => n.party), spans: known.flatMap((n, name) => n.spans.map((s) => ({ ...s, name }))) };
  }, [data]);
}

/** A name inside a document's text, leading to its record. */
export function NameLink({ party, children }: { party: NetworkParty; children: ReactNode }) {
  return (
    <Link to={partyHref(party)} className={styles.link}>
      {children}
    </Link>
  );
}
