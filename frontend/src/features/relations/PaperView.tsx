import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { relationService } from '../../services/api';
import type { DocumentAround } from '../../types/generated';
import { EmptyState, KindMark, Network, Skeleton } from '../../ui';
import { Share } from '../../ui/icons';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import type { Catalogue } from '../parties/catalogue';
import { LoadFailed } from '../parties/LoadFailed';
import { useLoaded } from '../parties/useLoaded';
import type { UseAddress } from './address';
import { linesOf, useLegend } from './AroundView';
import { EvidencePanel, Part } from './EvidencePanel';
import { Split } from './Split';
import { useWords } from './words';
import styles from './Relations.module.css';

/** Who a document names, and how they know each other. */
export function PaperView({ id, catalogue, address: { address, go, change } }: { id: string; catalogue: Catalogue; address: UseAddress }) {
  const { t } = useTranslation();
  const words = useWords(catalogue);
  const legend = useLegend();
  const faces = useFaces();
  const drawer = useDocumentDrawer();
  const { data, failed, reload } = useLoaded(id, () => relationService.aroundDocument(id));
  if (!data) return failed ? <LoadFailed onRetry={reload} /> : <Skeleton lines={8} label={t('shell.loading', 'Loading')} />;

  const { document, parties, links } = data;
  const roles = (of: DocumentAround['parties'][number]) => of.roles.map(catalogue.roleName).join(', ');
  const picked = parties.find((p) => p.party.id === address.pick);
  const known = new Map(parties.map((p) => [p.party.id, p.party]));
  const linkedWith = (party: string) =>
    links.flatMap((l) => {
      const other = known.get(l.a === party ? l.b : l.b === party ? l.a : '');
      return other ? [{ party: other, line: l.b === other.id ? words.full(l, other) : (words.shared(l.shared) ?? legend[l.kind]) }] : [];
    });
  const pickedLinks = picked ? linkedWith(picked.party.id) : [];
  const first = address.with ?? pickedLinks[0]?.party.id;

  return (
    <Split
      aside={
        picked && first ? (
          <EvidencePanel
            key={`${first} ${picked.party.id}`}
            a={first}
            b={picked.party.id}
            catalogue={catalogue}
            words={words}
            others={pickedLinks.filter((l) => l.party.id !== first)}
            onOther={(other) => change({ with: other })}
            onCenter={() => go({ view: 'around', who: picked.party.id, paper: null })}
          />
        ) : (
          <div className={styles.panel}>
            <div className={styles.panelHead}>
              <h2 className={styles.panelTitle}>{picked?.party.name ?? document.name}</h2>
              {picked ? <p className={styles.summary}>{roles(picked)}</p> : null}
              <Link className={styles.link} to={drawer.href(document.id)} state={drawer.linkState}>
                {t('relations.openDocument', 'Open document')}
              </Link>
            </div>
            {!picked && data.documents.length > 0 ? (
              <Part title={t('relations.nextTo', 'Linked documents')}>
                <ul className={styles.papers}>
                  {data.documents.map((d) => (
                    <li key={d.id} className={styles.paper}>
                      <Link className={styles.link} to={drawer.href(d.id)} state={drawer.linkState}>
                        {d.name}
                      </Link>
                      <span className={styles.hint}>{[d.date ? words.day(d.date) : null, d.reason].filter(Boolean).join(', ')}</span>
                    </li>
                  ))}
                </ul>
              </Part>
            ) : null}
          </div>
        )
      }
      title={picked?.party.name ?? ''}
      isPicked={!!picked}
      onClose={() => change({ pick: null, with: null })}
    >
      {parties.length === 0 ? (
        <EmptyState icon={<Share fontSize="inherit" />} title={t('relations.nobodyNamed', 'This document names nobody yet')} />
      ) : (
        <Network
          label={t('relations.aroundName', { name: document.name, defaultValue: 'Around {{name}}' })}
          middle={{ id: document.id, name: document.name, mark: <KindMark kind="document" /> }}
          nodes={parties.map((p) => ({
            id: p.party.id,
            name: p.party.name,
            line: roles(p),
            label: [p.party.name, roles(p), linkedWith(p.party.id).map((l) => `${l.party.name}: ${l.line}`).join(', ')].filter(Boolean).join(', '),
            mark: <FaceAvatar name={p.party.name} kind={p.party.kind} faceId={faces.get(p.party.id)} />,
            isTentative: p.party.tentative,
          }))}
          lines={linesOf(links)}
          selectedId={picked?.party.id ?? null}
          onSelect={(next) => change({ pick: next, with: null })}
          legend={legend}
        />
      )}
      {data.hidden.person + data.hidden.organization > 0 ? (
        <p className={styles.hint}>
          {t('relations.hidden', { count: data.hidden.person + data.hidden.organization, defaultValue: '{{count}} more are not shown', defaultValue_one: '1 more is not shown' })}
        </p>
      ) : null}
    </Split>
  );
}
