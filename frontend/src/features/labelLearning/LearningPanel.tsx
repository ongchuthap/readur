import { useTranslation } from 'react-i18next';
import type { LabelMode } from '../../services/api';
import { Button, Card, Segmented, useToast } from '../../ui';
import { Refresh } from '../../ui/icons';
import { formatDateTime } from '../document/format';
import type { UseLabelLearning } from './useLabelLearning';
import styles from './LabelLearning.module.css';

/** What is done with what was learned from the user's labels, and learning again. */
export function LearningPanel({ learning }: { learning: UseLabelLearning }) {
  const { t, i18n } = useTranslation();
  const toast = useToast();
  const { state } = learning;
  if (!state) return null;

  const attempt = (work: Promise<void>) =>
    work.catch(() => toast.show({ title: t('labelLearning.failed', 'That did not work. Try again.'), tone: 'danger' }));
  const modes: Record<LabelMode, { label: string; means: string }> = {
    off: {
      label: t('labelLearning.off', 'Off'),
      means: t('labelLearning.offMeans', 'Nothing is learned from your labels.'),
    },
    suggest: {
      label: t('labelLearning.suggest', 'Suggest'),
      means: t(
        'labelLearning.suggestMeans',
        'Readur learns which labels you give to which documents and suggests them on others. You decide.',
      ),
    },
    apply: {
      label: t('labelLearning.apply', 'Add by itself'),
      means: t(
        'labelLearning.applyMeans',
        'New documents get the labels Readur is sure of. The others are only suggested. A label you take off never comes back.',
      ),
    },
  };

  return (
    <Card as="section" aria-label={t('labelLearning.title', 'Learns from your labels')}>
      <div className={styles.panel}>
        <div className={styles.head}>
          <h3 className={styles.heading}>{t('labelLearning.title', 'Learns from your labels')}</h3>
          <Segmented<LabelMode>
            label={t('labelLearning.mode', 'What to do with labels')}
            items={(['off', 'suggest', 'apply'] as const).map((id) => ({ id, label: modes[id].label }))}
            value={state.mode}
            onChange={(mode) => void attempt(learning.setMode(mode))}
          />
        </div>
        <p className={styles.text}>{modes[state.mode].means}</p>
        {state.mode === 'off' ? null : (
          <div className={styles.foot}>
            <Button
              size="sm"
              icon={<Refresh fontSize="inherit" />}
              isPending={state.learning}
              onPress={() => void attempt(learning.learn())}
            >
              {state.learning ? t('labelLearning.learning', 'Learning') : t('labelLearning.learnAgain', 'Learn again now')}
            </Button>
            <span role="status">
              {state.trained_at
                ? t('labelLearning.learnedFrom', {
                    count: state.documents,
                    when: formatDateTime(state.trained_at, i18n.language),
                    defaultValue: 'Learned from {{count}} documents, {{when}}',
                  })
                : t('labelLearning.never', {
                    count: state.least_examples,
                    defaultValue: 'Learns by itself once a label is on {{count}} documents',
                  })}
            </span>
          </div>
        )}
      </div>
    </Card>
  );
}
