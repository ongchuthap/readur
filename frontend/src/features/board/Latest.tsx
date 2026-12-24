import { useEffect, useMemo } from 'react';
import { Link } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { ButtonLink, EmptyState, Skeleton } from '../../ui';
import { Upload } from '../../ui/icons';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { DocumentTile, tileRatio } from '../document/DocumentTile';
import { fetchRecent, POLL_MS } from './data';
import { formatCount } from './format';
import { clearBulkArrivals, syncDocuments, useBulkArrivals } from './litFeeders';
import { acknowledge, useAcknowledgeOnLeave, useLitCount } from './litStore';
import { RegionError } from './Region';
import { useShelf } from './shelf';
import type { BoardDocument } from './types';
import { useResource } from './useResource';
import styles from './Home.module.css';

const DAY_MS = 24 * 3600 * 1000;
function LatestTile({ doc }: { doc: BoardDocument }) {
  const drawer = useDocumentDrawer();
  return (
    <DocumentTile
      doc={doc}
      layout="shelf"
      href={drawer.href(doc.id)}
      routerOptions={{ state: drawer.linkState }}
      onOpen={() => acknowledge('document', doc.id)}
    />
  );
}

/** Many documents at once: one line instead of a dot on each. */
function BulkNotice({ count }: { count: number }) {
  const { t, i18n } = useTranslation();
  if (count === 0) return null;
  return (
    <p className={styles.bulk} role="status">
      {t('home.recent.bulk', '{{formatted}} new documents came in at once.', { count, formatted: formatCount(count, i18n.language) })}{' '}
      <Link className={styles.link} to="/documents?sort=created_at&order=desc" onClick={clearBulkArrivals}>
        {t('home.recent.bulkOpen', 'See them all, newest first')}
      </Link>
    </p>
  );
}

/** The newest papers and photos side by side at one height, each in its own shape. */
export function Latest() {
  const { t } = useTranslation();
  const { data, error, reload } = useResource(fetchRecent, POLL_MS);
  useLitCount('document'); // re-render when an item is marked or acknowledged
  const bulk = useBulkArrivals();

  useEffect(() => {
    // On a first visit (nothing seen yet) the last day's arrivals count as new.
    if (data) syncDocuments(data.documents, Date.now() - DAY_MS, data.total);
  }, [data]);

  const newest = useMemo(() => data?.documents ?? [], [data]);
  const ratios = useMemo(() => newest.map((d) => tileRatio(d.glance)), [newest]);
  const { ref, shown } = useShelf(ratios);
  const docs = useMemo(() => newest.slice(0, shown), [newest, shown]);
  // Items (and a bulk summary) seen flagged during this visit are acknowledged when the user leaves.
  const ids = useMemo(() => docs.map((d) => d.id), [docs]);
  useAcknowledgeOnLeave('document', ids, bulk > 0 ? clearBulkArrivals : undefined);

  const failed = error ? (
    <RegionError message={t('board.arrivals.error', 'Recent documents could not be loaded.')} onRetry={reload} />
  ) : null;
  const title = t('home.recent.title', 'Latest');
  return (
    <section aria-label={title} className={styles.latest}>
      {failed}
      {!data ? (
        failed ? null : <Skeleton height={240} label={t('board.loading', 'Loading')} />
      ) : docs.length === 0 ? (
        <EmptyState
          illustration
          title={t('board.arrivals.empty', 'No documents yet')}
          description={t('board.arrivals.emptyHint', 'Documents you add appear here as they arrive.')}
          action={
            <span className={styles.firstSteps}>
              <ButtonLink href="/intake?section=upload" variant="primary" icon={<Upload fontSize="inherit" />}>
                {t('home.upload', 'Upload')}
              </ButtonLink>
              <ButtonLink href="/sources?section=connections&new=1" variant="secondary">
                {t('home.connectSource', 'Connect a source')}
              </ButtonLink>
            </span>
          }
        />
      ) : (
        <>
          <BulkNotice count={bulk} />
          <ul ref={ref} className={styles.shelf} aria-label={title} data-full={shown < newest.length || undefined}>
            {docs.map((d) => (
              <LatestTile key={d.id} doc={d} />
            ))}
          </ul>
          <Link className={`${styles.link} ${styles.all}`} to="/documents">
            {t('home.recent.viewAll', 'All documents')}
          </Link>
        </>
      )}
    </section>
  );
}
