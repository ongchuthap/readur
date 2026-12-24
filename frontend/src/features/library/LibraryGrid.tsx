import { useId, useMemo, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Card, Skeleton } from '../../ui';
import { useAcknowledgeOnLeave } from '../board/litStore';
import { DocumentTile } from '../document/DocumentTile';
import { displayName, type LibraryRow } from './data';
import { groupByMonth, monthLabel } from './months';
import styles from './LibraryGrid.module.css';

interface LibraryGridProps {
  rows: LibraryRow[];
  selected: ReadonlySet<string>;
  onToggle: (id: string, selected: boolean) => void;
  onOpen: (id: string) => void;
  /** Put month headings between the cards (when the order is by date). */
  byMonth: boolean;
  isLoading: boolean;
  emptyState: ReactNode;
  /** Changes whenever the change-tracking store does, so the New markers stay current. */
  litVersion: number;
}

const SKELETON_CARDS = 12;

/** Documents as they look, grouped under month headings when the documents are in date order. */
export function LibraryGrid({ rows, selected, onToggle, onOpen, byMonth, isLoading, emptyState, litVersion }: LibraryGridProps) {
  const { t, i18n } = useTranslation();
  const rowIds = useMemo(() => rows.map((r) => r.id), [rows]);
  useAcknowledgeOnLeave('document', rowIds);
  const groups = useMemo(
    () => (byMonth ? groupByMonth(rows, (r) => r.created_at) : [{ key: 'all', items: rows }]),
    [rows, byMonth],
  );

  if (isLoading && rows.length === 0) {
    return (
      <div className={styles.grid} role="status" aria-label={t('library.loading', 'Loading documents')}>
        {Array.from({ length: SKELETON_CARDS }, (_, i) => (
          <div key={i} className={styles.skeletonCard} aria-hidden="true">
            <Skeleton height={220} />
            <Skeleton lines={2} height={12} />
          </div>
        ))}
      </div>
    );
  }
  if (rows.length === 0) return <Card className={styles.empty}>{emptyState}</Card>;

  return (
    <div className={styles.groups} aria-busy={isLoading || undefined} data-lit-version={litVersion}>
      {groups.map((g) => (
        <MonthSection
          key={g.key}
          heading={byMonth ? (g.key ? monthLabel(g.key, i18n.language) : t('library.undated', 'Undated')) : null}
          count={g.items.length}
        >
          {g.items.map((row) => (
            <GridTile key={row.id} row={row} isSelected={selected.has(row.id)} onToggle={onToggle} onOpen={onOpen} />
          ))}
        </MonthSection>
      ))}
    </div>
  );
}

function MonthSection({ heading, count, children }: { heading: string | null; count: number; children: ReactNode }) {
  const { t } = useTranslation();
  const id = useId();
  if (heading === null) return <ul className={styles.grid}>{children}</ul>;
  return (
    <section className={styles.month} aria-labelledby={id}>
      <h2 id={id} className={styles.monthHeading}>
        {heading}
        <span className={styles.monthCount}>
          {t('library.monthCount', { count, defaultValue: '{{count}} documents', defaultValue_one: '1 document' })}
        </span>
      </h2>
      <ul className={styles.grid}>{children}</ul>
    </section>
  );
}

interface TileProps {
  row: LibraryRow;
  isSelected: boolean;
  onToggle: (id: string, selected: boolean) => void;
  onOpen: (id: string) => void;
}

function GridTile({ row, isSelected, onToggle, onOpen }: TileProps) {
  const { t } = useTranslation();
  return (
    <DocumentTile
      doc={row}
      onOpen={() => onOpen(row.id)}
      isSelected={isSelected}
      onSelectionChange={(next) => onToggle(row.id, next)}
      selectLabel={t('library.selectDocument', { name: displayName(row), defaultValue: 'Select {{name}}' })}
    />
  );
}
