import { useMemo } from 'react';
import { Link } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { KindMark, Skeleton } from '../../ui';
import { ChevronRight } from '../../ui/icons';
import { partyService } from '../../services/api';
import type { SourceArrivals } from './arrivals';
import type { FailedOcrPage } from './data';
import { decisions, type Decision } from './decisions';
import { formatCount } from './format';
import { Region, RegionError } from './Region';
import { useResource, type Resource } from './useResource';
import styles from './Home.module.css';

const SHOWN = 4;
const SLOW_POLL_MS = 60_000;

const reviewOf = async () => {
  const [person, organization] = await Promise.all([partyService.review('person'), partyService.review('organization')]);
  return { person: person.data, organization: organization.data };
};

function Row({ decision }: { decision: Decision }) {
  return (
    <li>
      <Link to={decision.to} className={styles.row}>
        <KindMark kind={decision.kind} />
        <span className={styles.rowText}>
          <span className={styles.rowTitle}>{decision.title}</span>
          <span className={styles.rowDetail}>{decision.detail}</span>
        </span>
        <ChevronRight fontSize="inherit" aria-hidden="true" className={styles.chevron} />
      </Link>
    </li>
  );
}

/** What only the user can settle: names nobody knows, records that look alike, unreadable files. */
export function Decisions({ failed, lanes }: { failed: Resource<FailedOcrPage>; lanes: SourceArrivals[] | undefined }) {
  const { t, i18n } = useTranslation();
  const reviews = useResource(reviewOf, SLOW_POLL_MS);
  const { rows, total } = useMemo(
    () => decisions({ reviews: reviews.data ?? {}, failed: failed.data, lanes }, t, i18n.language),
    [reviews.data, failed.data, lanes, t, i18n.language],
  );
  const waiting = (reviews.loading || failed.loading) && rows.length === 0;
  const broken = (reviews.error && !reviews.data) || (failed.error && !failed.data);

  return (
    <Region title={t('home.decide.title', 'For you to decide')} count={total > 0 ? formatCount(total, i18n.language) : undefined}>
      {broken ? (
        <RegionError
          message={t('home.decide.error', 'Some of what waits for you could not be loaded.')}
          onRetry={() => {
            reviews.reload();
            failed.reload();
          }}
        />
      ) : null}
      {waiting ? <Skeleton lines={3} label={t('board.loading', 'Loading')} /> : null}
      {rows.length > 0 ? (
        <ul className={styles.rows}>
          {rows.slice(0, SHOWN).map((d) => (
            <Row key={d.id} decision={d} />
          ))}
        </ul>
      ) : null}
      {!waiting && !broken && rows.length === 0 ? <p className={styles.note}>{t('home.decide.none', 'Nothing waits for you.')}</p> : null}
    </Region>
  );
}
