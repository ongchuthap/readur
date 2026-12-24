import { Link, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import type { LabelResponse } from '../../services/api';
import { BrandMark } from '../../ui';
import { useSavedFilters } from '../savedFilters';
import { AlertsButton } from './AlertsButton';
import { GroupsList, LabelsList, SavedFiltersList, TrashLink } from './BrowseLists';
import { HOME_PATH, TOOLS, activeDestination } from './destinations';
import { UserMenu } from './UserMenu';
import styles from './MenuPanel.module.css';

/** What the phone's drawer holds: saved filters, groups, labels and the trash to browse, the tools, and the account at the foot. */
export function MenuPanel({ labels }: { labels: LabelResponse[] | null }) {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const active = activeDestination(pathname);
  return (
    <div className={styles.panel}>
      <Link to={HOME_PATH} className={styles.wordmark} aria-label={t('shell.home', 'Readur home')}>
        <BrandMark size={28} />
        <span aria-hidden="true">{t('common.appName', 'Readur')}</span>
      </Link>
      <div className={styles.scroll}>
        <SavedFiltersList filters={useSavedFilters()} />
        <GroupsList />
        <LabelsList labels={labels} />
        <TrashLink />
        <nav aria-label={t('shell.user.tools', 'Tools')} className={styles.tools}>
          <ul className={styles.toolList}>
            {TOOLS.map((d) => (
              <li key={d.id}>
                <Link to={d.path} className={styles.tool} aria-current={d.id === active ? 'page' : undefined}>
                  <span className={styles.toolIcon} aria-hidden="true">
                    {d.icon}
                  </span>
                  {t(d.labelKey, d.fallback)}
                </Link>
              </li>
            ))}
          </ul>
        </nav>
      </div>
      <div className={styles.foot}>
        <UserMenu />
        <AlertsButton />
      </div>
    </div>
  );
}
