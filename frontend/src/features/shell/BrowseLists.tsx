import { useState, type CSSProperties, type ReactNode } from 'react';
import { Link, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import type { LabelResponse, SavedFilter } from '../../services/api';
import { IconButton } from '../../ui';
import { CreateNewFolder, Delete, Description, FilterList, Folder } from '../../ui/icons';
import { cx } from '../../ui/shared/FieldParts';
import { GroupDialog, useGroups, visibleNodes } from '../groups';
import { swatchStyle } from '../labels/labelData';
import { savedFilterPath } from '../savedFilters';
import { useTrashSummary } from '../trash/useTrash';
import { topCollections } from './useCollections';
import styles from './BrowseLists.module.css';

interface ListProps {
  /** Accessible name of the nav landmark, also shown as its heading. */
  title: string;
  isTitleHidden?: boolean;
  /** A control beside the heading. */
  aside?: ReactNode;
  children: ReactNode;
}

function BrowseList({ title, isTitleHidden = false, aside, children }: ListProps) {
  return (
    <nav aria-label={title} className={styles.list}>
      {isTitleHidden ? null : (
        <div className={styles.listHead}>
          <h2 className={styles.listTitle}>{title}</h2>
          {aside}
        </div>
      )}
      <ul className={styles.items}>{children}</ul>
    </nav>
  );
}

interface ItemProps {
  to: string;
  isCurrent: boolean;
  mark: ReactNode;
  name: string;
  trailing?: ReactNode;
  /** Levels to indent a nested item. */
  depth?: number;
}

function BrowseItem({ to, isCurrent, mark, name, trailing, depth = 0 }: ItemProps) {
  return (
    <li>
      <Link
        to={to}
        className={cx(styles.item, isCurrent && styles.itemCurrent)}
        aria-current={isCurrent ? 'page' : undefined}
        style={depth ? ({ '--depth': depth } as CSSProperties) : undefined}
      >
        {mark}
        <span className={styles.itemName} title={name}>
          {name}
        </span>
        {trailing}
      </Link>
    </li>
  );
}

/** How many documents an item leads to; nothing for none. */
const Count = ({ of }: { of: number }) => (of > 0 ? <span className={styles.count}>{of}</span> : null);

/** The way back to every document, above the groups and labels. */
export function AllDocuments() {
  const { t } = useTranslation();
  const { pathname, search } = useLocation();
  const params = new URLSearchParams(search);
  const isCurrent = pathname === '/documents' && !params.has('group') && !params.has('label');
  return (
    <BrowseList title={t('shell.nav.library', 'Documents')} isTitleHidden>
      <BrowseItem
        to="/documents"
        isCurrent={isCurrent}
        name={t('shell.collections.everything', 'All documents')}
        mark={<Description fontSize="small" aria-hidden="true" />}
      />
    </BrowseList>
  );
}

/** The way to the deleted documents. Not shown on a server that keeps none. */
export function TrashLink() {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const trash = useTrashSummary();
  if (trash?.keepDays === 0 && trash.count === 0) return null;
  return (
    <BrowseList title={t('trash.title', 'Trash')} isTitleHidden>
      <BrowseItem
        to="/trash"
        isCurrent={pathname === '/trash'}
        name={t('trash.title', 'Trash')}
        mark={<Delete fontSize="small" aria-hidden="true" />}
        trailing={<Count of={trash?.count ?? 0} />}
      />
    </BrowseList>
  );
}

/** The user's saved filters, with how many documents each finds now. Not shown until there is one. */
export function SavedFiltersList({ filters, current }: { filters: SavedFilter[] | null; current?: SavedFilter | null }) {
  const { t } = useTranslation();
  if (!filters?.length) return null;
  return (
    <BrowseList title={t('savedFilters.title', 'Saved filters')}>
      {filters.map((filter) => (
        <BrowseItem
          key={filter.id}
          to={savedFilterPath(filter)}
          isCurrent={filter.id === current?.id}
          name={filter.name}
          mark={<FilterList fontSize="small" aria-hidden="true" />}
          trailing={<Count of={filter.document_count ?? 0} />}
        />
      ))}
    </BrowseList>
  );
}

export const groupPath = (id: string) => `/documents?group=${encodeURIComponent(id)}`;

/** The user's groups: the top level, unfolded down to the group on screen. */
export function GroupsList() {
  const { t } = useTranslation();
  const { pathname, search } = useLocation();
  const [creating, setCreating] = useState(false);
  const groups = useGroups();
  const current = pathname === '/documents' ? new URLSearchParams(search).get('group') : null;
  const shown = visibleNodes(groups ?? [], current);

  return (
    <BrowseList
      title={t('groups.title', 'Groups')}
      aside={
        <IconButton
          size="sm"
          label={t('groups.new', 'New group')}
          icon={<CreateNewFolder fontSize="inherit" />}
          onPress={() => setCreating(true)}
        />
      }
    >
      {groups && shown.length === 0 ? (
        <li className={styles.empty}>{t('groups.empty', 'No groups yet')}</li>
      ) : null}
      {shown.map(({ group, depth }) => (
        <BrowseItem
          key={group.id}
          to={groupPath(group.id)}
          isCurrent={current === group.id}
          name={group.name}
          depth={depth}
          mark={<Folder fontSize="small" aria-hidden="true" />}
          trailing={<Count of={group.document_count} />}
        />
      ))}
      <GroupDialog
        isOpen={creating}
        onClose={() => setCreating(false)}
        groups={groups ?? []}
        defaultParent={current}
      />
    </BrowseList>
  );
}

export const labelPath = (id: string) => `/documents?label=${encodeURIComponent(id)}`;

/** The user's labels, most-used first, each linking to its documents. */
export function LabelsList({ labels }: { labels: LabelResponse[] | null }) {
  const { t } = useTranslation();
  const { pathname, search } = useLocation();
  const currentLabel = pathname === '/documents' ? new URLSearchParams(search).get('label') : null;
  const shown = labels ? topCollections(labels) : [];

  return (
    <BrowseList title={t('shell.collections.title', 'Labels')}>
      {labels && shown.length === 0 ? (
        <li className={styles.empty}>{t('shell.collections.empty', 'No labels yet')}</li>
      ) : null}
      {shown.map((label) => (
        <BrowseItem
          key={label.id}
          to={labelPath(label.id)}
          isCurrent={currentLabel === label.id}
          name={label.name}
          mark={
            <span
              className={styles.labelDot}
              style={swatchStyle(label.color) as CSSProperties}
              aria-hidden="true"
            />
          }
          trailing={<Count of={label.document_count} />}
        />
      ))}
      <li>
        <Link to="/settings/labels" className={styles.more}>
          {t('shell.collections.all', 'All labels')}
        </Link>
      </li>
    </BrowseList>
  );
}
