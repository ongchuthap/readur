import { useEffect, useState } from 'react';
import { savedFilterService, type SavedFilter } from '../../services/api';
import { GROUPS_CHANGED_EVENT } from '../groups';
import { LABELS_CHANGED_EVENT } from '../labels';

const CHANGED_EVENT = 'readur:saved-filters-changed';

export function notifySavedFiltersChanged(): void {
  window.dispatchEvent(new CustomEvent(CHANGED_EVENT));
}

/** Filing or labelling documents changes how many match. */
const EVENTS = [CHANGED_EVENT, GROUPS_CHANGED_EVENT, LABELS_CHANGED_EVENT];

/** The user's saved filters, kept fresh. Null until loaded; a failed reload keeps the last list. */
export function useSavedFilters(): SavedFilter[] | null {
  const [filters, setFilters] = useState<SavedFilter[] | null>(null);

  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      try {
        const res = await savedFilterService.list();
        if (!cancelled && Array.isArray(res?.data)) setFilters(res.data);
      } catch {
        /* keep what we had */
      }
    };
    void load();
    const onChanged = () => void load();
    EVENTS.forEach((event) => window.addEventListener(event, onChanged));
    return () => {
      cancelled = true;
      EVENTS.forEach((event) => window.removeEventListener(event, onChanged));
    };
  }, []);

  return filters;
}
