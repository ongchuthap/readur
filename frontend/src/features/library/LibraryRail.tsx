import { AllDocuments, GroupsList, LabelsList } from '../shell/BrowseLists';
import { useCollections } from '../shell/useCollections';
import styles from './Library.module.css';

/** Groups and labels beside the documents, on screens wide enough for both. */
export function LibraryRail() {
  const labels = useCollections();
  return (
    <aside className={styles.rail}>
      <AllDocuments />
      <GroupsList />
      <LabelsList labels={labels} />
    </aside>
  );
}
