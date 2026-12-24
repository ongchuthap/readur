import {
  Tab as RACTab,
  TabList as RACTabList,
  TabPanel as RACTabPanel,
  Tabs as RACTabs,
  type TabListProps,
  type TabPanelProps,
  type TabProps,
  type TabsProps,
} from 'react-aria-components';
import { cx } from '../shared/FieldParts';
import styles from './Tabs.module.css';

export function Tabs({ className, ...rest }: Omit<TabsProps, 'className'> & { className?: string }) {
  return <RACTabs {...rest} className={cx(styles.tabs, className)} />;
}

export interface StyledTabListProps<T extends object> extends Omit<TabListProps<T>, 'className'> {
  className?: string;
  /** `pills` for the parts of a page, like `SectionNav`; `line` inside a panel. */
  look?: 'line' | 'pills';
}

export function TabList<T extends object>({ className, look = 'line', ...rest }: StyledTabListProps<T>) {
  return <RACTabList {...rest} className={cx(styles.list, look === 'pills' && styles.pills, className)} />;
}

export function Tab({ className, ...rest }: Omit<TabProps, 'className'> & { className?: string }) {
  return <RACTab {...rest} className={cx(styles.tab, className)} />;
}

export function TabPanel({ className, ...rest }: Omit<TabPanelProps, 'className'> & { className?: string }) {
  return <RACTabPanel {...rest} className={cx(styles.panel, className)} />;
}
