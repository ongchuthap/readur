import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage } from '../../../services/api';
import { libraryCheckService, type LibraryCheck } from '../../../services/api/libraryCheck';
import { Button, Card, Checkbox, Notice, ProgressBar, Skeleton, useToast } from '../../../ui';
import { formatCount, formatRelative } from '../../intake/shared/format';
import { useIsAdmin } from '../shared/useIsAdmin';
import shared from '../shared/shared.module.css';
import { BrokenFiles } from './BrokenFiles';
import { LeftOverFiles } from './LeftOverFiles';
import { useLibraryCheck } from './useLibraryCheck';

/** Whether every stored file is there and undamaged: the last check, and what it found. */
export default function LibraryCheckSection() {
  const { t } = useTranslation();
  const toast = useToast();
  const isAdmin = useIsAdmin();
  const { check, findings, failed, running, reload } = useLibraryCheck();
  const [readEverything, setReadEverything] = useState(false);
  const [busy, setBusy] = useState(false);

  if (failed && !check) {
    return (
      <Notice
        tone="danger"
        title={t('libraryCheck.loadFailed', 'Could not load the last check')}
        action={
          <Button size="sm" variant="ghost" onPress={() => void reload()}>
            {t('common.actions.retry')}
          </Button>
        }
      />
    );
  }
  if (!check || !findings) return <Skeleton lines={4} label={t('common.status.loading', 'Loading...')} />;

  const ask = async (work: () => Promise<unknown>, failure: string) => {
    setBusy(true);
    try {
      await work();
      await reload();
    } catch (error) {
      toast.show({ title: failure, description: apiErrorMessage(error) ?? undefined, tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  const broken = [...findings.missing.findings, ...findings.damaged.findings];
  return (
    <div className={shared.stack}>
      <p className={shared.sectionIntro}>
        {t('libraryCheck.lead', 'Readur can check that the file of every document is there and is still the one that was added.')}
        {check.every_days > 0
          ? ` ${t('libraryCheck.every', {
              count: check.every_days,
              defaultValue: 'This happens by itself every {{count}} days.',
              defaultValue_one: 'This happens by itself every day.',
            })}`
          : null}
      </p>
      <Card>
        <div className={shared.stack}>
          <LastCheck check={check} />
          {isAdmin && !running && check.remote_storage ? (
            <Checkbox
              label={t('libraryCheck.readEverything', 'Also read every file in the bucket')}
              description={t('libraryCheck.readEverythingHint', 'Transfers the whole library. Otherwise only their presence and size are checked.')}
              isSelected={readEverything}
              onChange={setReadEverything}
            />
          ) : null}
          {isAdmin ? (
            <div className={shared.row}>
              {running ? (
                <Button
                  isPending={busy}
                  onPress={() => void ask(() => libraryCheckService.stop(), t('libraryCheck.stopFailed', 'Could not stop the check'))}
                >
                  {t('libraryCheck.stop', 'Stop')}
                </Button>
              ) : (
                <Button
                  variant="primary"
                  isPending={busy}
                  onPress={() =>
                    void ask(() => libraryCheckService.start(readEverything), t('libraryCheck.startFailed', 'Could not start the check'))
                  }
                >
                  {t('libraryCheck.start', 'Check now')}
                </Button>
              )}
            </div>
          ) : null}
        </div>
      </Card>
      {broken.length > 0 ? <BrokenFiles findings={broken} onChanged={reload} /> : null}
      {broken.length === 0 && check.run?.state === 'finished' ? (
        <Notice tone="ok" title={t('libraryCheck.allGood', 'Every file is there and undamaged')} />
      ) : null}
      {findings.left_over.total > 0 ? <LeftOverFiles findings={findings.left_over.findings} onChanged={reload} /> : null}
    </div>
  );
}

function LastCheck({ check }: { check: LibraryCheck }) {
  const { t, i18n } = useTranslation();
  const { run } = check;
  if (!run) return <span>{t('libraryCheck.never', 'Not checked yet')}</span>;
  const files = formatCount(run.files_checked, i18n.language);
  if (run.state === 'running') {
    const share = run.files_total > 0 ? (100 * run.files_checked) / run.files_total : 0;
    return (
      <>
        <ProgressBar label={t('libraryCheck.running', 'Checking the files')} value={Math.min(100, share)} />
        <span>
          {t('libraryCheck.progress', {
            checked: files,
            total: formatCount(run.files_total, i18n.language),
            defaultValue: '{{checked}} of {{total}} files',
          })}
        </span>
      </>
    );
  }
  const when = formatRelative(run.finished_at ?? run.started_at, i18n.language);
  const sentence = {
    finished: t('libraryCheck.finished', { when, files, defaultValue: 'Checked {{when}}: {{files}} files' }),
    stopped: t('libraryCheck.stopped', { when, files, defaultValue: 'Stopped {{when}} after {{files}} files' }),
    failed: t('libraryCheck.failed', { when, files, defaultValue: 'The last check, {{when}}, broke off after {{files}} files' }),
  }[run.state];
  return (
    <span>
      {sentence}
      {run.files_skipped > 0
        ? `. ${t('libraryCheck.skipped', {
            count: run.files_skipped,
            defaultValue: '{{count}} files gave no answer and were left out.',
            defaultValue_one: 'One file gave no answer and was left out.',
          })}`
        : null}
    </span>
  );
}
