import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSearchParams } from 'react-router-dom';
import { ruleService, type Rule } from '../../../services/api';
import { Button, Dialog, EmptyState, Skeleton, useToast } from '../../../ui';
import { Add, Notifications } from '../../../ui/icons';
import { useGroups } from '../../groups';
import { NO_FILTERS, parseQuery, patched, type LibraryQuery } from '../../library/urlState';
import { useFacets } from '../../library/useLibraryData';
import { fromSaved } from '../../savedFilters';
import { Notice } from '../shared/Notice';
import shared from '../shared/shared.module.css';
import { RuleEditor, type RuleDraft } from './RuleEditor';
import { RuleItem } from './RuleItem';
import { useRules } from './useRules';
import styles from './Rules.module.css';

const emptyDraft = (query: LibraryQuery): RuleDraft => ({ name: '', query, actions: {} });

/** The rule most people start with. */
const REMIND_DAYS = 7;

/**
 * Rules: what happens by itself to documents that match. The Library sends its filters here as
 * its own URL parameters, with `new` beside them.
 */
export default function RulesSection() {
  const { t } = useTranslation();
  const toast = useToast();
  const { rules, failed, reload, watch } = useRules();
  const facets = useFacets();
  const groups = useGroups() ?? [];
  const [params, setParams] = useSearchParams();
  const [draft, setDraft] = useState<RuleDraft | null>(() =>
    params.has('new') ? emptyDraft(parseQuery(params)) : null,
  );
  const [toDelete, setToDelete] = useState<Rule | null>(null);
  const [busy, setBusy] = useState(false);

  const closeEditor = () => {
    setDraft(null);
    if (params.has('new')) setParams({}, { replace: true });
  };

  const attempt = async (action: () => Promise<unknown>, failure: string) => {
    setBusy(true);
    try {
      await action();
      watch();
      return true;
    } catch {
      toast.show({ title: failure, tone: 'danger' });
      return false;
    } finally {
      setBusy(false);
    }
  };

  const onAction = (rule: Rule) => (action: 'edit' | 'run' | 'delete') => {
    if (action === 'delete') return setToDelete(rule);
    if (action === 'edit') {
      return setDraft({ rule, name: rule.name, query: fromSaved(rule.query), actions: rule.actions });
    }
    void attempt(() => ruleService.run(rule.id), t('rules.runFailed', 'Could not run the rule'));
  };

  const remove = async () => {
    if (!toDelete) return;
    const done = await attempt(
      () => ruleService.delete(toDelete.id),
      t('rules.deleteFailed', 'Could not delete the rule'),
    );
    if (done) setToDelete(null);
  };

  const add = () => setDraft(emptyDraft(parseQuery(new URLSearchParams())));
  const remind = () =>
    setDraft({
      name: t('rules.remindName', { count: REMIND_DAYS, defaultValue: 'Due within {{count}} days' }),
      query: patched(parseQuery(new URLSearchParams()), { ...NO_FILTERS, dueWithin: REMIND_DAYS }),
      actions: { notify: true },
    });

  return (
    <div className={shared.stack}>
      <div className={shared.sectionHead}>
        <p className={shared.sectionIntro}>
          {t(
            'rules.intro',
            'A rule adds labels, files in groups, names or tells you about documents that match. It does so once for each document, after it was read, so what you change afterwards stays.',
          )}
        </p>
        {rules?.length ? (
          <Button variant="primary" icon={<Add fontSize="inherit" />} onPress={add}>
            {t('rules.add', 'Add rule')}
          </Button>
        ) : null}
      </div>

      {failed ? (
        <Notice
          tone="danger"
          action={
            <Button size="sm" variant="ghost" onPress={() => void reload()}>
              {t('common.actions.retry', 'Retry')}
            </Button>
          }
        >
          {t('rules.loadFailed', 'Could not load the rules')}
        </Notice>
      ) : null}

      {rules === null && !failed ? <Skeleton lines={4} label={t('common.status.loading', 'Loading...')} /> : null}

      {rules?.length ? (
        <ul className={styles.list} aria-label={t('settings.sections.rules', 'Rules')}>
          {rules.map((rule) => (
            <RuleItem
              key={rule.id}
              rule={rule}
              facets={facets}
              groups={groups}
              onSwitch={(enabled) =>
                void attempt(
                  () => ruleService.update(rule.id, { enabled }),
                  t('rules.saveFailed', 'Could not save the rule'),
                )
              }
              onAction={onAction(rule)}
            />
          ))}
        </ul>
      ) : null}

      {rules?.length === 0 ? (
        <EmptyState
          headingAs="h3"
          title={t('rules.empty', 'No rules yet')}
          description={t(
            'rules.emptyBody',
            'For example: label every invoice, file what a certain office sends in one group, or be told a week before something is due.',
          )}
          action={
            <span className={shared.row}>
              <Button variant="primary" icon={<Add fontSize="inherit" />} onPress={add}>
                {t('rules.add', 'Add rule')}
              </Button>
              <Button icon={<Notifications fontSize="inherit" />} onPress={remind}>
                {t('rules.remind', 'Remind me of deadlines')}
              </Button>
            </span>
          }
        />
      ) : null}

      {draft ? (
        <RuleEditor
          draft={draft}
          facets={facets}
          groups={groups}
          onClose={closeEditor}
          onSaved={() => {
            closeEditor();
            watch();
          }}
        />
      ) : null}

      <Dialog
        role="alertdialog"
        size="sm"
        isOpen={toDelete !== null}
        onOpenChange={(open) => !open && !busy && setToDelete(null)}
        title={t('rules.deleteTitle', { name: toDelete?.name, defaultValue: 'Delete “{{name}}”?' })}
        actions={
          <>
            <Button variant="ghost" onPress={() => setToDelete(null)} isDisabled={busy}>
              {t('common.actions.cancel')}
            </Button>
            <Button variant="danger-solid" onPress={() => void remove()} isPending={busy}>
              {t('common.actions.delete')}
            </Button>
          </>
        }
      >
        {t('rules.deleteBody', 'Labels, groups and names it gave to documents stay as they are.')}
      </Dialog>
    </div>
  );
}
