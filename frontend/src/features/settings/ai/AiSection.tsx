import { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { aiProviderService, apiErrorMessage, knowledgeService } from '../../../services/api';
import type { AiProviderResponse, AiProviderTest, AnalysisStatus } from '../../../types/generated';
import { Button, Card, Dialog, EmptyState, IconButton, Notice, OutcomeBar, Skeleton, StatusMark, useToast } from '../../../ui';
import { Add, Delete, Edit, Psychology } from '../../../ui/icons';
import shared from '../shared/shared.module.css';
import { ProviderDialog } from './ProviderDialog';
import styles from './Ai.module.css';

const STATUS_POLL_MS = 5_000;

/** The AI providers that analyse documents, and how far the analysis is. */
export default function AiSection() {
  const { t } = useTranslation();
  const [providers, setProviders] = useState<AiProviderResponse[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [editing, setEditing] = useState<AiProviderResponse | 'new' | null>(null);
  const [toDelete, setToDelete] = useState<AiProviderResponse | null>(null);

  const load = useCallback(async () => {
    try {
      setProviders((await aiProviderService.list()).data);
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  if (failed && !providers) {
    return (
      <Notice
        tone="danger"
        title={t('settings.ai.loadFailed', 'Could not load the AI providers')}
        action={
          <Button size="sm" variant="ghost" onPress={() => void load()}>
            {t('document.retry', 'Try again')}
          </Button>
        }
      />
    );
  }
  if (!providers) return <Skeleton lines={4} label={t('common.status.loading', 'Loading...')} />;

  const addButton = (
    <Button variant="primary" icon={<Add fontSize="inherit" />} onPress={() => setEditing('new')}>
      {t('settings.ai.add', 'Add provider')}
    </Button>
  );

  return (
    <div className={shared.stack}>
      <div className={shared.sectionHead}>
        <p className={shared.sectionIntro}>
          {t('settings.ai.intro', 'Once a document’s text is extracted, a model names it, describes it, adds labels and links it to related documents. The model can run on your own hardware or in the cloud.')}
        </p>
        {providers.length > 0 ? addButton : null}
      </div>
      {providers.length === 0 ? (
        <EmptyState
          headingAs="h3"
          icon={<Psychology fontSize="inherit" />}
          title={t('settings.ai.empty', 'No AI provider yet')}
          description={t('settings.ai.emptyHint', 'Documents are stored, read and searchable without one.')}
          action={addButton}
        />
      ) : (
        <ul className={styles.list} aria-label={t('settings.sections.ai', 'AI analysis')}>
          {providers.map((p) => (
            <ProviderCard key={p.id} provider={p} onEdit={() => setEditing(p)} onDelete={() => setToDelete(p)} />
          ))}
        </ul>
      )}
      {providers.some((p) => p.is_active) ? <Progress /> : null}
      <ProviderDialog
        isOpen={editing !== null}
        onClose={() => setEditing(null)}
        provider={editing === 'new' ? null : editing}
        onSaved={() => void load()}
      />
      <DeleteDialog provider={toDelete} onClose={() => setToDelete(null)} onDeleted={() => void load()} />
    </div>
  );
}

function ProviderCard({ provider, onEdit, onDelete }: { provider: AiProviderResponse; onEdit: () => void; onDelete: () => void }) {
  const { t } = useTranslation();
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState<AiProviderTest | null>(null);

  const test = async () => {
    setTesting(true);
    setResult(null);
    try {
      setResult((await aiProviderService.test(provider.id)).data);
    } catch (err) {
      setResult({ ok: false, message: apiErrorMessage(err) ?? t('settings.ai.testFailed', 'The test failed') });
    } finally {
      setTesting(false);
    }
  };

  return (
    <Card as="li" className={styles.card}>
      <div className={styles.head}>
        <div className={styles.names}>
          <h3 className={styles.name}>{provider.name}</h3>
          <span className={styles.model}>{provider.model}</span>
        </div>
        <StatusMark
          size="sm"
          state={provider.is_active ? 'healthy' : 'disabled'}
          label={provider.is_active ? t('settings.ai.inUse', 'In use') : t('settings.ai.notInUse', 'Not in use')}
        />
        <Button size="sm" isPending={testing} onPress={() => void test()}>
          {t('settings.ai.test', 'Test')}
        </Button>
        <IconButton size="sm" label={t('settings.ai.editNamed', { name: provider.name, defaultValue: 'Edit {{name}}' })} icon={<Edit fontSize="small" />} onPress={onEdit} />
        <IconButton size="sm" variant="danger" label={t('settings.ai.deleteNamed', { name: provider.name, defaultValue: 'Delete {{name}}' })} icon={<Delete fontSize="small" />} onPress={onDelete} />
      </div>
      {result ? (
        <Notice
          tone={result.ok ? 'ok' : 'danger'}
          title={result.ok ? t('settings.ai.testOk', 'The model read a sample invoice and named it:') : t('settings.ai.testFailed', 'The test failed')}
          onDismiss={() => setResult(null)}
        >
          {result.message}
        </Notice>
      ) : null}
    </Card>
  );
}

/** How many of the admin's own documents are analysed, and a way to do the rest. */
function Progress() {
  const { t } = useTranslation();
  const toast = useToast();
  const [status, setStatus] = useState<AnalysisStatus | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setStatus((await knowledgeService.status()).data);
    } catch {
      /* keep the last figures */
    }
  }, []);
  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(), STATUS_POLL_MS);
    return () => window.clearInterval(timer);
  }, [load]);

  if (!status) return null;
  const waiting = status.pending + status.processing;
  const left = status.never_analyzed + status.failed;

  const analyzeAll = async () => {
    setBusy(true);
    try {
      const { queued } = (await knowledgeService.analyzeAll()).data;
      toast.show({ title: t('settings.ai.queued', { count: queued, defaultValue: '{{count}} documents queued', defaultValue_one: '1 document queued' }), tone: 'success' });
      await load();
    } catch (err) {
      toast.show({ title: apiErrorMessage(err) ?? t('knowledge.analyzeFailed', 'Could not start the analysis'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card as="section" className={styles.card} aria-label={t('settings.ai.progress', 'Your documents')}>
      <div className={styles.head}>
        <h3 className={styles.name}>{t('settings.ai.progress', 'Your documents')}</h3>
        <span className={styles.spacer} />
        {left > 0 ? (
          <Button size="sm" isPending={busy} onPress={() => void analyzeAll()}>
            {t('settings.ai.analyzeAll', { count: left, defaultValue: 'Analyse {{count}} remaining', defaultValue_one: 'Analyse 1 remaining' })}
          </Button>
        ) : null}
      </div>
      <OutcomeBar
        label={t('settings.ai.progress', 'Your documents')}
        segments={[
          { id: 'done', label: t('settings.ai.done', 'Analysed'), value: status.completed, tone: 'ok' },
          { id: 'waiting', label: t('settings.ai.waiting', 'Waiting'), value: waiting, tone: 'accent' },
          { id: 'failed', label: t('settings.ai.failed', 'Failed'), value: status.failed, tone: 'danger' },
          { id: 'never', label: t('settings.ai.never', 'Not analysed'), value: status.never_analyzed, tone: 'neutral' },
        ]}
      />
    </Card>
  );
}

function DeleteDialog({ provider, onClose, onDeleted }: { provider: AiProviderResponse | null; onClose: () => void; onDeleted: () => void }) {
  const { t } = useTranslation();
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const remove = async () => {
    if (!provider) return;
    setBusy(true);
    try {
      await aiProviderService.delete(provider.id);
      onDeleted();
      onClose();
    } catch {
      toast.show({ title: t('settings.ai.deleteFailed', 'Could not delete the provider'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      role="alertdialog"
      size="sm"
      isOpen={provider !== null}
      onOpenChange={(open) => !open && !busy && onClose()}
      title={t('settings.ai.deleteNamed', { name: provider?.name ?? '', defaultValue: 'Delete {{name}}' })}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={busy}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="danger-solid" onPress={() => void remove()} isPending={busy}>
            {t('common.actions.delete')}
          </Button>
        </>
      }
    >
      {t('settings.ai.deleteBody', 'Its API key is deleted too. Everything it wrote about your documents stays.')}
    </Dialog>
  );
}
