import { useEffect, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService, type FactChanges } from '../../services/api';
import type { FactDocument, Field, FieldShape, PartyFact, PartyKind, PartyRef } from '../../types/generated';
import { Button, ComboBox, ComboBoxItem, Dialog, Notice, TextField } from '../../ui';
import { useSaveError } from './accountWords';
import { CUSTOM_FIELD, type Catalogue } from './catalogue';
import { DocumentChoice, PartyChoice } from './choices';
import { notifyPartiesChanged } from './events';
import { WikiField } from './WikiField';
import styles from './Parties.module.css';

type Member = 'value' | 'start' | 'end' | 'place' | 'number' | 'issuer' | 'note';
const MEMBERS: readonly Member[] = ['value', 'start', 'end', 'place', 'number', 'issuer', 'note'];

/** The members each shape of field asks for; others show when they hold something. Accounts have a dialog of their own. */
const ASKED: Record<Exclude<FieldShape, 'account'>, readonly Member[]> = {
  text: ['value', 'start', 'end', 'note'],
  date: ['start', 'note'],
  contact: ['value', 'start', 'end', 'note'],
  id: ['value', 'start', 'end', 'issuer', 'note'],
  relation: ['value', 'start', 'end', 'note'],
  event: ['value', 'start', 'end', 'place', 'number', 'issuer', 'note'],
  document: ['note'],
};

type Form = Record<Member, string>;
const EMPTY: Form = { value: '', start: '', end: '', place: '', number: '', issuer: '', note: '' };

const askedOf = (shape: keyof typeof ASKED, form: Form) => MEMBERS.filter((m) => ASKED[shape].includes(m) || form[m] !== '');

export interface FactDialogProps {
  isOpen: boolean;
  onClose: () => void;
  party: { id: string; kind: PartyKind };
  catalogue: Catalogue;
  /** The fact being changed, unmasked; null to record a new one. */
  editing: PartyFact | null;
  /** The field of a new fact, when it is known. */
  field?: string | null;
  /** An account was asked for. */
  onAccount: (field: string) => void;
}

/** Records or changes one thing about a person or an organisation. */
export function FactDialog({ isOpen, onClose, party, catalogue, editing, field: preset = null, onAccount }: FactDialogProps) {
  const { t, i18n } = useTranslation();
  const [key, setKey] = useState<string | null>(null);
  const [form, setForm] = useState<Form>(EMPTY);
  const [label, setLabel] = useState('');
  const [related, setRelated] = useState<PartyRef | null>(null);
  const [document, setDocument] = useState<FactDocument | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const saveError = useSaveError();

  useEffect(() => {
    if (!isOpen) return;
    setKey(editing?.field ?? preset);
    setForm(editing ? (Object.fromEntries(MEMBERS.map((m) => [m, editing[m] ?? ''])) as Form) : EMPTY);
    setLabel(editing?.label ?? '');
    setRelated(editing?.related ?? null);
    setDocument(editing?.document ?? null);
    setError(null);
  }, [isOpen, editing, preset]);

  const field = key ? catalogue.find(party.kind, key) : undefined;
  const asked = field && field.shape !== 'account' ? askedOf(field.shape, form) : [];
  const complete =
    field !== undefined &&
    (field.key !== CUSTOM_FIELD || label.trim() !== '') &&
    (related !== null || document !== null || Object.values(form).some((v) => v.trim() !== ''));

  const choose = (chosen: string | null) => {
    if (chosen && catalogue.find(party.kind, chosen)?.shape === 'account') onAccount(chosen);
    else setKey(chosen);
  };

  const submit = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!field || !complete || saving) return;
    const body: FactChanges = {
      ...Object.fromEntries(MEMBERS.map((m) => [m, form[m].trim() || null])),
      label: field.key === CUSTOM_FIELD ? label.trim() : null,
      related_party_id: related?.id ?? null,
      document_id: document?.id ?? null,
    };
    setSaving(true);
    setError(null);
    try {
      if (editing) await partyService.updateFact(editing.id, body);
      else {
        const given = Object.fromEntries(Object.entries(body).filter(([, v]) => v !== null));
        await partyService.addFact(party.id, { ...given, field: field.key });
      }
      notifyPartiesChanged();
      onClose();
    } catch (err) {
      setError(saveError(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !saving && onClose()}
      title={editing && field ? catalogue.say(field) : t('parties.addFact', 'Add information')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" onPress={() => void submit()} isPending={saving} isDisabled={!complete}>
            {t('common.actions.save')}
          </Button>
        </>
      }
    >
      <form className={styles.form} onSubmit={(e) => void submit(e)} noValidate>
        {editing ? null : <FieldChoice kind={party.kind} catalogue={catalogue} value={key} onChange={choose} />}
        {field?.hint && i18n.language.startsWith('vi') ? <p className={styles.hint}>{field.hint}</p> : null}
        {field?.key === CUSTOM_FIELD ? (
          <TextField label={t('parties.customLabel', 'Name of the field')} isRequired value={label} onChange={setLabel} />
        ) : null}
        {field?.shape === 'relation' ? (
          <PartyChoice label={t('parties.related', 'Person or organisation')} not={party.id} party={related} onChange={setRelated} />
        ) : null}
        {field ? (
          <div className={styles.pair}>
            {asked.map((member) => (
              <MemberField
                key={member}
                member={member}
                field={field}
                value={form[member]}
                onChange={(v) => setForm((f) => ({ ...f, [member]: v }))}
              />
            ))}
          </div>
        ) : null}
        {field ? (
          <DocumentChoice
            label={field.shape === 'document' ? t('parties.document', 'Document') : t('parties.evidence', 'Document that says so')}
            document={document}
            onChange={setDocument}
          />
        ) : null}
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </form>
    </Dialog>
  );
}

function FieldChoice({
  kind,
  catalogue,
  value,
  onChange,
}: {
  kind: PartyKind;
  catalogue: Catalogue;
  value: string | null;
  onChange: (key: string | null) => void;
}) {
  const { t } = useTranslation();
  const groups = new Map(catalogue.groups.map((g) => [g.key, catalogue.say(g)]));
  const items = catalogue.fields
    .filter((f) => f.kind === kind)
    .map((f) => ({ id: f.key, name: `${catalogue.say(f)} (${groups.get(f.group) ?? ''})` }));
  return (
    <ComboBox
      label={t('parties.field', 'Field')}
      placeholder={t('parties.fieldPlaceholder', 'Type to find a field')}
      defaultItems={items}
      selectedKey={value}
      onSelectionChange={(k) => onChange(k === null ? null : String(k))}
    >
      {(item) => <ComboBoxItem id={item.id}>{item.name}</ComboBoxItem>}
    </ComboBox>
  );
}

function MemberField({
  member,
  field,
  value,
  onChange,
}: {
  member: Member;
  field: Field;
  value: string;
  onChange: (value: string) => void;
}) {
  const { t } = useTranslation();
  const { shape } = field;
  const labels: Record<Member, string> = {
    value:
      shape === 'id'
        ? t('parties.members.idNumber', 'Number')
        : shape === 'relation'
          ? t('parties.members.capacity', 'Position or capacity')
          : shape === 'event'
            ? t('parties.members.description', 'Description')
            : t('parties.members.value', 'Value'),
    start:
      shape === 'id'
        ? t('parties.members.issued', 'Issued on')
        : shape === 'date'
          ? t('parties.members.date', 'Date')
          : t('parties.members.start', 'From'),
    end: shape === 'id' ? t('parties.members.expires', 'Expires on') : t('parties.members.end', 'Until'),
    place: t('parties.members.place', 'Place'),
    number: t('parties.members.number', 'Decision or certificate no.'),
    issuer: t('parties.members.issuer', 'Issued by'),
    note: t('parties.members.note', 'Note'),
  };
  if (member === 'note') return <WikiField label={labels.note} value={value} onChange={onChange} />;
  return (
    <TextField
      label={labels[member]}
      value={value}
      onChange={onChange}
      multiline={member === 'value' && shape === 'event'}
      description={
        member === 'start'
          ? t('parties.members.dateHint', 'As precisely as known: 12/3/1948, 3/1948, 1948 or 29/1/2021 âm lịch')
          : undefined
      }
    />
  );
}
