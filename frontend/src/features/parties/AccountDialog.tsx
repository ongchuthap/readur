import { useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService, type FactChanges } from '../../services/api';
import type { AccountDetails, FactDocument, Login, LoginRole, PartyFact, PartyRecord, PartyRef, Service } from '../../types/generated';
import { Button, Checkbox, Dialog, Notice, Select, SelectItem, TextField } from '../../ui';
import { ExpandLess, ExpandMore } from '../../ui/icons';
import { useAccountWords, useSaveError } from './accountWords';
import { DocumentChoice, PartyChoice } from './choices';
import { notifyPartiesChanged } from './events';
import { ServicePicker, type Picked } from './ServicePicker';
import type { Services } from './services';
import own from './Accounts.module.css';
import styles from './Parties.module.css';

const ROLES: readonly LoginRole[] = ['login', 'recovery', 'second_factor'];
/** The choice that says nothing. */
const UNSAID = 'unsaid';

type Text = 'value' | 'provider' | 'start' | 'end' | 'place' | 'note';
type Detail = 'holder' | 'display_name' | 'link' | 'recovery_hint' | 'vault_ref';
interface Form extends Record<Text | Detail, string>, Pick<AccountDetails, 'state' | 'two_factor' | 'after_death'> {
  service: Service | null;
  logins: readonly Login[];
  keeper: PartyRef | null;
  document: FactDocument | null;
}

const EMPTY: Form = {
  service: null,
  provider: '',
  value: '',
  start: '',
  end: '',
  place: '',
  note: '',
  holder: '',
  display_name: '',
  link: '',
  recovery_hint: '',
  vault_ref: '',
  logins: [],
  keeper: null,
  document: null,
};

/** What choosing a service, or pasting a link of it, says; what was written before stays otherwise. */
const choose = (form: Form, { service, provider, read }: Picked): Form => ({
  ...form,
  service,
  provider,
  value: read?.identifier ?? form.value,
  holder: read?.holder ?? form.holder,
  display_name: read?.display_name ?? form.display_name,
  link: (read?.problem === 'short_link' ? read.url : null) ?? form.link,
});

const recorded = (fact: PartyFact, services: Services): Form => ({
  ...EMPTY,
  ...fact.details,
  service: services.find(fact.service) ?? null,
  provider: fact.issuer ?? '',
  value: fact.identifier ?? fact.value,
  start: fact.start ?? '',
  end: fact.end ?? '',
  place: fact.place ?? '',
  note: fact.note ?? '',
  logins: fact.logins.map(({ fact_id, role }) => ({ fact_id, role })),
  keeper: fact.related,
  document: fact.document,
});

function changes(form: Form): FactChanges {
  const said = (text: string) => text.trim() || null;
  return {
    service: form.service?.key ?? null,
    issuer: said(form.provider),
    value: said(form.value),
    start: said(form.start),
    end: said(form.end),
    place: said(form.place),
    note: said(form.note),
    related_party_id: form.keeper?.id ?? null,
    document_id: form.document?.id ?? null,
    logins: [...form.logins],
    details: {
      holder: said(form.holder),
      display_name: said(form.display_name),
      link: said(form.link),
      recovery_hint: said(form.recovery_hint),
      vault_ref: said(form.vault_ref),
      state: form.state ?? null,
      two_factor: form.two_factor ?? null,
      after_death: form.after_death ?? null,
    },
  };
}

/** Without the members that hold nothing. */
const filled = <T extends object>(from: T) =>
  Object.fromEntries(Object.entries(from).filter(([, v]) => v !== null && !(Array.isArray(v) && v.length === 0)));

export interface AccountDialogProps {
  isOpen: boolean;
  onClose: () => void;
  record: PartyRecord;
  services: Services;
  /** The account being changed, unmasked; null to record a new one. */
  editing: PartyFact | null;
  /** The field of the catalogue it was asked for from. */
  field?: string | null;
}

/** Records or changes an account with an online service, a bank or a utility. Give it another `key` each time it opens. */
export function AccountDialog({ isOpen, onClose, record, services, editing, field = null }: AccountDialogProps) {
  const { t } = useTranslation();
  const saveError = useSaveError({ isAccount: true });
  const [form, setForm] = useState<Form>(() => (editing ? recorded(editing, services) : EMPTY));
  const [isPicking, setIsPicking] = useState(!editing);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const isComplete =
    [form.value, form.link, form.display_name, form.note].some((text) => text.trim()) && (!!form.service || !!form.provider.trim());

  const save = async (another: boolean) => {
    if (!isComplete || saving) return;
    const said = changes(form);
    setSaving(true);
    setError(null);
    try {
      if (editing) await partyService.updateFact(editing.id, said);
      else await partyService.addFact(record.id, { ...filled({ ...said, details: filled(said.details ?? {}) }), field: 'account' });
      notifyPartiesChanged();
      if (another) {
        setForm(EMPTY);
        setIsPicking(true);
      } else onClose();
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
      title={editing ? t('accounts.edit', 'Edit account') : t('accounts.add', 'Add account')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          {!isPicking && !editing ? (
            <Button onPress={() => void save(true)} isDisabled={!isComplete || saving}>
              {t('accounts.saveMore', 'Save and add another')}
            </Button>
          ) : null}
          {isPicking ? null : (
            <Button variant="primary" onPress={() => void save(false)} isPending={saving} isDisabled={!isComplete}>
              {t('common.actions.save')}
            </Button>
          )}
        </>
      }
    >
      {isPicking ? (
        <ServicePicker
          kind={record.kind}
          field={field}
          services={services}
          onPick={(picked) => {
            setError(null);
            setForm(choose(form, picked));
            setIsPicking(false);
          }}
        />
      ) : (
        <AccountForm
          form={form}
          onChange={(more) => setForm((f) => ({ ...f, ...more }))}
          onOther={() => setIsPicking(true)}
          onSubmit={() => void save(false)}
          record={record}
          services={services}
          error={error}
        />
      )}
    </Dialog>
  );
}

interface AccountFormProps {
  form: Form;
  onChange: (more: Partial<Form>) => void;
  onOther: () => void;
  onSubmit: () => void;
  record: PartyRecord;
  services: Services;
  error: string | null;
}

function AccountForm({ form, onChange, onOther, onSubmit, record, services, error }: AccountFormProps) {
  const { t, i18n } = useTranslation();
  const { service } = form;
  const field = services.categoryOf(service)?.field;
  const isBank = field === 'bank_account';
  const isSocial = field === 'messaging' || field === 'social_profile';
  const hasMore = !!(
    form.state ||
    form.two_factor ||
    form.after_death ||
    form.recovery_hint ||
    form.vault_ref ||
    form.link ||
    form.start ||
    form.end ||
    form.note ||
    form.keeper ||
    form.document
  );
  const [isOpen, setIsOpen] = useState(hasMore);
  const text = (key: Text | Detail) => ({ value: form[key], onChange: (value: string) => onChange({ [key]: value }) });
  const isNamed = !service || service.generic;

  return (
    <form
      className={styles.form}
      noValidate
      onSubmit={(event: FormEvent) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <div className={own.chosen}>
        {services.mark(service ?? undefined)}
        <span className={own.foundWords}>
          <span className={own.serviceName}>{service?.name ?? form.provider}</span>
          {service?.closed ? <span className={styles.hint}>{t('accounts.gone', 'This service no longer runs')}</span> : null}
        </span>
        <Button size="sm" variant="ghost" onPress={onOther}>
          {t('parties.change', 'Change')}
        </Button>
      </div>
      {isNamed ? <TextField label={t('accounts.provider', 'Name of the service')} {...text('provider')} /> : null}
      <TextField
        label={service ? services.identifiedBy(service) : t('accounts.identifier', 'Number or user name')}
        description={service?.hint && i18n.language.startsWith('vi') ? service.hint : undefined}
        autoFocus={!form.value}
        {...text('value')}
      />
      {isBank ? (
        <div className={styles.pair}>
          <TextField label={t('accounts.holder', 'Name of the holder')} {...text('holder')} />
          <TextField label={t('accounts.branch', 'Branch')} {...text('place')} />
        </div>
      ) : null}
      {isSocial ? <TextField label={t('accounts.displayName', 'Name it shows')} {...text('display_name')} /> : null}
      <Logins form={form} onChange={onChange} record={record} />
      <Button
        size="sm"
        variant="ghost"
        className={own.more}
        icon={isOpen ? <ExpandLess fontSize="inherit" /> : <ExpandMore fontSize="inherit" />}
        aria-expanded={isOpen}
        onPress={() => setIsOpen(!isOpen)}
      >
        {t('accounts.more', 'More details')}
      </Button>
      {isOpen ? <MoreDetails form={form} onChange={onChange} text={text} record={record} isBank={isBank} /> : null}
      {error ? <Notice tone="danger">{error}</Notice> : null}
    </form>
  );
}

/** Which of the recorded numbers and emails open it. */
function Logins({ form, onChange, record }: Pick<AccountFormProps, 'form' | 'onChange' | 'record'>) {
  const { t } = useTranslation();
  const { role: names } = useAccountWords();
  const contacts = record.facts.filter((f) => ['phone', 'email'].includes(f.field) && f.status === 'accepted');
  if (contacts.length === 0) return null;
  return (
    <fieldset className={own.logins}>
      <legend className={own.legend}>{t('accounts.logins', 'Which number or email opens it')}</legend>
      {contacts.map((contact) => (
        <div key={contact.id} role="group" aria-label={contact.value} className={own.login}>
          <span className={own.contact}>{contact.value}</span>
          <span className={own.roles}>
            {ROLES.map((role) => {
              const isIt = (login: Login) => login.fact_id === contact.id && login.role === role;
              return (
                <Checkbox
                  key={role}
                  label={names[role]}
                  isSelected={form.logins.some(isIt)}
                  onChange={(on) =>
                    onChange({
                      logins: on ? [...form.logins, { fact_id: contact.id, role }] : form.logins.filter((login) => !isIt(login)),
                    })
                  }
                />
              );
            })}
          </span>
        </div>
      ))}
    </fieldset>
  );
}

interface MoreDetailsProps extends Pick<AccountFormProps, 'form' | 'onChange' | 'record'> {
  text: (key: Text | Detail) => { value: string; onChange: (value: string) => void };
  isBank: boolean;
}

function MoreDetails({ form, onChange, text, record, isBank }: MoreDetailsProps) {
  const { t } = useTranslation();
  const words = useAccountWords();
  return (
    <>
      <div className={styles.pair}>
        <Answer
          label={t('accounts.stateLabel', 'State')}
          answers={words.state}
          value={form.state}
          onChange={(state) => onChange({ state })}
        />
        <Answer
          label={t('accounts.twoFactorLabel', 'Second step when signing in')}
          answers={words.twoFactor}
          value={form.two_factor}
          onChange={(two_factor) => onChange({ two_factor })}
        />
        <TextField label={t('accounts.opened', 'Opened on')} {...text('start')} />
        <TextField label={t('accounts.closed', 'Closed on')} {...text('end')} />
      </div>
      <TextField
        label={t('accounts.vault', 'Where its password is kept')}
        description={t('accounts.vaultHint', 'The place only, never the password: “KeePass, Family, Zalo”.')}
        {...text('vault_ref')}
      />
      <TextField label={t('accounts.recovery', 'How to get back in')} {...text('recovery_hint')} />
      {record.kind === 'person' ? (
        <Answer
          label={t('accounts.afterDeathLabel', 'After death')}
          answers={words.afterDeath}
          value={form.after_death}
          onChange={(after_death) => onChange({ after_death })}
        />
      ) : null}
      <TextField label={t('accounts.link', 'Link')} type="url" {...text('link')} />
      {isBank ? null : <TextField label={t('accounts.place', 'Where')} {...text('place')} />}
      <TextField label={t('parties.members.note', 'Note')} multiline {...text('note')} />
      <PartyChoice
        label={t('accounts.keeper', 'Who looks after it')}
        not={record.id}
        party={form.keeper}
        onChange={(keeper) => onChange({ keeper })}
      />
      <DocumentChoice
        label={t('parties.evidence', 'Document that says so')}
        document={form.document}
        onChange={(document) => onChange({ document })}
      />
    </>
  );
}

interface AnswerProps<K extends string> {
  label: string;
  answers: Record<K, string>;
  value: K | undefined;
  onChange: (value: K | undefined) => void;
}

function Answer<K extends string>({ label, answers, value, onChange }: AnswerProps<K>) {
  const { t } = useTranslation();
  const keys = Object.keys(answers) as K[];
  return (
    <Select label={label} selectedKey={value ?? UNSAID} onSelectionChange={(key) => onChange(keys.find((k) => k === key))}>
      <SelectItem id={UNSAID}>{t('accounts.unsaid', 'Not recorded')}</SelectItem>
      {keys.map((key) => (
        <SelectItem key={key} id={key}>
          {answers[key]}
        </SelectItem>
      ))}
    </Select>
  );
}
