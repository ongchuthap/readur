import { useCallback, useMemo } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import type { LinkGroup } from '../../types/generated';

export const RELATIONS_PATH = '/relations';

export const VIEWS = ['overview', 'around', 'family', 'between'] as const;
export type View = (typeof VIEWS)[number];
export const GROUPS: readonly LinkGroup[] = ['family', 'work', 'other', 'papers'];

/** What the page shows, as its URL says it. */
export interface Address {
  view: View;
  /** The one in the middle, and the first of two. */
  who: string | null;
  /** The second of two. */
  to: string | null;
  /** The document in the middle. */
  paper: string | null;
  /** The group of the overview that is open, by any record in it. */
  within: string | null;
  /** Also through those who link everybody with everybody: the user, the bank, the ward office. */
  all: boolean;
  /** Kinds of relations to show; none means all. */
  only: readonly LinkGroup[];
  year: number | null;
  /** Whether what nobody confirmed is shown. */
  suggested: boolean;
  /** As a picture or a list; null leaves it to the page. */
  as: 'diagram' | 'list' | null;
  /** Whose link is looked into. */
  pick: string | null;
  /** With whom, when not with the one in the middle. */
  with: string | null;
}

const NONE: Address = {
  view: 'overview',
  who: null,
  to: null,
  paper: null,
  within: null,
  all: false,
  only: [],
  year: null,
  suggested: true,
  as: null,
  pick: null,
  with: null,
};

const one = <T extends string>(value: string | null, of: readonly T[]): T | null => of.find((v) => v === value) ?? null;

export function readAddress(search: string): Address {
  const params = new URLSearchParams(search);
  const who = params.get('around');
  const paper = params.get('paper');
  const year = Number(params.get('at'));
  return {
    view: one(params.get('view'), VIEWS) ?? (who || paper ? 'around' : 'overview'),
    who,
    to: params.get('to'),
    paper,
    within: params.get('within'),
    all: params.get('all') === '1',
    only: (params.get('only') ?? '').split(',').flatMap((g) => one(g, GROUPS) ?? []),
    year: Number.isInteger(year) && year > 0 ? year : null,
    suggested: params.get('suggested') !== '0',
    as: one(params.get('as'), ['diagram', 'list'] as const),
    pick: params.get('pick'),
    with: params.get('with'),
  };
}

/** The parameters of an address; `rest` keeps those of others, such as an open drawer. */
export function writeAddress(address: Address, rest = ''): string {
  const params = new URLSearchParams(rest);
  const set = (key: string, value: string | null) => (value ? params.set(key, value) : params.delete(key));
  const implied: View = address.who || address.paper ? 'around' : 'overview';
  set('view', address.view === implied ? null : address.view);
  set('around', address.who);
  set('to', address.to);
  set('paper', address.paper);
  set('within', address.within);
  set('all', address.all ? '1' : null);
  set('only', address.only.join(','));
  set('at', address.year ? String(address.year) : null);
  set('suggested', address.suggested ? null : '0');
  set('as', address.as);
  set('pick', address.pick);
  set('with', address.with);
  const text = params.toString();
  return text ? `?${text}` : '';
}

/** What `include` takes for it. */
export const EVERYBODY = 'myself,everywhere';

/** A link to the diagram around a record, or around a document. */
export const aroundHref = (of: { party: string } | { document: string }): string =>
  RELATIONS_PATH + writeAddress({ ...NONE, view: 'around', ...('party' in of ? { who: of.party } : { paper: of.document }) });

export interface UseAddress {
  address: Address;
  /** Another subject or view: one step in the history, with nothing picked. */
  go: (to: Partial<Address>) => void;
  /** Another look at the same: no step in the history. */
  change: (to: Partial<Address>) => void;
}

export function useAddress(): UseAddress {
  const location = useLocation();
  const navigate = useNavigate();
  const address = useMemo(() => readAddress(location.search), [location.search]);
  const move = useCallback(
    (to: Partial<Address>, replace: boolean) =>
      navigate({ search: writeAddress({ ...readAddress(location.search), ...to }, location.search) }, { replace, state: replace ? location.state : null }),
    [navigate, location.search, location.state],
  );
  const go = useCallback((to: Partial<Address>) => move({ pick: null, with: null, ...to }, false), [move]);
  const change = useCallback((to: Partial<Address>) => move(to, true), [move]);
  return { address, go, change };
}
