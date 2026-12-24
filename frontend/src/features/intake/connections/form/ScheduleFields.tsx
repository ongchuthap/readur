import { useTranslation } from 'react-i18next';
import { Switch } from '../../../../ui';
import { IntervalField } from './fields';
import { MAX_INTERVAL, MIN_INTERVAL } from './sourceFormModel';
import { errorText, type TypeFieldsProps } from './typeFields';
import styles from './SourceForm.module.css';

/** The schedule and the enabled switch: shared by every connection type. */
export function ScheduleFields({
  form,
  set,
  errors,
  autoHint,
}: Omit<TypeFieldsProps, 'stored'> & { autoHint: string }) {
  const { t } = useTranslation();
  return (
    <fieldset className={styles.group}>
      <legend className={styles.legend}>{t('intake.form.schedule.title', 'Schedule')}</legend>
      <Switch
        label={t('intake.form.schedule.auto', 'Automatic sync')}
        description={autoHint}
        isSelected={form.auto_sync}
        onChange={(auto_sync) => set({ auto_sync })}
      />
      {form.auto_sync ? (
        <IntervalField
          label={t('intake.form.schedule.interval', 'Sync interval (minutes)')}
          description={t('intake.form.schedule.intervalHint', 'How often to check for new files ({{min}} min to 24 hours)', {
            min: MIN_INTERVAL,
            max: MAX_INTERVAL,
          })}
          value={form.sync_interval_minutes}
          onChange={(sync_interval_minutes) => set({ sync_interval_minutes })}
          errorMessage={errorText(t, errors.sync_interval_minutes)}
        />
      ) : null}
      <Switch
        label={t('intake.form.enabled', 'Connection enabled')}
        description={t('intake.form.enabledHint', 'Include this connection when syncing')}
        isSelected={form.enabled}
        onChange={(enabled) => set({ enabled })}
      />
    </fieldset>
  );
}
