import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useIsNarrow } from '../../ui/shared/useMediaQuery';
import { Card, SlideOver } from '../../ui';
import styles from './Relations.module.css';

export interface SplitProps {
  /** Beside the picture; on a phone over it, once something is picked. Null for nothing to say. */
  aside: ReactNode;
  /** Who is picked; names the panel. */
  title: string;
  isPicked: boolean;
  onClose: () => void;
  children: ReactNode;
}

/** A picture and what it says about whoever is picked in it. */
export function Split({ aside, title, isPicked, onClose, children }: SplitProps) {
  const { t } = useTranslation();
  const isNarrow = useIsNarrow();
  return (
    <div className={styles.split}>
      <div className={styles.main}>{children}</div>
      {isNarrow ? (
        <SlideOver title={t('relations.whyTitle', 'What links them')} isOpen={isPicked} onOpenChange={(open) => !open && onClose()}>
          {aside}
        </SlideOver>
      ) : aside === null ? null : (
        <Card as="section" aria-label={title || undefined} className={styles.aside} padding="lg">
          {aside}
        </Card>
      )}
    </div>
  );
}
