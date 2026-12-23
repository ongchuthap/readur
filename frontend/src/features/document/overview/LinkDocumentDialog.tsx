import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { searchService } from '../../../services/api';
import { Button, Dialog, SearchField, TruncatedText } from '../../../ui';
import styles from './Overview.module.css';

const SEARCH_DELAY_MS = 250;
const MAX_RESULTS = 8;

interface Match {
  id: string;
  name: string;
}

export interface LinkDocumentDialogProps {
  isOpen: boolean;
  onClose: () => void;
  /** Documents not offered: this one and those already linked. */
  exclude: readonly string[];
  onPick: (id: string, name: string) => void;
  title?: string;
}

/** Finds the document to link by name or content. */
export function LinkDocumentDialog({ isOpen, onClose, exclude, onPick, title }: LinkDocumentDialogProps) {
  const { t } = useTranslation();
  const [query, setQuery] = useState('');
  const [matches, setMatches] = useState<Match[] | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    setQuery('');
    setMatches(null);
  }, [isOpen]);

  useEffect(() => {
    const text = query.trim();
    if (text.length < 2) {
      setMatches(null);
      return undefined;
    }
    let live = true;
    const timer = setTimeout(() => {
      searchService
        .enhancedSearch({ query: text, limit: MAX_RESULTS + exclude.length, include_snippets: false })
        .then((res) => {
          if (live) setMatches((res.data.documents ?? []).map((d) => ({ id: d.id, name: d.original_filename })));
        })
        .catch(() => live && setMatches([]));
    }, SEARCH_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [query]);

  const shown = matches?.filter((m) => !exclude.includes(m.id)).slice(0, MAX_RESULTS);

  return (
    <Dialog isOpen={isOpen} onOpenChange={(open) => !open && onClose()} title={title ?? t('knowledge.linkTitle', 'Link another document')}>
      <div className={styles.form}>
        <SearchField
          aria-label={t('knowledge.linkSearch', 'Find a document')}
          placeholder={t('knowledge.linkSearch', 'Find a document')}
          value={query}
          onChange={setQuery}
          autoFocus
        />
        {shown?.length === 0 ? <p className={styles.hint}>{t('knowledge.linkNone', 'No other document matches')}</p> : null}
        {shown?.length ? (
          <ul className={styles.list}>
            {shown.map((match) => (
              <li key={match.id}>
                <Button variant="ghost" className={styles.match} onPress={() => onPick(match.id, match.name)}>
                  <TruncatedText>{match.name}</TruncatedText>
                </Button>
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </Dialog>
  );
}
