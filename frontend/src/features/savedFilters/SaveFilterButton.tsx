import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { SavedFilter } from '../../services/api';
import { Button } from '../../ui';
import type { LibraryQuery } from '../library/urlState';
import { SaveFilterDialog } from './SaveFilterDialog';
import { currentFilter, isSavable } from './savedQuery';

/** Offers to keep the filters on screen, unless they are kept already. */
export function SaveFilterButton({ query, filters }: { query: LibraryQuery; filters: SavedFilter[] | null }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const offered = filters !== null && isSavable(query) && !currentFilter(query, filters);
  if (!offered && !open) return null;
  return (
    <>
      <Button size="sm" variant="ghost" onPress={() => setOpen(true)}>
        {t('savedFilters.save', 'Save filter')}
      </Button>
      <SaveFilterDialog isOpen={open} onClose={() => setOpen(false)} filters={filters ?? []} query={query} />
    </>
  );
}
