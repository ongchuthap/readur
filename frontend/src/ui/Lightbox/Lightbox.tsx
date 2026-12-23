import { useEffect, useRef, type ReactNode, type TouchEvent } from 'react';
import { Dialog as RACDialog, Heading, Modal, ModalOverlay } from 'react-aria-components';
import { useTranslation } from 'react-i18next';
import { IconButton } from '../IconButton';
import { ChevronLeft, ChevronRight, Close } from '../icons';
import styles from './Lightbox.module.css';

export interface LightboxProps {
  title: string;
  /** Under the title: when and where. */
  meta?: ReactNode;
  isOpen: boolean;
  onClose: () => void;
  /** The photo itself. */
  children: ReactNode;
  /** Icon buttons beside the close button. */
  actions?: ReactNode;
  /** A panel beside the photo; below it on phones. */
  aside?: ReactNode;
  /** The neighbours; left out at either end. Also ← and →, and a swipe. */
  onPrevious?: () => void;
  onNext?: () => void;
}

const SWIPE_PX = 60;
/** Where ←/→ belong to what has focus. */
const OWN_ARROWS = 'input, textarea, select, [contenteditable="true"], [role="menu"], [role="listbox"], [role="radiogroup"], [data-own-arrows]';

/** One photo over the whole window. Esc closes it, and focus returns to what opened it. */
export function Lightbox({ title, meta, isOpen, onClose, children, actions, aside, onPrevious, onNext }: LightboxProps) {
  const { t } = useTranslation();
  const dialogRef = useRef<HTMLElement>(null);
  const steps = useRef({ onPrevious, onNext });
  steps.current = { onPrevious, onNext };
  const touch = useRef<{ x: number; y: number } | null>(null);

  // RAC's Dialog does not forward keyboard handlers, so listen natively.
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!isOpen || !dialog) return undefined;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.defaultPrevented) return;
      if ((e.target as Element | null)?.closest?.(OWN_ARROWS)) return;
      if (e.key === 'ArrowLeft') steps.current.onPrevious?.();
      if (e.key === 'ArrowRight') steps.current.onNext?.();
    };
    dialog.addEventListener('keydown', onKeyDown);
    return () => dialog.removeEventListener('keydown', onKeyDown);
  }, [isOpen]);

  const onTouchEnd = (e: TouchEvent) => {
    const start = touch.current;
    touch.current = null;
    const end = e.changedTouches[0];
    if (!start || !end) return;
    const [dx, dy] = [end.clientX - start.x, end.clientY - start.y];
    if (Math.abs(dx) < SWIPE_PX || Math.abs(dx) < 2 * Math.abs(dy)) return;
    (dx > 0 ? onPrevious : onNext)?.();
  };

  return (
    <ModalOverlay className={styles.overlay} isOpen={isOpen} onOpenChange={(open) => !open && onClose()}>
      <Modal className={styles.modal}>
        <RACDialog ref={dialogRef} className={styles.dialog}>
          <header className={styles.header}>
            <div className={styles.words}>
              <Heading slot="title" className={styles.title}>
                {title}
              </Heading>
              {meta ? <p className={styles.meta}>{meta}</p> : null}
            </div>
            <div className={styles.actions}>
              {actions}
              <IconButton label={t('ui.close', 'Close')} icon={<Close fontSize="small" />} onPress={onClose} />
            </div>
          </header>
          <div className={styles.body}>
            <div
              className={styles.stage}
              onTouchStart={(e) => {
                touch.current = e.touches.length === 1 ? { x: e.touches[0].clientX, y: e.touches[0].clientY } : null;
              }}
              onTouchEnd={onTouchEnd}
            >
              {children}
              {onPrevious ? (
                <IconButton
                  className={styles.previous}
                  variant="secondary"
                  label={t('ui.lightbox.previous', 'Previous photo')}
                  icon={<ChevronLeft fontSize="small" />}
                  onPress={onPrevious}
                />
              ) : null}
              {onNext ? (
                <IconButton
                  className={styles.next}
                  variant="secondary"
                  label={t('ui.lightbox.next', 'Next photo')}
                  icon={<ChevronRight fontSize="small" />}
                  onPress={onNext}
                />
              ) : null}
            </div>
            {aside ? <aside className={styles.aside} aria-label={t('ui.lightbox.details', 'About this photo')}>{aside}</aside> : null}
          </div>
        </RACDialog>
      </Modal>
    </ModalOverlay>
  );
}
