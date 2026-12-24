import { Link } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { Skeleton } from '../../ui';
import { partyService } from '../../services/api';
import { partyHref } from '../parties/party';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import { formatCount } from './format';
import { Region, RegionError } from './Region';
import { useResource } from './useResource';
import styles from './Home.module.css';

const SHOWN = 4;

/** The people and organisations most documents have been about lately. */
export function OftenSeen() {
  const { t, i18n } = useTranslation();
  const faces = useFaces();
  const { data, error, reload } = useResource(() =>
    partyService.list({ order: 'recent', limit: SHOWN }).then((res) => res.data.parties),
  );
  return (
    <Region
      title={t('home.often.title', 'Often lately')}
      headerAction={
        <Link className={styles.link} to="/people">
          {t('home.often.all', 'All contacts')}
        </Link>
      }
    >
      {error && !data ? (
        <RegionError message={t('home.often.error', 'People and organisations could not be loaded.')} onRetry={reload} />
      ) : !data ? (
        <Skeleton lines={3} label={t('board.loading', 'Loading')} />
      ) : data.length === 0 ? (
        <p className={styles.note}>
          {t('home.often.none', 'People and organisations show up here once documents name them.')}
        </p>
      ) : (
        <ul className={styles.rows}>
          {data.map((p) => (
            <li key={p.id}>
              <Link to={partyHref(p)} className={styles.row}>
                <FaceAvatar name={p.name} kind={p.kind} faceId={faces.get(p.id)} />
                <span className={styles.rowText}>
                  <span className={styles.rowTitle}>{p.name}</span>
                  <span className={styles.rowDetail}>
                    {[
                      p.description,
                      t('parties.documentCount', {
                        count: p.document_count,
                        formatted: formatCount(p.document_count, i18n.language),
                        defaultValue: '{{count}} documents',
                      }),
                    ]
                      .filter(Boolean)
                      .join(', ')}
                  </span>
                </span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </Region>
  );
}
