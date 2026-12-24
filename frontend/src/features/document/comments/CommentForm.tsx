import { useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useDraft } from '../../../lib/drafts';
import { Button } from '../../../ui';
import { WikiField } from '../../parties';
import styles from './Comments.module.css';

export interface CommentFormProps {
  /** Names the text while it is unsent, so leaving this tab or document does not lose it. */
  draftKey: string;
  onSubmit: (content: string) => Promise<void>;
  /** Accessible name of the text box. */
  label: string;
  placeholder?: string;
  submitLabel?: string;
  initialValue?: string;
  autoFocus?: boolean;
  onCancel?: () => void;
}

/** Text box plus submit (and optional cancel) used for new comments, replies and edits. */
export function CommentForm({
  draftKey,
  onSubmit,
  label,
  placeholder,
  submitLabel,
  initialValue = '',
  autoFocus,
  onCancel,
}: CommentFormProps) {
  const { t } = useTranslation();
  const draft = useDraft(draftKey, initialValue);
  const content = draft.text;
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (e?: FormEvent) => {
    e?.preventDefault();
    const trimmed = content.trim();
    if (!trimmed || pending) return;
    setPending(true);
    setError(null);
    try {
      await onSubmit(trimmed);
      draft.discard();
    } catch {
      setError(t('document.comments.saveFailed', "Couldn't save the comment. Try again."));
    } finally {
      setPending(false);
    }
  };

  return (
    <form className={styles.form} onSubmit={submit}>
      <WikiField
        aria-label={label}
        placeholder={placeholder}
        rows={2}
        value={content}
        onChange={draft.setText}
        autoFocus={autoFocus}
        isDisabled={pending}
        isInvalid={Boolean(error)}
        errorMessage={error ?? undefined}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void submit();
        }}
      />
      <div className={styles.formActions}>
        {onCancel ? (
          <Button
            size="sm"
            variant="ghost"
            onPress={() => {
              draft.discard();
              onCancel();
            }}
            isDisabled={pending}
          >
            {t('document.comments.cancel', 'Cancel')}
          </Button>
        ) : null}
        <Button size="sm" variant="primary" type="submit" isPending={pending} isDisabled={!content.trim()}>
          {submitLabel ?? t('document.comments.post', 'Post')}
        </Button>
      </div>
    </form>
  );
}
