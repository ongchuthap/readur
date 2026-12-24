import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import {
  apiErrorMessage,
  ruleService,
  type DocumentGroup,
  type Rule,
  type RuleActions,
  type RulePreview,
} from '../../../services/api';
import { Button, Checkbox, Dialog, FilterChip, Notice, TextField, useToast } from '../../../ui';
import { flattenGroups } from '../../groups';
import { FilterChips } from '../../library/FilterStrip';
import { LabelPanel } from '../../library/filterPanels';
import { hasFilters, isSearch, patched, type LibraryQuery } from '../../library/urlState';
import { summarize, type FilterFacets } from '../../library/useFilterChips';
import { toSaved } from '../../savedFilters';
import { templateProblem, VARIABLES, withVariable } from './template';
import styles from './Rules.module.css';

/** The preview waits until typing pauses. */
export const PREVIEW_DEBOUNCE_MS = 400;

export interface RuleDraft {
  /** The rule being changed; without it a new one is made. */
  rule?: Rule;
  name: string;
  query: LibraryQuery;
  actions: RuleActions;
}

interface RuleEditorProps {
  draft: RuleDraft;
  facets: FilterFacets;
  groups: readonly DocumentGroup[];
  onClose: () => void;
  onSaved: () => void;
}

/** What a rule finds and calls the documents now, for a condition that can be searched. */
function usePreview(query: LibraryQuery, rename: string, enabled: boolean): RulePreview | null {
  const [preview, setPreview] = useState<RulePreview | null>(null);
  const asked = useMemo(() => JSON.stringify({ query: toSaved(query), rename: rename.trim() || undefined }), [query, rename]);
  useEffect(() => {
    if (!enabled) {
      setPreview(null);
      return;
    }
    let live = true;
    const timer = setTimeout(() => {
      ruleService
        .preview(JSON.parse(asked))
        .then((res) => live && setPreview(res.data))
        .catch(() => live && setPreview(null));
    }, PREVIEW_DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [asked, enabled]);
  return preview;
}

/** Makes or changes a rule: which documents, and what is done to them. */
export function RuleEditor({ draft, facets, groups, onClose, onSaved }: RuleEditorProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const [name, setName] = useState(draft.name);
  const [query, setQuery] = useState(draft.query);
  const [actions, setActions] = useState<RuleActions>(draft.actions);
  // Deadlines and other days come nearer for documents that are here already, so such a rule is
  // for them too unless somebody says otherwise.
  const [chosen, setChosen] = useState<boolean | null>(draft.rule?.existing ?? null);
  const existing = chosen ?? query.dueWithin !== null;
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const rename = actions.rename ?? '';
  const problem = templateProblem(rename);
  const conditioned = isSearch(query) || hasFilters(query);
  const acts = Boolean(actions.label_ids?.length || actions.group_ids?.length || rename.trim() || actions.notify);
  const preview = usePreview(query, problem ? '' : rename, conditioned);
  const act = (patch: Partial<RuleActions>) => setActions((a) => ({ ...a, ...patch }));

  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    if (!name.trim() || !conditioned || !acts || problem || saving) return;
    setSaving(true);
    setError(null);
    const body = {
      name: name.trim(),
      query: toSaved(query),
      actions: { ...actions, rename: rename.trim() || undefined },
      existing,
    };
    try {
      await (draft.rule ? ruleService.update(draft.rule.id, body) : ruleService.create(body));
      toast.show({ title: t('rules.saved', 'Rule saved'), tone: 'success' });
      onSaved();
    } catch (err) {
      setError(apiErrorMessage(err) ?? t('rules.saveFailed', 'Could not save the rule'));
      setSaving(false);
    }
  };

  return (
    <Dialog
      isOpen
      size="lg"
      onOpenChange={(open) => !open && !saving && onClose()}
      title={draft.rule ? t('rules.edit', 'Edit rule') : t('rules.add', 'Add rule')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          <Button
            variant="primary"
            onPress={() => void submit()}
            isPending={saving}
            isDisabled={!name.trim() || !conditioned || !acts || problem !== null}
          >
            {t('common.actions.save')}
          </Button>
        </>
      }
    >
      <form className={styles.form} onSubmit={(e) => void submit(e)} noValidate>
        <TextField label={t('savedFilters.name', 'Name')} value={name} onChange={setName} maxLength={255} autoFocus />

        <fieldset className={styles.step}>
          <legend>{t('rules.whenDocument', 'When a document matches')}</legend>
          <TextField
            label={t('rules.words', 'Text')}
            description={t('rules.wordsHint', 'Words in the document. Leave it empty to go by the filters alone.')}
            value={query.q}
            onChange={(q) => setQuery((prev) => patched(prev, { q }))}
          />
          <FilterChips {...facets} wrap query={query} update={(patch) => setQuery((prev) => patched(prev, patch))} />
          <p className={styles.found} aria-live="polite">
            {!conditioned
              ? t('rules.noCondition', 'Choose at least one filter, or enter words')
              : preview
                ? t('rules.found', {
                    count: preview.document_count,
                    defaultValue: '{{count}} documents match now',
                    defaultValue_one: '{{count}} document matches now',
                  })
                : null}
          </p>
        </fieldset>

        <fieldset className={styles.step}>
          <legend>{t('rules.thenDo', 'Then')}</legend>
          <Targets actions={actions} act={act} facets={facets} groups={groups} />
          <NameField template={rename} onChange={(value) => act({ rename: value })} preview={problem ? null : preview} />
          <Checkbox
            label={t('rules.notify', 'Notify me')}
            isSelected={actions.notify ?? false}
            onChange={(notify) => act({ notify })}
          />
        </fieldset>

        <Checkbox
          label={t('rules.existing', 'Also for documents already here')}
          description={t('rules.existingHint', 'Without it only documents added from now on')}
          isSelected={existing}
          onChange={setChosen}
        />
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </form>
    </Dialog>
  );
}

interface TargetsProps {
  actions: RuleActions;
  act: (patch: Partial<RuleActions>) => void;
  facets: FilterFacets;
  groups: readonly DocumentGroup[];
}

/** The labels and groups documents get. */
function Targets({ actions, act, facets, groups }: TargetsProps) {
  const { t } = useTranslation();
  const labelIds = actions.label_ids ?? [];
  const groupIds = actions.group_ids ?? [];
  const nested = useMemo(
    () => flattenGroups(groups).map(({ group, path }) => ({ id: group.id, name: path.join(' / ') })),
    [groups],
  );
  const names = (ids: string[], list: readonly { id: string; name: string }[]) =>
    summarize(ids.map((id) => list.find((x) => x.id === id)?.name ?? '…'));
  return (
    <div className={styles.targets}>
      <FilterChip
        label={t('rules.addLabels', 'Add labels')}
        value={names(labelIds, facets.labels)}
        isActive={labelIds.length > 0}
        onClear={() => act({ label_ids: [] })}
        popover={<LabelPanel labels={facets.labels} value={labelIds} onChange={(ids) => act({ label_ids: ids })} />}
      />
      <FilterChip
        label={t('rules.addGroups', 'File in')}
        value={names(groupIds, nested)}
        isActive={groupIds.length > 0}
        onClear={() => act({ group_ids: [] })}
        popover={
          <LabelPanel
            labels={nested}
            value={groupIds}
            onChange={(ids) => act({ group_ids: ids })}
            find={t('rules.findGroup', 'Find a group')}
            empty={t('rules.noGroups', 'No groups yet')}
          />
        }
      />
    </div>
  );
}

/** The name documents get, put together from what is known of them, with a few examples. */
function NameField({
  template,
  onChange,
  preview,
}: {
  template: string;
  onChange: (template: string) => void;
  preview: RulePreview | null;
}) {
  const { t } = useTranslation();
  const problem = templateProblem(template);
  const renamed = template.trim() ? (preview?.examples.filter((e) => e.new_name) ?? []) : [];
  const why =
    problem?.kind === 'unknown'
      ? t('rules.unknownVariable', { name: problem.variable, defaultValue: '{ {{name}} } is not one of the parts below' })
      : problem?.kind === 'open'
        ? t('rules.openVariable', 'A { has no }')
        : t('rules.fixedName', 'Add at least one of the parts below, or every document gets the same name');
  return (
    <div className={styles.naming}>
      <TextField
        label={t('rules.rename', 'Name it')}
        placeholder="{date} {type} {number} - {subject}"
        value={template}
        onChange={onChange}
        maxLength={255}
        isInvalid={problem !== null}
        errorMessage={why}
        description={t('rules.renameHint', 'What is not known is left out. Names you gave by hand are kept.')}
      />
      <div className={styles.variables} role="group" aria-label={t('rules.parts', 'Parts of the name')}>
        {VARIABLES.map((v) => (
          <Button key={v.id} size="sm" variant="secondary" onPress={() => onChange(withVariable(template, v.id))}>
            {t(v.key, v.fallback)}
          </Button>
        ))}
      </div>
      {renamed.length ? (
        <ul className={styles.examples} aria-label={t('rules.examples', 'Examples')}>
          {renamed.slice(0, 3).map((e) => (
            <li key={e.document_id}>
              <span className={styles.before}>{e.name}</span>
              <span>{e.new_name}</span>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
