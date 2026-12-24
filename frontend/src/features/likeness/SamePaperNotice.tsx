import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { DocumentBrief } from '../../services/api';
import { Button, Notice } from '../../ui';
import { ComparePairDialog } from './ComparePairDialog';
import type { UseSimilar } from './useSimilar';
import styles from './Likeness.module.css';

export interface SamePaperNoticeProps {
  /** The document on screen. */
  document: { id: string; original_filename: string; mime_type: string; file_size: number; created_at: string };
  /** What is known of it, for the comparison. */
  known?: Partial<Pick<DocumentBrief, 'document_type' | 'correspondent' | 'document_date'>>;
  similar: UseSimilar;
  onDeleted: (id: string) => void;
}

/** Says that a document may be stored twice, one pair at a time. */
export function SamePaperNotice({ document, known, similar, onDeleted }: SamePaperNoticeProps) {
  const { t } = useTranslation();
  const [comparing, setComparing] = useState(false);
  const other = similar.found?.same_paper[0]?.document;
  if (!other) return null;

  const own: DocumentBrief = {
    id: document.id,
    name: document.original_filename,
    mime_type: document.mime_type,
    file_size: document.file_size,
    document_type: known?.document_type ?? null,
    correspondent: known?.correspondent ?? null,
    document_date: known?.document_date ?? null,
    created_at: document.created_at,
  };
  const pair = own.created_at <= other.created_at ? ([own, other] as const) : ([other, own] as const);
  return (
    <div className={styles.notice}>
      <Notice
        tone="info"
        title={t('likeness.maybeTwice', 'This paper may be stored twice')}
        action={
          <Button size="sm" variant="ghost" onPress={() => setComparing(true)}>
            {t('likeness.compare', 'Compare')}
          </Button>
        }
      >
        {t('likeness.alsoAs', { name: other.name, defaultValue: 'Also as “{{name}}”' })}
      </Notice>
      <ComparePairDialog
        pair={comparing ? pair : null}
        onClose={() => setComparing(false)}
        onDecided={similar.reload}
        onDeleted={onDeleted}
      />
    </div>
  );
}
