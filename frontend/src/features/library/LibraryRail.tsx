import type { SavedFilter } from '../../services/api';
import { AllDocuments, GroupsList, LabelsList, SavedFiltersList, TrashLink } from '../shell/BrowseLists';
import { useCollections } from '../shell/useCollections';
import styles from './Library.module.css';

interface LibraryRailProps {
  savedFilters: SavedFilter[] | null;
  /** The saved filter whose documents are on screen. */
  current: SavedFilter | null;
}

/** Saved filters, groups, labels and the trash beside the documents, on screens wide enough for both. */
export function LibraryRail({ savedFilters, current }: LibraryRailProps) {
  const labels = useCollections();
  return (
    <aside className={styles.rail}>
      <AllDocuments />
      <SavedFiltersList filters={savedFilters} current={current} />
      <GroupsList />
      <LabelsList labels={labels} />
      <TrashLink />
    </aside>
  );
}
