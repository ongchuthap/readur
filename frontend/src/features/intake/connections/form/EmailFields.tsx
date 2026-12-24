import { useTranslation } from 'react-i18next';
import { Checkbox, Notice, Select, SelectItem, Switch, TextField } from '../../../../ui';
import type { EmailAfterImport, EmailEncryption } from '../../../../types/generated';
import { ChoiceField, IntervalField, ListField } from './fields';
import {
  MAX_AGE_DAYS,
  MAX_IMAGE_KB,
  withEncryption,
  type EmailErrors,
  type EmailField,
  type EmailFormData,
  type EmailListKey,
} from '../../../../lib/emailForm';
import { ScheduleFields } from './ScheduleFields';
import type { TypedValues } from './sourceFormModel';
import { errorText, useSecretHints, type TypeFieldsProps } from './typeFields';
import styles from './SourceForm.module.css';

export interface EmailFieldsProps extends TypeFieldsProps {
  typed: TypedValues;
  onTyped: (typed: TypedValues) => void;
  /** The folders of the mailbox, once a connection test has listed them. */
  mailFolders: string[];
}

function useEmailErrors(errors: EmailErrors = {}) {
  const { t } = useTranslation();
  const text = (key: EmailField) => {
    switch (errors[key]) {
      case 'required':
        return t('intake.form.errors.required', 'Required');
      case 'host':
        return t('emailSource.errors.host', 'Enter only the server name, such as imap.example.com');
      case 'range':
        return key === 'port'
          ? t('emailSource.errors.port', 'Enter a port between 1 and 65535')
          : t('emailSource.errors.range', 'Enter a whole number between 0 and {{max}}', {
              max: key === 'max_age_days' ? MAX_AGE_DAYS : MAX_IMAGE_KB,
            });
      case 'sameFolder':
        return t('emailSource.errors.sameFolder', 'Choose a folder that is not read itself');
      default:
        return undefined;
    }
  };
  return text;
}

/** Everything about a mailbox: how to sign in, what to take and what happens to the message. */
export function EmailFields(props: EmailFieldsProps) {
  const { form, set, errors } = props;
  const { t } = useTranslation();
  const setEmail = (patch: Partial<EmailFormData>) => set({ email: { ...form.email, ...patch } });
  return (
    <>
      <MailServer {...props} setEmail={setEmail} />
      <WhatToTake {...props} setEmail={setEmail} />
      <AfterTaking {...props} setEmail={setEmail} />
      <ScheduleFields
        form={form}
        set={set}
        errors={errors}
        autoHint={t('emailSource.scheduleHint', 'Look for new mail on a schedule')}
      />
    </>
  );
}

type PartProps = EmailFieldsProps & { setEmail: (patch: Partial<EmailFormData>) => void };

function MailServer({ form, set, setEmail, errors, stored }: PartProps) {
  const { t } = useTranslation();
  const error = useEmailErrors(errors.email);
  const { email } = form;
  const secretHints = useSecretHints(
    stored,
    Boolean(stored?.password),
    t('sources.form.passwordStored', 'A password is stored for this source'),
  );
  const passwordMissing = errorText(t, errors.password);
  return (
    <fieldset className={styles.group}>
      <legend className={styles.legend}>{t('emailSource.server', 'Mail server (IMAP)')}</legend>
      <div className={styles.pair}>
        <TextField
          label={t('emailSource.host', 'Server')}
          value={email.host}
          onChange={(host) => setEmail({ host })}
          placeholder="imap.example.com"
          autoComplete="off"
          isRequired
          isInvalid={Boolean(error('host'))}
          errorMessage={error('host')}
        />
        <IntervalField
          label={t('emailSource.port', 'Port')}
          value={email.port}
          onChange={(port) => setEmail({ port })}
          errorMessage={error('port')}
        />
      </div>
      <Select
        label={t('emailSource.encryption', 'Encryption')}
        selectedKey={email.encryption}
        onSelectionChange={(key) => setEmail(withEncryption(email, key as EmailEncryption))}
      >
        <SelectItem id="tls">{t('emailSource.tls', 'TLS, usually port 993')}</SelectItem>
        <SelectItem id="starttls">{t('emailSource.starttls', 'STARTTLS, usually port 143')}</SelectItem>
        <SelectItem id="none">{t('emailSource.none', 'None')}</SelectItem>
      </Select>
      {email.encryption === 'none' ? (
        <Notice tone="warning" title={t('emailSource.noneTitle', 'Your password is sent in the clear')}>
          {t('emailSource.noneHint', 'Anyone on the way can read it, and your mail. Use this only for a mail server in your own network.')}
        </Notice>
      ) : null}
      <div className={styles.pair}>
        <TextField
          label={t('intake.form.webdav.username', 'Username')}
          value={form.username}
          onChange={(username) => set({ username })}
          placeholder="name@example.com"
          autoComplete="username"
          isRequired
          isInvalid={Boolean(errors.username)}
          errorMessage={errorText(t, errors.username)}
        />
        <TextField
          label={t('intake.form.webdav.password', 'Password')}
          type="password"
          value={form.password}
          onChange={(password) => set({ password })}
          autoComplete="new-password"
          isRequired={!stored?.password}
          {...secretHints}
          isInvalid={Boolean(passwordMissing)}
          errorMessage={passwordMissing}
        />
      </div>
      <Notice live="off" title={t('emailSource.appPasswordTitle', 'You may need an app password')}>
        {t(
          'emailSource.appPasswordHint',
          'Gmail, iCloud, Yahoo and Fastmail only take a password made for one app. You create it in the security settings of your mail account. Outlook.com and Microsoft 365 no longer allow passwords, so they do not work here.',
        )}
      </Notice>
    </fieldset>
  );
}

function WhatToTake({ form, set, setEmail, errors, typed, onTyped, mailFolders }: PartProps) {
  const { t } = useTranslation();
  const error = useEmailErrors(errors.email);
  const { email } = form;
  const list = (key: EmailListKey) => ({
    items: email[key],
    onChange: (items: string[]) => setEmail({ [key]: items }),
    draft: typed[key],
    onDraftChange: (draft: string) => onTyped({ ...typed, [key]: draft }),
  });
  return (
    <fieldset className={styles.group}>
      <legend className={styles.legend}>{t('emailSource.what', 'What to take')}</legend>
      {mailFolders.length > 0 ? (
        <FolderChoice
          folders={mailFolders}
          chosen={form.watch_folders}
          onChange={(watch_folders) => set({ watch_folders })}
          error={errorText(t, errors.watch_folders)}
        />
      ) : (
        <ListField
          label={t('emailSource.folders', 'Mail folders')}
          description={t('emailSource.foldersHint', 'Test the connection to choose from the folders of the mailbox.')}
          placeholder="INBOX"
          items={form.watch_folders}
          onChange={(watch_folders) => set({ watch_folders })}
          draft={typed.watch_folders}
          onDraftChange={(watch_folders) => onTyped({ ...typed, watch_folders })}
          listError={errorText(t, errors.watch_folders)}
        />
      )}
      <ListField
        label={t('emailSource.from', 'Only from these senders')}
        description={t('emailSource.fromHint', 'Part of a name or address. Leave empty for everybody.')}
        placeholder="billing@example.com"
        {...list('from_contains')}
      />
      <ListField
        label={t('emailSource.subject', 'Only with these words in the subject')}
        description={t('emailSource.subjectHint', 'One of them is enough. Accents and capitals do not matter.')}
        placeholder={t('emailSource.subjectExample', 'invoice')}
        {...list('subject_contains')}
      />
      <ListField
        label={t('emailSource.files', 'Only files named')}
        description={t('emailSource.filesHint', '* stands for any text. Leave empty for every type Readur keeps.')}
        placeholder="*.pdf"
        {...list('file_patterns')}
      />
      <ListField
        label={t('emailSource.exclude', 'Never files named')}
        placeholder="*.ics"
        {...list('exclude_patterns')}
      />
      <div className={styles.pair}>
        <IntervalField
          label={t('emailSource.age', 'Look back at first (days)')}
          description={t('emailSource.ageHint', 'Later syncs go on from there. 0 reads the whole mailbox.')}
          value={email.max_age_days}
          onChange={(max_age_days) => setEmail({ max_age_days })}
          errorMessage={error('max_age_days')}
        />
        <IntervalField
          label={t('emailSource.minImage', 'Smallest picture (KB)')}
          description={t('emailSource.minImageHint', 'Smaller ones are mostly icons.')}
          value={email.min_image_kb}
          onChange={(min_image_kb) => setEmail({ min_image_kb })}
          errorMessage={error('min_image_kb')}
        />
      </div>
      <Switch
        label={t('emailSource.inline', 'Also take pictures in the text')}
        description={t('emailSource.inlineHint', 'Mostly logos and signatures')}
        isSelected={email.inline_images}
        onChange={(inline_images) => setEmail({ inline_images })}
      />
    </fieldset>
  );
}

function FolderChoice({
  folders,
  chosen,
  onChange,
  error,
}: {
  folders: string[];
  chosen: string[];
  onChange: (chosen: string[]) => void;
  error?: string;
}) {
  const { t } = useTranslation();
  // A folder that is set but no longer there stays visible, so that it can be taken off.
  const shown = [...folders, ...chosen.filter((folder) => !folders.includes(folder))];
  const label = t('emailSource.folders', 'Mail folders');
  return (
    <div className={styles.listField}>
      <span className={styles.legend}>{label}</span>
      <div role="group" aria-label={label} className={styles.folderChoice}>
        {shown.map((folder) => (
          <Checkbox
            key={folder}
            label={folder}
            isSelected={chosen.includes(folder)}
            onChange={(on) => onChange(on ? [...chosen, folder] : chosen.filter((f) => f !== folder))}
          />
        ))}
      </div>
      {error ? <Notice tone="danger" title={error} /> : null}
    </div>
  );
}

function AfterTaking({ form, setEmail, errors, mailFolders }: PartProps) {
  const { t } = useTranslation();
  const error = useEmailErrors(errors.email);
  const { email } = form;
  const label = t('emailSource.moveTo', 'Move to folder');
  const targets = mailFolders.filter((folder) => !form.watch_folders.includes(folder));
  return (
    <fieldset className={styles.group}>
      <legend className={styles.legend}>{t('emailSource.after', 'Afterwards')}</legend>
      <ChoiceField<EmailAfterImport>
        label={t('emailSource.afterLabel', 'Messages whose files were taken')}
        value={email.after_import}
        onChange={(after_import) => setEmail({ after_import })}
        options={[
          { value: 'nothing', label: t('emailSource.nothing', 'Leave as they are') },
          { value: 'mark_read', label: t('emailSource.markRead', 'Mark as read') },
          { value: 'move', label: t('emailSource.move', 'Move to a folder') },
        ]}
      />
      {email.after_import !== 'move' ? null : targets.length > 0 ? (
        <Select
          label={label}
          selectedKey={targets.includes(email.move_to_folder) ? email.move_to_folder : null}
          onSelectionChange={(folder) => setEmail({ move_to_folder: String(folder) })}
          isInvalid={Boolean(error('move_to_folder'))}
          errorMessage={error('move_to_folder')}
        >
          {targets.map((folder) => (
            <SelectItem key={folder} id={folder}>
              {folder}
            </SelectItem>
          ))}
        </Select>
      ) : (
        <TextField
          label={label}
          description={t('emailSource.moveToHint', 'A folder that is already in the mailbox')}
          value={email.move_to_folder}
          onChange={(move_to_folder) => setEmail({ move_to_folder })}
          isRequired
          isInvalid={Boolean(error('move_to_folder'))}
          errorMessage={error('move_to_folder')}
        />
      )}
      <p className={styles.hint}>{t('emailSource.neverDeleted', 'Readur never deletes messages.')}</p>
    </fieldset>
  );
}
