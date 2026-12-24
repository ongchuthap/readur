import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { documentService, likenessService, type DocumentBrief, type PairDecision } from '../../services/api';
import { Button, Dialog, useToast } from '../../ui';
import { DeleteDocumentDialog } from '../document/DocumentDialogs';
import { notifyDocumentsChanged } from '../document/drawer/DocumentDrawerContext';
import { DocumentViewer } from '../document/reading/DocumentViewer';
import { useDeletedToast, useTrashSummary } from '../trash';
import { addedAt, facts } from './facts';
import styles from './Likeness.module.css';

export interface ComparePairDialogProps {
  /** The two documents, the older first; null closes the dialog. */
  pair: readonly [DocumentBrief, DocumentBrief] | null;
  onClose: () => void;
  /** The pair was answered. */
  onDecided: () => void;
  onDeleted?: (id: string) => void;
}

/**
 * Two documents side by side (one below the other on a phone) and the question whether they are
 * one paper. Only when they are is deleting one of them offered, and it is confirmed like any
 * other deletion.
 */
export function ComparePairDialog({ pair, onClose, onDecided, onDeleted }: ComparePairDialogProps) {
  if (!pair) return null;
  // Another pair starts with the question again.
  return (
    <Compare
      key={`${pair[0].id}:${pair[1].id}`}
      pair={pair}
      onClose={onClose}
      onDecided={onDecided}
      onDeleted={onDeleted}
    />
  );
}

function Compare({
  pair,
  onClose,
  onDecided,
  onDeleted,
}: ComparePairDialogProps & { pair: readonly [DocumentBrief, DocumentBrief] }) {
  const { t, i18n } = useTranslation();
  const toast = useToast();
  const sayDeleted = useDeletedToast();
  const trash = useTrashSummary();
  const [saving, setSaving] = useState<PairDecision | null>(null);
  const [same, setSame] = useState(false);
  const [toDelete, setToDelete] = useState<DocumentBrief | null>(null);
  const [deleting, setDeleting] = useState(false);

  // The list behind is told when the dialog closes, or the pair would vanish from under it.
  const close = () => {
    if (same) onDecided();
    onClose();
  };

  const decide = async (decision: PairDecision) => {
    setSaving(decision);
    try {
      await likenessService.decide(pair[0].id, pair[1].id, decision);
      if (decision === 'same') {
        setSame(true);
      } else {
        onDecided();
        onClose();
      }
    } catch {
      toast.show({ title: t('likeness.saveFailed', 'Could not save your answer'), tone: 'danger' });
    } finally {
      setSaving(null);
    }
  };

  const remove = async (document: DocumentBrief) => {
    setDeleting(true);
    try {
      await documentService.delete(document.id);
      sayDeleted({ title: t('document.toast.deleted', 'Document deleted'), ids: [document.id], inTrash: trash?.keepDays !== 0 });
      notifyDocumentsChanged({ deleted: [document.id] });
      close();
      onDeleted?.(document.id);
    } catch {
      toast.show({ title: t('document.toast.deleteFailed', "Couldn't delete the document"), tone: 'danger' });
      setDeleting(false);
      setToDelete(null);
    }
  };

  return (
    <>
      <Dialog
        size="lg"
        title={t('likeness.compareTitle', 'Is this the same paper?')}
        isOpen
        onOpenChange={(open) => !open && close()}
        actions={
          same ? (
            <Button variant="primary" onPress={close}>
              {t('likeness.keepBoth', 'Keep both')}
            </Button>
          ) : (
            <>
              <Button
                variant="secondary"
                isDisabled={saving !== null}
                isPending={saving === 'different'}
                onPress={() => void decide('different')}
              >
                {t('likeness.different', 'Not the same')}
              </Button>
              <Button
                variant="primary"
                isDisabled={saving !== null}
                isPending={saving === 'same'}
                onPress={() => void decide('same')}
              >
                {t('likeness.same', 'The same paper')}
              </Button>
            </>
          )
        }
      >
        <p className={styles.question} role="status">
          {same
            ? t('likeness.keepWhich', 'You can delete one of the two, or keep both.')
            : t('likeness.compareHint', 'The two texts are nearly the same, numbers and names included. Nothing is deleted by answering.')}
        </p>
        <div className={styles.pair}>
          {pair.map((document) => (
            <section key={document.id} className={styles.side} aria-label={document.name}>
              <h3 className={styles.name}>{document.name}</h3>
              <p className={styles.meta}>
                {t('likeness.added', { when: addedAt(document, i18n.language), defaultValue: 'Added {{when}}' })}
              </p>
              {facts(document) ? <p className={styles.meta}>{facts(document)}</p> : null}
              {same ? (
                <div>
                  <Button size="sm" variant="danger" onPress={() => setToDelete(document)}>
                    {t('likeness.deleteThis', 'Delete this one')}
                  </Button>
                </div>
              ) : null}
              <div className={styles.view}>
                <DocumentViewer documentId={document.id} filename={document.name} mimeType={document.mime_type} />
              </div>
            </section>
          ))}
        </div>
      </Dialog>
      <DeleteDocumentDialog
        filename={toDelete?.name ?? ''}
        isOpen={toDelete !== null}
        isDeleting={deleting}
        onOpenChange={(open) => !open && setToDelete(null)}
        onConfirm={() => toDelete && void remove(toDelete)}
      />
    </>
  );
}
