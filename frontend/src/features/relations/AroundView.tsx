import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { relationService } from '../../services/api';
import type { Around, LinkGroup, LinkKind, NetworkLink, NetworkParty } from '../../types/generated';
import { useLastDefined } from '../../lib/useLastDefined';
import { useIsNarrow } from '../../ui/shared/useMediaQuery';
import { Button, EmptyState, Network, NodeCard, Skeleton, type NetworkLine } from '../../ui';
import { Share } from '../../ui/icons';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import type { Catalogue } from '../parties/catalogue';
import { LoadFailed } from '../parties/LoadFailed';
import { usePartyLink } from '../parties/party';
import { useLoaded } from '../parties/useLoaded';
import { GROUPS, type UseAddress } from './address';
import { Filters } from './Filters';
import { Split } from './Split';
import { EvidencePanel, Part, Unconfirmed } from './EvidencePanel';
import { useWords, weightOf, type Words } from './words';
import styles from './Relations.module.css';

/** How many cards at first, how many more at a time, and the most a picture can hold. */
const FIRST = { wide: 24, narrow: 12 };
const STEP = 8;
const MOST = 40;
/** Fewer than this say as much in a list. */
const WORTH_DRAWING = 4;

interface Asked {
  /** Whom these belong to; another one starts anew. */
  for: string;
  limit: number;
  once: boolean;
  reveal: boolean;
}

/** Everybody who has to do with one person or organisation. */
export function AroundView({ id, catalogue, address: { address, go, change } }: { id: string; catalogue: Catalogue; address: UseAddress }) {
  const { t } = useTranslation();
  const words = useWords(catalogue);
  const legend = useLegend();
  const isNarrow = useIsNarrow();
  const fresh: Asked = { for: id, limit: isNarrow ? FIRST.narrow : FIRST.wide, once: false, reveal: false };
  const [kept, setAsked] = useState<Asked>(fresh);
  const asked = kept.for === id ? kept : fresh;
  const ask = (more: Partial<Asked>) => setAsked({ ...asked, ...more });

  const { only, year, suggested } = address;
  const { data, failed, reload } = useLoaded(JSON.stringify([id, asked, only, year, suggested]), () =>
    relationService.around(id, {
      limit: asked.limit,
      types: only.length ? only : undefined,
      at: year ?? undefined,
      suggested,
      once: asked.once || undefined,
      reveal: asked.reveal || undefined,
    }),
  );
  // What was there stays until the next is, so that cards can move to their new places.
  const shown = useLastDefined(data);
  if (!shown) return failed ? <LoadFailed onRetry={reload} /> : <Skeleton lines={8} label={t('shell.loading', 'Loading')} />;

  const { nodes, links, center } = shown;
  const as = address.as ?? (isNarrow || nodes.length < WORTH_DRAWING ? 'list' : 'diagram');
  const picked = nodes.find((n) => n.party.id === address.pick);
  const pick = (next: string | null) => change({ pick: next, with: null });
  const isFiltered = only.length > 0 || year !== null || !suggested;

  const summary = <Summary around={shown} words={words} />;
  return (
    <>
      <Filters address={address} change={change} around={shown} as={as} />
      <Split
        aside={
          picked ? (
            <EvidencePanel
              key={picked.party.id}
              a={address.with ?? center.id}
              b={picked.party.id}
              catalogue={catalogue}
              words={words}
              others={address.with ? [] : neighboursIn(shown, picked.party.id, words, legend)}
              onOther={(other) => change({ with: other })}
              onBack={address.with ? () => change({ with: null }) : undefined}
              onCenter={() => go({ view: 'around', who: picked.party.id })}
            />
          ) : (
            summary
          )
        }
        title={picked?.party.name ?? ''}
        isPicked={!!picked}
        onClose={() => pick(null)}
      >
        {isNarrow ? summary : null}
        {nodes.length === 0 ? (
          <Nobody center={center} isFiltered={isFiltered} onClear={() => change({ only: [], year: null, suggested: true })} />
        ) : as === 'diagram' ? (
          <Diagram around={shown} words={words} picked={picked?.party.id ?? null} onPick={pick} />
        ) : (
          <Lists around={shown} words={words} picked={picked?.party.id ?? null} onPick={pick} />
        )}
        <NotShown around={shown} limit={asked.limit} ask={ask} once={asked.once} />
      </Split>
    </>
  );
}

/** Whom one of them is linked with, besides the one in the middle. */
function neighboursIn({ nodes, links }: Around, id: string, words: Words, legend: Record<LinkKind, string>) {
  const party = new Map(nodes.map((n) => [n.party.id, n.party]));
  return links.flatMap((link) => {
    const other = party.get(link.a === id ? link.b : link.b === id ? link.a : '');
    if (!other) return [];
    // The relations of a link say what `b` is to `a`, not the other way round.
    const line = link.b === other.id ? words.full(link, other) : (words.shared(link.shared) ?? legend[link.kind]);
    return [{ party: other, line }];
  });
}

export const linesOf = (links: readonly Pick<NetworkLink, 'a' | 'b' | 'kind' | 'shared'>[]): NetworkLine[] =>
  links.map((l) => ({ a: l.a, b: l.b, look: l.kind, weight: weightOf(l.shared) }));

export function useLegend() {
  const { t } = useTranslation();
  return {
    stated: t('relations.legend.stated', 'On record'),
    proposed: t('relations.legend.proposed', 'Suggested, not confirmed'),
    together: t('relations.legend.together', 'In the same documents'),
    ended: t('relations.legend.ended', 'No longer married'),
    child: t('relations.legend.child', 'Parents and child'),
  };
}

interface PictureProps {
  around: Around;
  words: Words;
  picked: string | null;
  onPick: (id: string | null) => void;
}

function Diagram({ around: { center, nodes, links }, words, picked, onPick }: PictureProps) {
  const { t } = useTranslation();
  const faces = useFaces();
  const legend = useLegend();
  const names = new Map(nodes.map((n) => [n.party.id, n.party.name]));
  const linkedWith = (id: string) => links.flatMap((l) => names.get(l.a === id ? l.b : l.b === id ? l.a : '') ?? []);
  const mark = (party: { id: string; name: string; kind: 'person' | 'organization' }) => (
    <FaceAvatar name={party.name} kind={party.kind} faceId={faces.get(party.id)} />
  );
  return (
    <Network
      label={t('relations.aroundName', { name: center.name, defaultValue: 'Around {{name}}' })}
      middle={{ id: center.id, name: center.name, mark: mark(center) }}
      nodes={nodes.map((n) => ({
        id: n.party.id,
        name: n.party.name,
        line: words.short(n, n.party),
        label: words.card(n, linkedWith(n.party.id)),
        mark: mark(n.party),
        isTentative: n.party.tentative,
      }))}
      lines={[...linesOf(nodes.map((n) => ({ ...n, a: center.id, b: n.party.id }))), ...linesOf(links)]}
      selectedId={picked}
      onSelect={onPick}
      legend={legend}
    />
  );
}

export function useGroupNames(): Record<LinkGroup, string> {
  const { t } = useTranslation();
  return {
    family: t('relations.groups.family', 'Family'),
    work: t('relations.groups.work', 'Work'),
    other: t('relations.groups.other', 'Others on record'),
    papers: t('relations.groups.papers', 'In the same documents'),
  };
}

function Lists({ around: { nodes }, words, picked, onPick }: PictureProps) {
  const faces = useFaces();
  const groups = useGroupNames();
  return (
    <div className={styles.lists}>
      {GROUPS.map((group) => {
        const members = nodes.filter((n) => n.group === group);
        return members.length ? (
          <Part key={group} title={groups[group]}>
            <ul className={styles.grid}>
              {members.map((n) => (
                <li key={n.party.id}>
                  <NodeCard
                    mark={<FaceAvatar name={n.party.name} kind={n.party.kind} faceId={faces.get(n.party.id)} />}
                    name={n.party.name}
                    line={words.full(n, n.party)}
                    isTentative={n.party.tentative}
                    isSelected={n.party.id === picked}
                    onPress={() => onPick(n.party.id === picked ? null : n.party.id)}
                  />
                </li>
              ))}
            </ul>
          </Part>
        ) : null;
      })}
    </div>
  );
}

/** How many there are and through what, in a sentence or two. */
function Summary({ around: { center, nodes, total }, words }: { around: Around; words: Words }) {
  const { t } = useTranslation();
  const link = usePartyLink();
  const count = total.family + total.work + total.other + total.papers;
  const parts = [
    total.family ? t('relations.sum.family', { count: total.family, defaultValue: '{{count}} in the family', defaultValue_one: '1 in the family' }) : null,
    total.work ? t('relations.sum.work', { count: total.work, defaultValue: '{{count}} through work', defaultValue_one: '1 through work' }) : null,
    total.other ? t('relations.sum.other', { count: total.other, defaultValue: '{{count}} others on record', defaultValue_one: '1 other on record' }) : null,
    total.papers ? t('relations.sum.papers', { count: total.papers, defaultValue: '{{count}} through documents', defaultValue_one: '1 through documents' }) : null,
  ].filter((part) => part !== null);
  const most = nodes.reduce((best, n) => (n.shared.papers > (best?.shared.papers ?? 1) ? n : best), undefined as (typeof nodes)[number] | undefined);
  return (
    <div className={styles.panel}>
      <div className={styles.panelHead}>
        <h2 className={styles.panelTitle}>{center.name}</h2>
        {count > 0 ? (
          <p className={styles.summary}>
            {t('relations.summary', {
              count,
              parts: words.list(parts),
              defaultValue: 'Linked with {{count}} people and organisations: {{parts}}.',
              defaultValue_one: 'Linked with 1 person or organisation: {{parts}}.',
            })}
            {most
              ? ` ${t('relations.most', { name: most.party.name, count: most.shared.papers, defaultValue: 'Most documents are with {{name}}, {{count}}.' })}`
              : ''}
          </p>
        ) : null}
        {center.tentative ? (
          <Unconfirmed party={center} />
        ) : (
          <Link className={styles.link} {...link(center.id)}>
            {t('relations.openRecord', 'Open record')}
          </Link>
        )}
      </div>
    </div>
  );
}

function Nobody({ center, isFiltered, onClear }: { center: NetworkParty; isFiltered: boolean; onClear: () => void }) {
  const { t } = useTranslation();
  const link = usePartyLink();
  return isFiltered ? (
    <EmptyState
      icon={<Share fontSize="inherit" />}
      title={t('relations.noneFiltered', 'Nobody fits these filters')}
      action={<Button onPress={onClear}>{t('relations.clear', 'Show everybody')}</Button>}
    />
  ) : (
    <EmptyState
      icon={<Share fontSize="inherit" />}
      title={t('relations.none', 'No links yet')}
      description={t('relations.noneHint', 'Links appear once a relation is recorded, or two names are in the same documents more than once.')}
      action={
        center.tentative ? undefined : (
          <Link className={styles.link} {...link(center.id)}>
            {t('relations.openRecord', 'Open record')}
          </Link>
        )
      }
    />
  );
}

interface NotShownProps {
  around: Around;
  limit: number;
  once: boolean;
  ask: (more: Partial<Asked>) => void;
}

/** What is left out of the picture, with a way to it. */
function NotShown({ around: { hidden, once: justOnce, secret }, limit, once, ask }: NotShownProps) {
  const { t } = useTranslation();
  const left = hidden.person + hidden.organization;
  const canGrow = limit < MOST;
  if (left === 0 && (once || justOnce === 0) && secret === 0) return null;
  return (
    <div className={styles.notShown}>
      {left > 0 ? (
        <p className={styles.hint}>
          {t('relations.hidden', { count: left, defaultValue: '{{count}} more are not shown', defaultValue_one: '1 more is not shown' })}{' '}
          {canGrow ? (
            <Button size="sm" variant="ghost" onPress={() => ask({ limit: Math.min(MOST, limit + STEP) })}>
              {t('parties.showMore', 'Show more')}
            </Button>
          ) : (
            t('relations.narrowDown', 'Choose a kind, or put somebody else in the middle, to see them.')
          )}
        </p>
      ) : null}
      {!once && justOnce > 0 ? (
        <p className={styles.hint}>
          {t('relations.once', {
            count: justOnce,
            defaultValue: '{{count}} are in just one document with them',
            defaultValue_one: '1 is in just one document with them',
          })}{' '}
          <Button size="sm" variant="ghost" onPress={() => ask({ once: true })}>
            {t('relations.reveal', 'Show')}
          </Button>
        </p>
      ) : null}
      {secret > 0 ? (
        <p className={styles.hint}>
          {t('relations.secret', { count: secret, defaultValue: '{{count}} private relations are not shown', defaultValue_one: '1 private relation is not shown' })}{' '}
          <Button size="sm" variant="ghost" onPress={() => ask({ reveal: true })}>
            {t('relations.reveal', 'Show')}
          </Button>
        </p>
      ) : null}
    </div>
  );
}
