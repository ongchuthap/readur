import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { formatRelativeTime } from '../../../lib/relativeTime';
import type { DocumentGroup, Rule } from '../../../services/api';
import { ButtonLink, Card, IconButton, Menu, MenuItem, MenuTrigger, Spinner, Switch } from '../../../ui';
import { MoreVert } from '../../../ui/icons';
import { summarize, useFilterChips, type FilterFacets } from '../../library/useFilterChips';
import { fromSaved, savedQueryPath } from '../../savedFilters';
import styles from './Rules.module.css';

const nothing = () => undefined;

interface RuleItemProps {
  rule: Rule;
  facets: FilterFacets;
  groups: readonly DocumentGroup[];
  onSwitch: (enabled: boolean) => void;
  onAction: (action: 'edit' | 'run' | 'delete') => void;
}

/** One rule in words: when, what it does, and what it did so far. */
export function RuleItem({ rule, facets, groups, onSwitch, onAction }: RuleItemProps) {
  const { t } = useTranslation();
  const query = fromSaved(rule.query);
  const chips = useFilterChips(query, nothing, facets).filter((c) => c.isActive);
  const { label_ids = [], group_ids = [], rename, notify } = rule.actions;
  const nameOf = (list: readonly { id: string; name: string }[]) => (id: string) =>
    list.find((x) => x.id === id)?.name ?? t('rules.gone', 'one that was deleted');
  const labels = label_ids.map(nameOf(facets.labels));
  const filed = group_ids.map(nameOf(groups));
  const when = [
    ...(query.q ? [{ label: t('rules.words', 'Text'), value: query.q }] : []),
    ...chips.map(({ label, value }) => ({ label, value })),
  ];
  const does = [
    ...(labels.length ? [{ label: t('rules.addLabels', 'Add labels'), value: summarize(labels) }] : []),
    ...(filed.length ? [{ label: t('rules.addGroups', 'File in'), value: summarize(filed) }] : []),
    ...(rename ? [{ label: t('rules.rename', 'Name it'), value: rename }] : []),
    ...(notify ? [{ label: t('rules.notify', 'Notify me'), value: undefined }] : []),
  ];
  return (
    <Card as="li" className={styles.rule} aria-label={rule.name}>
      <div className={styles.head}>
        <h3 className={styles.name}>{rule.name}</h3>
        <Switch
          aria-label={t('rules.enable', { name: rule.name, defaultValue: 'Rule “{{name}}” is on' })}
          isSelected={rule.enabled}
          onChange={onSwitch}
        />
        <MenuTrigger>
          <IconButton
            label={t('rules.actions', { name: rule.name, defaultValue: 'Actions for “{{name}}”' })}
            icon={<MoreVert fontSize="small" />}
          />
          <Menu onAction={(key) => onAction(key as 'edit' | 'run' | 'delete')}>
            <MenuItem id="edit">{t('common.actions.edit')}</MenuItem>
            <MenuItem id="run">{t('rules.run', 'Run for all matching documents')}</MenuItem>
            <MenuItem id="delete" danger>
              {t('common.actions.delete')}
            </MenuItem>
          </Menu>
        </MenuTrigger>
      </div>
      <dl className={styles.parts}>
        <Part term={t('rules.when', 'When')} items={when} />
        <Part term={t('rules.then', 'Then')} items={does} />
      </dl>
      <div className={styles.foot}>
        {rule.running ? (
          <span className={styles.running}>
            <Spinner size={14} /> {t('rules.running', 'Going through all matching documents')}
          </span>
        ) : (
          <span>
            {rule.applied_count > 0
              ? t('rules.applied', {
                  count: rule.applied_count,
                  when: formatRelativeTime(rule.last_applied_at),
                  defaultValue: 'Applied to {{count}} documents, last: {{when}}',
                  defaultValue_one: 'Applied to {{count}} document, last: {{when}}',
                })
              : t('rules.neverApplied', 'Not applied to any document yet')}
          </span>
        )}
        <ButtonLink size="sm" variant="ghost" href={savedQueryPath(rule.query)}>
          {t('rules.showMatching', 'Show matching documents')}
        </ButtonLink>
      </div>
    </Card>
  );
}

function Part({ term, items }: { term: string; items: { label: string; value?: ReactNode }[] }) {
  return (
    <div className={styles.part}>
      <dt>{term}</dt>
      <dd>
        <ul>
          {items.map(({ label, value }) => (
            <li key={label}>
              {label}
              {value ? <span className={styles.value}>{value}</span> : null}
            </li>
          ))}
        </ul>
      </dd>
    </div>
  );
}
