import { useTranslation } from 'react-i18next';
import { Notice, sharedStyles } from '../shared/parts';
import { REJECTIONS_SHOWN } from './uploadConfig';
import type { RejectedFile } from './useUploadQueue';

/** Which files were not taken, and why. */
export function RejectedFiles({ files, maxFileSizeMb }: { files: RejectedFile[]; maxFileSizeMb: number }) {
  const { t } = useTranslation();
  if (files.length === 0) return null;
  const why: Record<RejectedFile['reason'], string> = {
    type: t('intake.upload.errors.format', 'This file type is not supported.'),
    size: t('intake.upload.errors.largerThan', 'Larger than {{size}} MB.', { size: maxFileSizeMb }),
    other: t('intake.upload.errors.unreadable', 'The file could not be read.'),
  };
  const more = files.length - REJECTIONS_SHOWN;
  return (
    <Notice tone="danger" live="alert" title={t('intake.upload.rejected', 'Some files were not added')}>
      <ul className={sharedStyles.plainList}>
        {files.slice(0, REJECTIONS_SHOWN).map((file, i) => (
          <li key={`${i}-${file.name}`}>
            {file.name}: {why[file.reason]}
          </li>
        ))}
        {more > 0 ? <li>{t('intake.lowConfidence.more', 'and {{count}} more', { count: more })}</li> : null}
      </ul>
    </Notice>
  );
}
