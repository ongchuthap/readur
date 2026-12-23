import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, partyService } from '../../services/api';
import type { ImportOutcome, PartyKind } from '../../types/generated';
import { Button, Dialog, Notice, TextField } from '../../ui';
import { notifyPartiesChanged } from './events';
import styles from './Parties.module.css';

/** Makes a record from a name; the rest is filled in on the record. */
export function CreateDialog({
  isOpen,
  kind,
  onClose,
  onCreated,
}: {
  isOpen: boolean;
  kind: PartyKind;
  onClose: () => void;
  onCreated: (id: string) => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (!isOpen) return;
    setName('');
    setError(null);
  }, [isOpen]);

  const submit = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!name.trim() || saving) return;
    setSaving(true);
    try {
      const { data } = await partyService.create({ kind, name: name.trim() });
      notifyPartiesChanged();
      onClose();
      onCreated(data.id);
    } catch (err) {
      setError(apiErrorMessage(err) ?? t('parties.saveFailed', 'Could not save the change'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !saving && onClose()}
      size="sm"
      title={kind === 'person' ? t('parties.newPerson', 'New person') : t('parties.newOrganization', 'New organisation')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" onPress={() => void submit()} isPending={saving} isDisabled={!name.trim()}>
            {t('common.actions.create')}
          </Button>
        </>
      }
    >
      <form className={styles.form} onSubmit={(e) => void submit(e)} noValidate>
        <TextField label={t('parties.fullName', 'Full name')} value={name} onChange={setName} maxLength={300} autoFocus />
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </form>
    </Dialog>
  );
}

/** Reads an address book from another program. */
export function ImportDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const input = useRef<HTMLInputElement>(null);
  const [outcome, setOutcome] = useState<ImportOutcome | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!isOpen) return;
    setOutcome(null);
    setError(null);
  }, [isOpen]);

  const read = async (file: File | undefined) => {
    if (!file) return;
    setBusy(true);
    setError(null);
    setOutcome(null);
    try {
      setOutcome((await partyService.import(await file.text())).data);
      notifyPartiesChanged();
    } catch (err) {
      setError(apiErrorMessage(err) ?? t('parties.importFailed', 'Could not read the file'));
    } finally {
      setBusy(false);
      if (input.current) input.current.value = '';
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !busy && onClose()}
      title={t('parties.import', 'Import address book')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={busy}>
            {t('common.actions.close')}
          </Button>
          <Button variant="primary" isPending={busy} onPress={() => input.current?.click()}>
            {t('parties.chooseFile', 'Choose file')}
          </Button>
        </>
      }
    >
      <div className={styles.stack}>
        <p className={styles.hint}>
          {t(
            'parties.importHint',
            'A vCard (.vcf) or CSV file, as exported by a phone, Google Contacts, iCloud or Outlook. People already recorded are recognised by phone, email or name and completed, not repeated.',
          )}
        </p>
        <input
          ref={input}
          type="file"
          accept=".vcf,.vcard,.csv,text/vcard,text/csv"
          hidden
          aria-label={t('parties.chooseFile', 'Choose file')}
          onChange={(e) => void read(e.target.files?.[0])}
        />
        {outcome ? (
          <Notice
            tone={outcome.skipped.length > 0 ? 'warning' : 'ok'}
            title={t('parties.imported', {
              created: outcome.created,
              updated: outcome.updated,
              facts: outcome.facts_added,
              defaultValue: '{{created}} new records, {{updated}} already there, {{facts}} facts added',
            })}
          >
            {outcome.skipped.length > 0 ? (
              <ul className={styles.list}>
                {outcome.skipped.map((why, i) => (
                  <li key={i}>{why}</li>
                ))}
              </ul>
            ) : null}
          </Notice>
        ) : null}
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </div>
    </Dialog>
  );
}
