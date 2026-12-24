import { useTranslation } from 'react-i18next';
import { relationService } from '../../services/api';
import { Card, Switch } from '../../ui';
import { useAct } from './useAct';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

/** Whether names in documents are read and linked, and how far that is. */
export function LinkingSwitch() {
  const { t } = useTranslation();
  const { act, busy } = useAct();
  const { data } = useLoaded('linking', () => relationService.linking());
  if (!data) return null;
  const { enabled, pending } = data;
  return (
    <Card className={styles.section}>
      <Switch
        label={t('parties.linking.title', 'Find people and organisations in documents')}
        description={t(
          'parties.linking.hint',
          'Readur reads the names in every document on this server and works out who has to do with whom. When you turn it off, what it found and you did not confirm goes away.',
        )}
        isSelected={enabled}
        isDisabled={busy}
        onChange={(on) => void act(() => relationService.setLinking(on))}
      />
      {enabled && pending > 0 ? (
        <p className={styles.hint} role="status">
          {t('parties.linking.pending', {
            count: pending,
            defaultValue_one: '1 document still to be read',
            defaultValue_other: '{{count}} documents still to be read',
          })}
        </p>
      ) : null}
    </Card>
  );
}
