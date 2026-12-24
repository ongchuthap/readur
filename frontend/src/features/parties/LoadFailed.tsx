import { useTranslation } from 'react-i18next';
import { Button, Notice } from '../../ui';

export function LoadFailed({ onRetry }: { onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <Notice
      tone="danger"
      title={t('parties.loadFailed', 'Could not load')}
      action={
        <Button size="sm" variant="ghost" onPress={onRetry}>
          {t('document.retry', 'Try again')}
        </Button>
      }
    />
  );
}
