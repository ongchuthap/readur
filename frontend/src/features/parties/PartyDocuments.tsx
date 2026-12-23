import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { PartyDocument } from '../../types/generated';
import { Button, IconButton, Notice, Skeleton, TruncatedText } from '../../ui';
import { Add, Close } from '../../ui/icons';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { LinkDocumentDialog } from '../document/overview/LinkDocumentDialog';
import type { Catalogue } from './catalogue';
import { useAct } from './useAct';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

/** The documents that concern a record, newest first by the date they carry. */
export function PartyDocuments({ partyId, catalogue }: { partyId: string; catalogue: Catalogue }) {
  const { t } = useTranslation();
  const { act, busy } = useAct();
  const drawer = useDocumentDrawer();
  const [picking, setPicking] = useState(false);
  const { data, failed, reload } = useLoaded(partyId, () => partyService.documents(partyId));
  const [older, setOlder] = useState<PartyDocument[]>([]);
  // A fresh first page may have moved the pages after it.
  useEffect(() => setOlder([]), [data]);

  if (failed && !data) {
    return (
      <Notice
        tone="danger"
        title={t('parties.loadFailed', 'Could not load')}
        action={
          <Button size="sm" variant="ghost" onPress={reload}>
            {t('document.retry', 'Try again')}
          </Button>
        }
      />
    );
  }
  if (!data) return <Skeleton lines={4} label={t('shell.loading', 'Loading')} />;
  const documents = [...data.documents, ...older];

  const showMore = () =>
    partyService
      .documents(partyId, documents.length)
      .then((res) => setOlder((o) => [...o, ...res.data.documents]))
      .catch(reload);

  return (
    <div className={styles.section}>
      <span className={styles.actions}>
        <Button size="sm" icon={<Add fontSize="inherit" />} onPress={() => setPicking(true)}>
          {t('parties.linkDocument', 'Link document')}
        </Button>
      </span>
      {documents.length === 0 ? <p className={styles.hint}>{t('parties.noDocuments', 'No documents yet')}</p> : null}
      <ul className={styles.list}>
        {documents.map((doc) => (
          <li key={doc.document_id} className={styles.row}>
            <span className={styles.rowMain}>
              <Link to={drawer.href(doc.document_id)} state={drawer.linkState} className={styles.link}>
                <TruncatedText>{doc.name}</TruncatedText>
              </Link>
              <span className={styles.meta}>
                {[doc.document_date ?? doc.created_at.slice(0, 10), doc.document_type, ...doc.roles.map(catalogue.roleName)]
                  .filter(Boolean)
                  .join(' · ')}
              </span>
              {doc.summary ? <span className={styles.hint}>{doc.summary}</span> : null}
            </span>
            <IconButton
              size="sm"
              label={t('parties.unlinkDocument', { name: doc.name, defaultValue: 'Remove {{name}} from this record' })}
              icon={<Close fontSize="small" />}
              isDisabled={busy}
              onPress={() => void act(() => partyService.unlink(doc.document_id, partyId))}
            />
          </li>
        ))}
      </ul>
      {documents.length < data.total ? (
        <span className={styles.actions}>
          <Button size="sm" variant="ghost" onPress={() => void showMore()}>
            {t('parties.showMore', 'Show more')}
          </Button>
        </span>
      ) : null}
      <LinkDocumentDialog
        isOpen={picking}
        onClose={() => setPicking(false)}
        title={t('parties.chooseDocument', 'Choose document')}
        exclude={documents.map((d) => d.document_id)}
        onPick={(id) => {
          setPicking(false);
          void act(() => partyService.link(id, partyId));
        }}
      />
    </div>
  );
}
