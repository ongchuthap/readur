import { useTranslation } from 'react-i18next';
import { ListField } from './fields';
import { ScheduleFields } from './ScheduleFields';
import { errorText, type TypeFieldsProps } from './typeFields';
import { normalizeExtension, prefersAbsolutePath, type TypedValues } from './sourceFormModel';
import { UrlPreview } from './UrlPreview';
import styles from './SourceForm.module.css';

export interface CommonFieldsProps extends TypeFieldsProps {
  typed: TypedValues;
  onTyped: (typed: TypedValues) => void;
}

/** Folders, file types and the schedule of a connection to files. */
export function CommonFields({ form, set, errors, typed, onTyped }: CommonFieldsProps) {
  const { t } = useTranslation();
  const type = form.source_type;

  const folderCopy =
    type === 's3'
      ? {
          label: t('intake.form.folders.s3', 'Object prefixes to monitor'),
          hint: t('intake.form.folders.s3Hint', 'Object prefixes (like folders) to scan for files.'),
          placeholder: 'documents/',
        }
      : type === 'local_folder'
        ? {
            label: t('intake.form.folders.local', 'Directories to monitor'),
            hint: t('intake.form.folders.localHint', 'Local directories to scan. Use absolute paths.'),
            placeholder: '/home/user/Documents',
          }
        : {
            label: t('intake.form.folders.webdav', 'Folders to monitor'),
            hint: t('intake.form.folders.webdavHint', 'Folders to scan for files. Use absolute paths starting with “/”.'),
            placeholder: '/Documents',
          };

  const autoHint =
    type === 's3'
      ? t('intake.form.schedule.autoHintS3', 'Check for new objects on a schedule')
      : type === 'local_folder'
        ? t('intake.form.schedule.autoHintLocal', 'Scan for new files on a schedule')
        : t('intake.form.schedule.autoHint', 'Sync files on a schedule');

  return (
    <>
      <fieldset className={styles.group}>
        <legend className={styles.legend}>{t('intake.form.folders.title', 'What to watch')}</legend>
        <ListField
          label={folderCopy.label}
          description={folderCopy.hint}
          placeholder={folderCopy.placeholder}
          items={form.watch_folders}
          onChange={(watch_folders) => set({ watch_folders })}
          draft={typed.watch_folders}
          onDraftChange={(watch_folders) => onTyped({ ...typed, watch_folders })}
          advise={(value) =>
            prefersAbsolutePath(type) && !value.startsWith('/')
              ? t('intake.form.relativeWarning', '“{{value}}” is a relative path. Absolute paths starting with “/” are recommended.', { value })
              : null
          }
          listError={errorText(t, errors.watch_folders)}
        />
        <UrlPreview form={form} />
        <ListField
          label={t('intake.form.extensions.label', 'File extensions')}
          description={
            type === 'local_folder'
              ? t('intake.form.extensions.hintLocal', 'File types to monitor and process with OCR.')
              : t('intake.form.extensions.hint', 'File types to sync and process with OCR.')
          }
          placeholder="docx"
          items={form.file_extensions}
          onChange={(file_extensions) => set({ file_extensions })}
          draft={typed.file_extensions}
          onDraftChange={(file_extensions) => onTyped({ ...typed, file_extensions })}
          normalize={normalizeExtension}
        />
      </fieldset>

      <ScheduleFields form={form} set={set} errors={errors} autoHint={autoHint} />
    </>
  );
}
