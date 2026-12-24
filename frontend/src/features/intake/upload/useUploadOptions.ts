import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { api } from '../../../services/api';
import type { SettingsResponse } from '../../../types/generated';
import type { LabelData } from '../../labels/Label';
import { useUploads, type LanguageChoice } from './UploadProvider';
import { categoryOf, ErrorCodes, hasCode, serverMessage } from '../shared/errors';

type NewLabel = Omit<
  LabelData,
  'id' | 'created_at' | 'updated_at' | 'document_count' | 'source_count'
>;

/** Labels and OCR languages to apply to the next uploads, starting from the saved languages. */
export function useUploadOptions() {
  const { t } = useTranslation();
  const { labels, setLabels, languageChoice, chooseLanguages } = useUploads();
  const [availableLabels, setAvailableLabels] = useState<LabelData[]>([]);
  const [labelsLoading, setLabelsLoading] = useState(true);
  const [labelsError, setLabelsError] = useState<string | null>(null);
  const [saved, setSaved] = useState<LanguageChoice>({ languages: [], primary: '' });

  useEffect(() => {
    let alive = true;
    api
      .get<LabelData[]>('/labels?include_counts=false')
      .then((res) => {
        if (alive && Array.isArray(res?.data)) setAvailableLabels(res.data);
      })
      .catch((error) => {
        // Labels are optional for uploading, but say why the picker is empty.
        if (!alive) return;
        if (
          hasCode(error, ErrorCodes.USER_SESSION_EXPIRED) ||
          hasCode(error, ErrorCodes.USER_TOKEN_EXPIRED)
        ) {
          setLabelsError(t('intake.upload.errors.session', 'Your session expired. Sign in again.'));
        } else if (hasCode(error, ErrorCodes.USER_PERMISSION_DENIED)) {
          setLabelsError(t('intake.upload.labelsPermission', 'You are not allowed to see labels.'));
        } else if (categoryOf(error) === 'network') {
          setLabelsError(
            t(
              'intake.upload.labelsNetwork',
              'Labels could not be loaded because of a network error.',
            ),
          );
        } else {
          setLabelsError(
            t(
              'intake.upload.labelsFailed',
              'Labels could not be loaded. You can still upload without them.',
            ),
          );
        }
      })
      .finally(() => alive && setLabelsLoading(false));
    api
      .get<SettingsResponse>('/settings')
      .then(({ data }) => {
        if (!alive || !data?.preferred_languages?.length) return;
        setSaved({ languages: data.preferred_languages, primary: data.primary_language });
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  const createLabel = async (label: NewLabel): Promise<LabelData> => {
    try {
      const res = await api.post<LabelData>('/labels', label);
      setAvailableLabels((prev) => [...prev, res.data]);
      return res.data;
    } catch (error) {
      if (hasCode(error, ErrorCodes.LABEL_DUPLICATE_NAME))
        throw new Error(
          t('intake.upload.labelDuplicate', 'A label with this name already exists.'),
        );
      if (hasCode(error, ErrorCodes.LABEL_INVALID_NAME))
        throw new Error(t('intake.upload.labelInvalidName', 'That label name is not allowed.'));
      if (hasCode(error, ErrorCodes.LABEL_INVALID_COLOR))
        throw new Error(t('intake.upload.labelInvalidColor', 'That colour is not valid.'));
      if (hasCode(error, ErrorCodes.LABEL_MAX_LABELS_REACHED))
        throw new Error(t('intake.upload.labelMax', 'You have reached the label limit.'));
      throw new Error(
        serverMessage(error) ?? t('intake.upload.labelFailed', 'Could not create the label.'),
      );
    }
  };

  const changeLanguages = (next: string[], primary?: string) =>
    chooseLanguages({ languages: next, primary: primary ?? next[0] ?? '' });
  const { languages, primary } = languageChoice ?? saved;

  return {
    selectedLabels: labels,
    setSelectedLabels: setLabels,
    availableLabels,
    labelsLoading,
    labelsError,
    createLabel,
    languages,
    primaryLanguage: primary,
    changeLanguages,
  };
}
