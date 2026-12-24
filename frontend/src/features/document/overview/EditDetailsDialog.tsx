import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, knowledgeService } from '../../../services/api';
import type { DocumentKnowledge, DocumentProfile, UpdateDocumentProfile } from '../../../types/generated';
import { Button, Dialog, IconButton, Notice, TextField } from '../../../ui';
import { Add, Close } from '../../../ui/icons';
import { WikiField } from '../../parties';
import styles from './Overview.module.css';

const FIELDS = [
  'summary',
  'document_type',
  'document_number',
  'correspondent',
  'document_date',
  'due_date',
  'signer',
  'language',
] as const;
type Field = (typeof FIELDS)[number];
interface CustomRow {
  id: number;
  key: string;
  value: string;
}
interface Form {
  name: string;
  fields: Record<Field, string>;
  custom: CustomRow[];
}

const asText = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value));

function toForm(profile: DocumentProfile): Form {
  return {
    name: profile.name,
    fields: Object.fromEntries(FIELDS.map((f) => [f, profile[f] ?? ''])) as Record<Field, string>,
    custom: Object.entries(profile.custom_metadata).map(([key, value], id) => ({ id, key, value: asText(value) })),
  };
}

/** Only what differs from `profile`; an emptied field or removed key becomes null. */
export function changesFrom(profile: DocumentProfile, form: Form): UpdateDocumentProfile {
  const changes: UpdateDocumentProfile = {};
  if (form.name.trim() && form.name.trim() !== profile.name) changes.name = form.name.trim();
  for (const field of FIELDS) {
    const value = form.fields[field].trim();
    if (value !== (profile[field] ?? '')) changes[field] = value || null;
  }
  const custom: Record<string, unknown> = {};
  const kept = new Map(form.custom.filter((r) => r.key.trim()).map((r) => [r.key.trim(), r.value]));
  for (const key of Object.keys(profile.custom_metadata)) if (!kept.has(key)) custom[key] = null;
  for (const [key, value] of kept) {
    const before = profile.custom_metadata[key];
    if (before === undefined || asText(before) !== value) custom[key] = value;
  }
  if (Object.keys(custom).length) changes.custom_metadata = custom;
  return changes;
}

export interface EditDetailsDialogProps {
  isOpen: boolean;
  onClose: () => void;
  profile: DocumentProfile;
  onSaved: (next: DocumentKnowledge) => void;
}

/** Name, metadata and the user's own key/value fields of one document. */
export function EditDetailsDialog({ isOpen, onClose, profile, onSaved }: EditDetailsDialogProps) {
  const { t } = useTranslation();
  // The document as it was when the dialog opened. An analysis may change it meanwhile, and only
  // what was typed here may be sent: everything sent is kept from later analyses.
  const [opened, setOpened] = useState(profile);
  const [form, setForm] = useState<Form>(() => toForm(profile));
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  // Starts from the document each time it opens; a refresh behind it does not undo the typing.
  useEffect(() => {
    if (!isOpen) return;
    setOpened(profile);
    setForm(toForm(profile));
    setError(null);
  }, [isOpen]);

  const set = (field: Field) => (value: string) =>
    setForm((f) => ({ ...f, fields: { ...f.fields, [field]: value } }));
  const setRow = (id: number, patch: Partial<CustomRow>) =>
    setForm((f) => ({ ...f, custom: f.custom.map((r) => (r.id === id ? { ...r, ...patch } : r)) }));
  const addRow = () =>
    setForm((f) => ({
      ...f,
      custom: [...f.custom, { id: Math.max(-1, ...f.custom.map((r) => r.id)) + 1, key: '', value: '' }],
    }));

  const save = async () => {
    const changes = changesFrom(opened, form);
    if (Object.keys(changes).length === 0) return onClose();
    setSaving(true);
    setError(null);
    try {
      const res = await knowledgeService.update(profile.document_id, changes);
      onSaved(res.data);
      onClose();
    } catch (err) {
      setError(apiErrorMessage(err) ?? t('knowledge.saveFailed', 'Could not save the changes'));
    } finally {
      setSaving(false);
    }
    return undefined;
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !saving && onClose()}
      title={t('knowledge.edit', 'Edit details')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" onPress={() => void save()} isPending={saving}>
            {t('common.actions.save')}
          </Button>
        </>
      }
    >
      <div className={styles.form}>
        <p className={styles.hint}>
          {t('knowledge.lockedHint', 'What you enter here is kept. Empty an entry of your own to let it be filled in again.')}
        </p>
        <TextField label={t('knowledge.name', 'Name')} value={form.name} onChange={(name) => setForm((f) => ({ ...f, name }))} maxLength={255} />
        <WikiField label={t('knowledge.summary', 'Summary')} value={form.fields.summary} onChange={set('summary')} />
        <div className={styles.pair}>
          <TextField label={t('knowledge.type', 'Type')} value={form.fields.document_type} onChange={set('document_type')} />
          <TextField label={t('knowledge.number', 'Number')} value={form.fields.document_number} onChange={set('document_number')} />
          <TextField label={t('knowledge.correspondent', 'From')} value={form.fields.correspondent} onChange={set('correspondent')} />
          <TextField label={t('knowledge.date', 'Document date')} type="date" value={form.fields.document_date} onChange={set('document_date')} />
          <TextField label={t('knowledge.due', 'Due')} type="date" value={form.fields.due_date} onChange={set('due_date')} />
          <TextField label={t('knowledge.signer', 'Signed by')} value={form.fields.signer} onChange={set('signer')} />
          <TextField label={t('knowledge.language', 'Language')} value={form.fields.language} onChange={set('language')} />
        </div>
        <div className={styles.custom} role="group" aria-label={t('knowledge.custom', 'Your own fields')}>
          <h3 className={styles.heading}>{t('knowledge.custom', 'Your own fields')}</h3>
          {form.custom.map((row) => (
            <div key={row.id} className={styles.customRow}>
              <TextField aria-label={t('knowledge.customKey', 'Field name')} placeholder={t('knowledge.customKey', 'Field name')} value={row.key} onChange={(key) => setRow(row.id, { key })} />
              <TextField aria-label={t('knowledge.customValue', 'Value')} placeholder={t('knowledge.customValue', 'Value')} value={row.value} onChange={(value) => setRow(row.id, { value })} />
              <IconButton
                label={t('knowledge.customRemove', 'Remove field')}
                icon={<Close fontSize="small" />}
                onPress={() => setForm((f) => ({ ...f, custom: f.custom.filter((r) => r.id !== row.id) }))}
              />
            </div>
          ))}
          <Button className={styles.start} size="sm" variant="ghost" icon={<Add fontSize="inherit" />} onPress={addRow}>
            {t('knowledge.customAdd', 'Add field')}
          </Button>
        </div>
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </div>
    </Dialog>
  );
}
