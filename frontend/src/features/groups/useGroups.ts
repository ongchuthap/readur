import { useEffect, useState } from 'react';
import { groupService, type DocumentGroup } from '../../services/api';

/** Dispatched on `window` whenever groups or the documents in them change. */
export const GROUPS_CHANGED_EVENT = 'readur:groups-changed';

export function notifyGroupsChanged(): void {
  window.dispatchEvent(new CustomEvent(GROUPS_CHANGED_EVENT));
}

/** The user's groups, kept fresh. Null until loaded; a failed reload keeps the previous list. */
export function useGroups(): DocumentGroup[] | null {
  const [groups, setGroups] = useState<DocumentGroup[] | null>(null);

  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      try {
        const res = await groupService.list();
        if (!cancelled && Array.isArray(res?.data)) setGroups(res.data);
      } catch {
        /* keep what we had */
      }
    };
    void load();
    const onChanged = () => void load();
    window.addEventListener(GROUPS_CHANGED_EVENT, onChanged);
    return () => {
      cancelled = true;
      window.removeEventListener(GROUPS_CHANGED_EVENT, onChanged);
    };
  }, []);

  return groups;
}
