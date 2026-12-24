import styles from './BrandMark.module.css';

/** Readur's mark: a printed page with a red seal at its foot. Decorative; the name stands beside it. */
export function BrandMark({ size = 30 }: { size?: number }) {
  return (
    <svg className={styles.mark} width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" focusable="false">
      <rect className={styles.page} x="4" y="2" width="22" height="28" rx="3.5" />
      <circle className={styles.ring} cx="24" cy="22.5" r="7.5" />
      <circle className={styles.seal} cx="24" cy="22.5" r="5.5" />
    </svg>
  );
}
