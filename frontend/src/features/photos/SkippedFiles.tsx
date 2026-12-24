import { useTranslation } from 'react-i18next';
import { Notice } from '../../ui';
import styles from './Photos.module.css';

/** Names said; the rest are counted. */
const NAMED = 5;

/** Which of the chosen files are not pictures and so were not added. */
export function SkippedFiles({ names, onDismiss }: { names: string[]; onDismiss: () => void }) {
  const { t } = useTranslation();
  if (names.length === 0) return null;
  const more = names.length - NAMED;
  return (
    <Notice
      tone="warning"
      title={t('photos.skipped', {
        count: names.length,
        defaultValue: '{{count}} files were not added',
        defaultValue_one: '1 file was not added',
      })}
      onDismiss={onDismiss}
    >
      <p className={styles.skipped}>
        {names.slice(0, NAMED).join(', ')}
        {more > 0 ? ` ${t('photos.skippedMore', { count: more, defaultValue: 'and {{count}} more' })}` : null}
      </p>
      <p className={styles.skipped}>
        {t('photos.skippedWhy', 'Only pictures are kept here. Documents are added on the Intake page; videos cannot be kept.')}
      </p>
    </Notice>
  );
}
