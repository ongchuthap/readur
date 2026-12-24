import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { relationService } from '../../services/api';
import type { FamilyTree as Family, Relative } from '../../types/generated';
import { useLastDefined } from '../../lib/useLastDefined';
import { useIsNarrow } from '../../ui/shared/useMediaQuery';
import { EmptyState, FamilyTree, NodeCard, Segmented, Skeleton } from '../../ui';
import { Group, Share, ViewList } from '../../ui/icons';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import type { Catalogue } from '../parties/catalogue';
import { LoadFailed } from '../parties/LoadFailed';
import { usePartyLink, yearOf } from '../parties/party';
import { useLoaded } from '../parties/useLoaded';
import type { UseAddress } from './address';
import { useLegend } from './AroundView';
import { EvidencePanel, Part, Unconfirmed } from './EvidencePanel';
import { Split } from './Split';
import { useWords } from './words';
import styles from './Relations.module.css';

/** Years as a number to order children by; those without one come last. */
const bornIn = (person: Relative) => Number(yearOf(person.born) ?? 9999);

/** A family: grandparents above, grandchildren below. */
export function FamilyView({ id, catalogue, address: { address, go, change } }: { id: string; catalogue: Catalogue; address: UseAddress }) {
  const { t } = useTranslation();
  const words = useWords(catalogue);
  const legend = useLegend();
  const faces = useFaces();
  const isNarrow = useIsNarrow();
  const link = usePartyLink();
  const { data, failed, reload } = useLoaded(`${id} ${address.suggested}`, () => relationService.family(id, { suggested: address.suggested }));
  const family = useLastDefined(data);
  if (!family) return failed ? <LoadFailed onRetry={reload} /> : <Skeleton lines={8} label={t('shell.loading', 'Loading')} />;

  const people = family.rows.flatMap((row) => row.people);
  const byId = new Map(people.map((p) => [p.party.id, p]));
  const center = byId.get(family.center);
  if (people.length < 2) {
    return (
      <EmptyState
        icon={<Group fontSize="inherit" />}
        title={t('relations.noFamily', 'No relatives on record yet')}
        description={t('relations.noFamilyHint', 'Add a parent, a spouse or a child in the record, and the tree grows from there.')}
        action={
          center?.party.tentative ? undefined : (
            <Link className={styles.link} {...link(id)}>
              {t('relations.openRecord', 'Open record')}
            </Link>
          )
        }
      />
    );
  }

  const as = address.as ?? (isNarrow ? 'list' : 'diagram');
  const picked = address.pick && address.pick !== family.center ? byId.get(address.pick) : undefined;
  const pick = (next: string | null) => change({ pick: next, with: null });
  const mark = ({ party }: Relative) => <FaceAvatar name={party.name} kind="person" faceId={faces.get(party.id)} />;
  const life = ({ born, died }: Relative) => {
    const [from, to] = [yearOf(born), yearOf(died)];
    if (to) return `${from ?? '?'}–${to}`;
    return from ? t('parties.bornOn', { date: from, defaultValue: 'Born {{date}}' }) : '';
  };
  const line = (p: Relative) =>
    [life(p), p.more ? t('relations.moreKin', { count: p.more, defaultValue: '{{count}} more relatives', defaultValue_one: '1 more relative' }) : ''].filter(Boolean).join(', ');
  const kin = kinOf(family, (p) => byId.get(p)?.party.name ?? '', (names) => words.list(names), t);
  const node = (p: Relative) => ({
    id: p.party.id,
    name: p.party.name,
    line: line(p),
    label: [p.party.name, line(p), kin(p.party.id)].filter(Boolean).join(', '),
    mark: mark(p),
    isTentative: p.party.tentative,
    isMiddle: p.party.id === family.center,
  });
  // Men stand left, as in a family register; sisters and brothers in the order they were born.
  const rank = (person: string) => {
    const p = byId.get(person);
    return p ? bornIn(p) + (p.female === false ? 0 : 10000) : 0;
  };

  return (
    <>
      <div className={styles.bar}>
        <span />
        <Segmented
          label={t('relations.showAs', 'Show as')}
          value={as}
          onChange={(next) => change({ as: next })}
          items={[
            { id: 'diagram', label: t('relations.diagram', 'Diagram'), icon: <Share fontSize="inherit" /> },
            { id: 'list', label: t('relations.list', 'List'), icon: <ViewList fontSize="inherit" /> },
          ]}
        />
      </div>
      <Split
        aside={
          picked ? (
            <EvidencePanel
              key={picked.party.id}
              a={family.center}
              b={picked.party.id}
              catalogue={catalogue}
              words={words}
              onCenter={() => go({ view: 'family', who: picked.party.id })}
            />
          ) : (
            <div className={styles.panelHead}>
              <h2 className={styles.panelTitle}>{center?.party.name}</h2>
              <p className={styles.summary}>
                {t('relations.familySize', { count: people.length - 1, defaultValue: '{{count}} relatives in the tree.', defaultValue_one: '1 relative in the tree.' })}{' '}
                {t('relations.pickOne', 'Pick somebody to see what says so.')}
              </p>
              {center?.party.tentative ? (
                <Unconfirmed party={center.party} />
              ) : (
                <Link className={styles.link} {...link(id)}>
                  {t('relations.openRecord', 'Open record')}
                </Link>
              )}
            </div>
          )
        }
        title={picked?.party.name ?? ''}
        isPicked={!!picked}
        onClose={() => pick(null)}
      >
        {as === 'diagram' ? (
          <FamilyTree
            label={t('relations.familyOf', { name: center?.party.name, defaultValue: 'The family of {{name}}' })}
            rows={family.rows.map((row) => row.people.map(node))}
            couples={family.couples.map((c) => ({ a: c.a, b: c.b, look: c.kind === 'proposed' ? 'proposed' : c.ended ? 'ended' : 'stated' }))}
            parentages={family.parents.map((p) => ({ parents: p.parents, child: p.child, look: p.kind === 'proposed' ? 'proposed' : 'child' }))}
            rank={rank}
            selectedId={picked?.party.id ?? null}
            onSelect={(next) => pick(next === family.center ? null : next)}
            legend={{ ...legend, stated: t('relations.legend.couple', 'Couple') }}
          />
        ) : (
          <div className={styles.lists}>
            {family.rows.map((row) => (
              <Part key={row.row} title={generation(row.row, t)}>
                <ul className={styles.grid}>
                  {[...row.people]
                    .sort((a, b) => rank(a.party.id) - rank(b.party.id))
                    .map((p) => (
                      <li key={p.party.id}>
                        <NodeCard
                          mark={mark(p)}
                          name={p.party.name}
                          line={[life(p), kin(p.party.id)].filter(Boolean).join(', ')}
                          isTentative={p.party.tentative}
                          isMiddle={p.party.id === family.center}
                          isSelected={p === picked}
                          onPress={p.party.id === family.center ? undefined : () => pick(p === picked ? null : p.party.id)}
                        />
                      </li>
                    ))}
                </ul>
              </Part>
            ))}
          </div>
        )}
      </Split>
    </>
  );
}

type Translate = ReturnType<typeof useTranslation>['t'];

function generation(row: number, t: Translate): string {
  if (row === 0) return t('relations.generations.same', 'Own generation');
  if (row === -1) return t('relations.generations.parents', 'Parents');
  if (row === 1) return t('relations.generations.children', 'Children');
  if (row === -2) return t('relations.generations.grandparents', 'Grandparents');
  if (row === 2) return t('relations.generations.grandchildren', 'Grandchildren');
  return row < 0 ? t('relations.generations.before', 'Great-grandparents') : t('relations.generations.after', 'Great-grandchildren');
}

/** Whose child and spouse somebody is, in words. */
function kinOf(family: Family, name: (id: string) => string, list: (names: string[]) => string, t: Translate) {
  return (id: string): string => {
    const parents = family.parents.find((p) => p.child === id)?.parents ?? [];
    const spouses = family.couples.flatMap((c) => (c.a === id ? [c.b] : c.b === id ? [c.a] : []));
    return [
      parents.length ? t('relations.childOf', { names: list(parents.map(name)), defaultValue: 'child of {{names}}' }) : '',
      spouses.length ? t('relations.marriedTo', { names: list(spouses.map(name)), defaultValue: 'with {{names}}' }) : '',
    ]
      .filter(Boolean)
      .join(', ');
  };
}
