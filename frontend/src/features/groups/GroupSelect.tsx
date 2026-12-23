import { Select, SelectItem } from '../../ui';
import type { DocumentGroup } from '../../services/api';
import { flattenGroups } from './groupTree';

/** Key of the "no group" choice. */
const NONE = 'none';

export interface GroupSelectProps {
  label: string;
  groups: readonly DocumentGroup[];
  value: string | null;
  onChange: (id: string | null) => void;
  /** Offers a choice for "no group", worded like this. */
  noneLabel?: string;
}

/** Picks one group, each shown with its full path. */
export function GroupSelect({ label, groups, value, onChange, noneLabel }: GroupSelectProps) {
  const items = [
    ...(noneLabel ? [{ id: NONE, name: noneLabel }] : []),
    ...flattenGroups(groups).map(({ group, path }) => ({ id: group.id, name: path.join(' / ') })),
  ];
  return (
    <Select
      label={label}
      items={items}
      selectedKey={value ?? (noneLabel ? NONE : null)}
      onSelectionChange={(key) => onChange(key === NONE || key === null ? null : String(key))}
    >
      {(item) => (
        <SelectItem id={item.id} textValue={item.name}>
          {item.name}
        </SelectItem>
      )}
    </Select>
  );
}
