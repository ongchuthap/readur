import { useEffect, useState } from 'react';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { labelLearningService, labelService, type LabelSuggestion } from '../../services/api';
import { Button, IconButton, useToast } from '../../ui';
import { Check, Close } from '../../ui/icons';
import { Label, type LabelData } from '../labels';
import styles from './LabelLearning.module.css';

/** More would push the document itself off the screen. */
const SHOWN = 3;

export interface LabelSuggestionListProps {
  documentId: string;
  /** The labels on the document now. */
  labels: LabelData[];
  /** Changes when the document's text or analysis does; the suggestions are then read again. */
  version: string;
  /** Puts a suggested label on the document. */
  onAccept: (label: LabelSuggestion) => void;
  /** Takes off a label that a machine gave. */
  onTakeOff: (labelId: string) => void;
}

/**
 * Labels nobody has decided on: those learned from the user's own labels, and those a machine
 * already put on the document. Each is accepted or refused with one press, and refusing is
 * remembered.
 */
export function LabelSuggestionList({ documentId, labels, version, onAccept, onTakeOff }: LabelSuggestionListProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const [suggestions, setSuggestions] = useState<LabelSuggestion[]>([]);
  const [all, setAll] = useState(false);

  useEffect(() => {
    let cancelled = false;
    labelLearningService
      .suggestions(documentId)
      .then((res) => {
        if (!cancelled) setSuggestions(res.data.suggestions);
      })
      // A suggestion that cannot be read is no loss worth a message.
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [documentId, version]);

  // One given or taken off by hand meanwhile is decided.
  const open = suggestions.filter((s) => labels.some((l) => l.id === s.label_id) === (s.given_by !== null));
  if (open.length === 0) return null;

  const decided = (s: LabelSuggestion) => setSuggestions((now) => now.filter((o) => o.label_id !== s.label_id));
  const failed = (s: LabelSuggestion) => {
    setSuggestions((now) => [s, ...now]);
    toast.show({ title: t('labelLearning.saveFailed', 'Could not save your answer'), tone: 'danger' });
  };

  const accept = async (s: LabelSuggestion) => {
    decided(s);
    if (s.given_by === null) {
      onAccept(s);
      return;
    }
    try {
      await labelService.bulkAssign([documentId], [s.label_id], 'add');
    } catch {
      failed(s);
    }
  };
  const refuse = async (s: LabelSuggestion) => {
    decided(s);
    if (s.given_by !== null) {
      onTakeOff(s.label_id);
      return;
    }
    try {
      await labelLearningService.refuse(documentId, s.label_id);
    } catch {
      failed(s);
    }
  };

  const shown = all ? open : open.slice(0, SHOWN);
  return (
    <section aria-label={t('labelLearning.suggested', 'Suggested labels')}>
      <h3 className={styles.title}>{t('labelLearning.suggested', 'Suggested labels')}</h3>
      <ul className={styles.list}>
        {shown.map((s) => (
          <li key={s.label_id} className={styles.row}>
            <Label label={asLabel(s)} size="small" className={styles.chip} />
            <span className={styles.why} title={why(t, s)}>
              {why(t, s)}
            </span>
            <span className={styles.answers}>
              <IconButton
                size="sm"
                label={t('labelLearning.accept', { name: s.name, defaultValue: 'Yes, {{name}} belongs here' })}
                icon={<Check fontSize="small" />}
                onPress={() => void accept(s)}
              />
              <IconButton
                size="sm"
                label={t('labelLearning.refuse', { name: s.name, defaultValue: 'No, {{name}} does not belong here' })}
                icon={<Close fontSize="small" />}
                onPress={() => void refuse(s)}
              />
            </span>
          </li>
        ))}
      </ul>
      {open.length > SHOWN && !all ? (
        <Button size="sm" variant="ghost" onPress={() => setAll(true)}>
          {t('labelLearning.showAll', { count: open.length, defaultValue: 'Show all {{count}}' })}
        </Button>
      ) : null}
    </section>
  );
}

function asLabel(s: LabelSuggestion): LabelData {
  return {
    id: s.label_id,
    name: s.name,
    color: s.color,
    background_color: s.background_color ?? undefined,
    icon: s.icon ?? undefined,
  } as LabelData;
}

/** Who gave it, if somebody did, and the words that spoke for it. */
function why(t: TFunction, s: LabelSuggestion): string {
  const words = s.because.join(', ');
  const because = words ? t('labelLearning.because', { words, defaultValue: 'because of: {{words}}' }) : '';
  if (s.given_by === null) return because;
  const by =
    s.given_by === 'ai'
      ? t('labelLearning.givenByAi', 'added by AI')
      : t('labelLearning.givenByModel', 'added automatically');
  return because ? `${by}, ${because}` : by;
}
