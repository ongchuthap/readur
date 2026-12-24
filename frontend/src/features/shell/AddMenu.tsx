import { useState } from 'react';
import type { Key } from 'react-aria-components';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { Button, IconButton, Menu, MenuItem, MenuTrigger } from '../../ui';
import { Add, Business, Cloud, Folder, Person, Upload } from '../../ui/icons';
import { GroupDialog, useGroups } from '../groups';

/** The one button that puts something new into Readur. `compact` leaves only the plus. */
export function AddMenu({ compact = false }: { compact?: boolean }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const groups = useGroups();
  const [grouping, setGrouping] = useState(false);
  const label = t('shell.add.label', 'Add');

  const items = [
    { id: 'upload', to: '/intake?section=upload', name: t('shell.add.files', 'Files or photos'), icon: <Upload fontSize="inherit" /> },
    { id: 'person', to: '/people?new=1', name: t('shell.add.person', 'Person'), icon: <Person fontSize="inherit" /> },
    {
      id: 'organization',
      to: '/organizations?new=1',
      name: t('shell.add.organization', 'Organisation'),
      icon: <Business fontSize="inherit" />,
    },
    { id: 'group', name: t('shell.add.group', 'Group'), icon: <Folder fontSize="inherit" /> },
    {
      id: 'source',
      to: '/sources?section=connections&new=1',
      name: t('shell.add.source', 'Source to sync'),
      icon: <Cloud fontSize="inherit" />,
    },
  ];
  const onAction = (key: Key) => {
    const item = items.find((i) => i.id === key);
    if (item?.to) navigate(item.to);
    else setGrouping(true);
  };

  return (
    <>
      <MenuTrigger>
        {compact ? (
          <IconButton variant="primary" label={label} icon={<Add fontSize="inherit" />} />
        ) : (
          <Button variant="primary" icon={<Add fontSize="inherit" />}>
            {label}
          </Button>
        )}
        <Menu aria-label={label} onAction={onAction}>
          {items.map((item) => (
            <MenuItem key={item.id} id={item.id} textValue={item.name}>
              <span aria-hidden="true">{item.icon}</span>
              {item.name}
            </MenuItem>
          ))}
        </Menu>
      </MenuTrigger>
      <GroupDialog isOpen={grouping} onClose={() => setGrouping(false)} groups={groups ?? []} defaultParent={null} />
    </>
  );
}
