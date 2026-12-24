import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { relationService } from '../../services/api';
import type { Cluster, Clusters, NetworkParty } from '../../types/generated';
import { useLastDefined } from '../../lib/useLastDefined';
import { Button, EmptyState, Network, Skeleton } from '../../ui';
import { Share } from '../../ui/icons';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import type { Catalogue } from '../parties/catalogue';
import { LoadFailed } from '../parties/LoadFailed';
import { useLoaded } from '../parties/useLoaded';
import { EVERYBODY, type UseAddress } from './address';
import { linesOf, useLegend } from './AroundView';
import { LeftOut } from './BetweenView';
import { EvidencePanel, Part } from './EvidencePanel';
import { Split } from './Split';
import { useWords, type Words } from './words';
import styles from './Relations.module.css';

/** Everybody in the archive: groups that belong together, or the people themselves while they are few. */
export function OverviewView({ catalogue, address }: { catalogue: Catalogue; address: UseAddress }) {
  const { t } = useTranslation();
  const words = useWords(catalogue);
  const { within, all, suggested, pick, with: other } = address.address;
  const { data, failed, reload } = useLoaded(`${within} ${all} ${suggested}`, () =>
    relationService.clusters({ within: within ?? undefined, include: all ? EVERYBODY : undefined, suggested }),
  );
  const shown = useLastDefined(data);
  if (!shown) return failed ? <LoadFailed onRetry={reload} /> : <Skeleton lines={8} label={t('shell.loading', 'Loading')} />;

  const party = new Map(shown.nodes.map((n) => [n.id, n]));
  const picked = pick ? party.get(pick) : undefined;
  const pair = picked && other ? party.get(other) : undefined;
  const change = address.change;
  const isEmpty = shown.nodes.length === 0 && shown.clusters.length === 0;
  const around = (id: string) => address.go({ view: 'around', who: id, within: null, all: false });
  const aside =
    picked && pair ? (
      <EvidencePanel key={`${pair.id} ${picked.id}`} a={pair.id} b={picked.id} catalogue={catalogue} words={words} onCenter={() => around(picked.id)} onBack={() => change({ with: null })} />
    ) : picked ? (
      <Links of={picked} shown={shown} words={words} onOther={(id) => change({ with: id })} onCenter={() => around(picked.id)} />
    ) : (
      <Summary shown={shown} isOpen={within !== null} />
    );

  return (
    <Split aside={aside} title={picked?.name ?? ''} isPicked={!!picked} onClose={() => change({ pick: null, with: null })}>
      {within ? (
        <span>
          <Button size="sm" variant="ghost" onPress={() => address.go({ within: null })}>
            {t('relations.allGroups', 'All groups')}
          </Button>
        </span>
      ) : null}
      {isEmpty ? (
        <EmptyState
          icon={<Share fontSize="inherit" />}
          title={t('relations.none', 'No links yet')}
          description={t('relations.noneHint', 'Links appear once a relation is recorded, or two names are in the same documents more than once.')}
          action={<Link to="/people">{t('relations.toPeople', 'Go to people')}</Link>}
        />
      ) : shown.clusters.length > 0 && !within ? (
        <Groups shown={shown} words={words} onOpen={(id) => address.go({ within: id })} />
      ) : (
        <People shown={shown} words={words} picked={picked?.id ?? null} onPick={(id) => change({ pick: id, with: null })} />
      )}
      <LeftOut of={shown.left_out} words={words} onAll={() => change({ all: true })} />
    </Split>
  );
}

/** "Trần Bích and 15 others": the one with the most links stands for the group. */
function useClusterName() {
  const { t } = useTranslation();
  return ({ top, size }: Cluster): string => {
    const name = top[0]?.name ?? '';
    return size > 1
      ? t('relations.group', { name, count: size - 1, defaultValue: '{{name}} and {{count}} others', defaultValue_one: '{{name}} and 1 other' })
      : name;
  };
}

function Groups({ shown, words, onOpen }: { shown: Clusters; words: Words; onOpen: (id: string) => void }) {
  const { t } = useTranslation();
  const faces = useFaces();
  const nameOf = useClusterName();
  const names = new Map(shown.clusters.map((c) => [c.id, c.top[0]?.name ?? '']));
  return (
    <Network
      label={t('relations.groupsLabel', 'Groups of people and organisations')}
      nodes={shown.clusters.map((c) => {
        const name = nameOf(c);
        const line = t('relations.documents', { count: c.documents, defaultValue: '{{count}} documents', defaultValue_one: '1 document' });
        const members = t('relations.members', { count: c.size, defaultValue: '{{count}} names', defaultValue_one: '1 name' });
        const near = shown.links.flatMap((l) => names.get(l.a === c.id ? l.b : l.b === c.id ? l.a : '') ?? []);
        const also = near.length ? t('relations.alsoWith', { names: words.list(near), defaultValue: 'also linked with {{names}}' }) : null;
        const [first] = c.top;
        return {
          id: c.id,
          name: first?.name ?? '',
          line: `${members}, ${line}`,
          label: [name, line, also].filter(Boolean).join(', '),
          mark: first ? <FaceAvatar name={first.name} kind={first.kind} faceId={faces.get(first.id)} /> : undefined,
        };
      })}
      lines={shown.links.map((l) => ({ a: l.a, b: l.b, look: 'together', weight: l.links >= 5 ? 3 : l.links >= 2 ? 2 : 1 }))}
      onSelect={(id) => id && onOpen(id)}
      legend={{ together: t('relations.legend.groups', 'Members linked with each other') }}
    />
  );
}

interface PeopleProps {
  shown: Clusters;
  words: Words;
  picked: string | null;
  onPick: (id: string | null) => void;
}

function People({ shown: { nodes, node_links }, words, picked, onPick }: PeopleProps) {
  const { t } = useTranslation();
  const faces = useFaces();
  const legend = useLegend();
  const names = new Map(nodes.map((n) => [n.id, n.name]));
  return (
    <Network
      label={t('relations.everybody', 'People and organisations')}
      nodes={nodes.map((n) => {
        const near = node_links.flatMap((l) => names.get(l.a === n.id ? l.b : l.b === n.id ? l.a : '') ?? []);
        return {
          id: n.id,
          name: n.name,
          label: words.card({ party: n, relations: [], shared: NOTHING }, near),
          mark: <FaceAvatar name={n.name} kind={n.kind} faceId={faces.get(n.id)} />,
          isTentative: n.tentative,
        };
      })}
      lines={linesOf(node_links)}
      selectedId={picked}
      onSelect={onPick}
      legend={legend}
    />
  );
}

const NOTHING = { papers: 0, photo_sessions: 0, last: null, strength: 0, recent: 0, sure: false };

interface LinksProps {
  of: NetworkParty;
  shown: Clusters;
  words: Words;
  onOther: (id: string) => void;
  onCenter: () => void;
}

/** Whom one of them is linked with. */
function Links({ of, shown, words, onOther, onCenter }: LinksProps) {
  const { t } = useTranslation();
  const legend = useLegend();
  const party = new Map(shown.nodes.map((n) => [n.id, n]));
  const others = shown.node_links.flatMap((l) => {
    const other = party.get(l.a === of.id ? l.b : l.b === of.id ? l.a : '');
    return other ? [{ other, line: l.b === other.id ? words.full(l, other) : (words.shared(l.shared) ?? legend[l.kind]) }] : [];
  });
  return (
    <div className={styles.panel}>
      <div className={styles.panelHead}>
        <h2 className={styles.panelTitle}>{of.name}</h2>
        <div className={styles.actions}>
          <Button size="sm" onPress={onCenter}>
            {t('relations.center', 'Put in the middle')}
          </Button>
        </div>
      </div>
      {others.length ? (
        <Part title={t('relations.linkedWith', 'Linked with')}>
          <ul className={styles.others}>
            {others.map(({ other, line }) => (
              <li key={other.id}>
                <Button variant="ghost" className={styles.other} onPress={() => onOther(other.id)}>
                  <span className={styles.otherName}>{other.name}</span>
                  <span className={styles.hint}>{line}</span>
                </Button>
              </li>
            ))}
          </ul>
        </Part>
      ) : null}
    </div>
  );
}

function Summary({ shown, isOpen }: { shown: Clusters; isOpen: boolean }) {
  const { t } = useTranslation();
  const isGrouped = shown.clusters.length > 0 && !isOpen;
  return (
    <div className={styles.panelHead}>
      <h2 className={styles.panelTitle}>{isOpen ? t('relations.oneGroup', 'One group') : t('relations.overview', 'Everybody')}</h2>
      <p className={styles.summary}>
        {isGrouped
          ? t('relations.groupsHint', 'People and organisations that have more to do with each other than with the rest. Pick a group to see who is in it.')
          : t('relations.everybodyHint', 'Pick somebody to see whom they are linked with, and why.')}
      </p>
      {shown.hidden > 0 ? (
        <p className={styles.hint}>{t('relations.hidden', { count: shown.hidden, defaultValue: '{{count}} more are not shown', defaultValue_one: '1 more is not shown' })}</p>
      ) : null}
      {isGrouped && shown.small_clusters > 0 ? (
        <p className={styles.hint}>
          {t('relations.smallGroups', { count: shown.small_clusters, size: shown.small_size, defaultValue: '{{count}} small groups with {{size}} records are not shown', defaultValue_one: '1 small group with {{size}} records is not shown' })}
        </p>
      ) : null}
      {!isOpen && shown.alone > 0 ? (
        <p className={styles.hint}>
          {t('relations.alone', { count: shown.alone, defaultValue: '{{count}} records are not linked with anybody yet', defaultValue_one: '1 record is not linked with anybody yet' })}
        </p>
      ) : null}
    </div>
  );
}
