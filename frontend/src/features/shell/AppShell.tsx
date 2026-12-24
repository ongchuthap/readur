import { Suspense, useCallback, useEffect, useState, type ReactNode } from 'react';
import { Link, Outlet, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { BrandMark, CommandPalette, IconButton, Skeleton, useCommandPaletteShortcut } from '../../ui';
import { Menu } from '../../ui/icons';
import { cx } from '../../ui/shared/FieldParts';
import { useLitFeeders } from '../board/litFeeders';
import { DocumentDrawerProvider } from '../document/drawer/DocumentDrawerContext';
import { DocumentDrawerHost } from '../document/drawer/DocumentDrawerHost';
import { AddMenu } from './AddMenu';
import { AlertsButton } from './AlertsButton';
import { HOME_PATH } from './destinations';
import { MenuPanel } from './MenuPanel';
import { MobileDrawer } from './MobileDrawer';
import { PrimaryNav } from './PrimaryNav';
import { SearchTrigger } from './SearchTrigger';
import { useCollections } from './useCollections';
import { useSourcesList } from './useSourcesList';
import { SyncToasts } from './SyncToasts';
import { useMediaQuery } from './useMediaQuery';
import { usePaletteSources } from './usePaletteSources';
import { UserMenu } from './UserMenu';
import styles from './AppShell.module.css';

const STANDALONE_QUERY = '(display-mode: standalone)';

/** Below this width the navigation moves to a tab bar and the menu to a drawer. */
export const DRAWER_QUERY = '(max-width: 899px)';
/** Below this width the search field in the top bar shrinks to its icon. */
const COMPACT_QUERY = '(max-width: 1239px)';

/** Installed-app mode (display-mode: standalone, or iOS home-screen). */
function useIsStandalone(): boolean {
  const standalone = useMediaQuery(STANDALONE_QUERY);
  const ios = typeof navigator !== 'undefined' && (navigator as Navigator & { standalone?: boolean }).standalone === true;
  return standalone || ios;
}

export function PageFallback() {
  const { t } = useTranslation();
  return (
    <div className={styles.fallback}>
      <Skeleton height={28} width="40%" label={t('shell.loading', 'Loading')} />
      <Skeleton lines={6} />
    </div>
  );
}

export interface AppShellProps {
  /** Page content. Defaults to the matched child route. */
  children?: ReactNode;
}

function Wordmark({ size }: { size: number }) {
  const { t } = useTranslation();
  return (
    <Link to={HOME_PATH} className={styles.wordmark} aria-label={t('shell.home', 'Readur home')}>
      <BrandMark size={size} />
      <span aria-hidden="true">{t('common.appName', 'Readur')}</span>
    </Link>
  );
}

/**
 * The bar over every page: the five destinations, finding, adding and the account. On a phone the
 * destinations sit in a tab bar at the bottom, and a drawer holds what is browsed by.
 */
export function AppShell({ children }: AppShellProps) {
  const { t } = useTranslation();
  const { key: locationKey } = useLocation();
  const isDrawerLayout = useMediaQuery(DRAWER_QUERY);
  const isCompact = useMediaQuery(COMPACT_QUERY);
  const isStandalone = useIsStandalone();
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const openPalette = useCallback(() => {
    setDrawerOpen(false);
    setPaletteOpen(true);
  }, []);
  const paletteSources = usePaletteSources();
  const labels = useCollections();
  const sources = useSourcesList();
  useCommandPaletteShortcut(openPalette);
  useLitFeeders();

  // Following a link in the drawer closes it.
  useEffect(() => setDrawerOpen(false), [locationKey]);
  useEffect(() => {
    if (!isDrawerLayout) setDrawerOpen(false);
  }, [isDrawerLayout]);

  // The installed app always gets the tab bar (CSS still hides it on wide screens).
  const showBottomBar = isDrawerLayout || isStandalone;

  return (
    <DocumentDrawerProvider>
      <div className={cx(styles.shell, showBottomBar && styles.withBottomBar)}>
        <a href="#main" className={styles.skipLink}>
          {t('shell.skipToContent', 'Skip to content')}
        </a>
        <SyncToasts sources={sources} />
        {isDrawerLayout ? (
          <header className={styles.phoneBar}>
            <IconButton
              label={t('shell.menu.open', 'Open menu')}
              icon={<Menu fontSize="inherit" />}
              onPress={() => setDrawerOpen(true)}
              aria-expanded={drawerOpen}
            />
            <Wordmark size={26} />
            <div className={styles.tools}>
              <SearchTrigger onOpen={openPalette} compact />
              <AddMenu compact />
            </div>
          </header>
        ) : (
          <header className={styles.topBar}>
            <Wordmark size={32} />
            <PrimaryNav variant="top" label={t('shell.nav.label', 'Main')} />
            <div className={styles.tools}>
              <SearchTrigger onOpen={openPalette} compact={isCompact} />
              <AddMenu compact={isCompact} />
              <AlertsButton />
              <UserMenu />
            </div>
          </header>
        )}

        <main id="main" tabIndex={-1} className={styles.main}>
          <div className={styles.content}>
            <Suspense fallback={<PageFallback />}>{children ?? <Outlet />}</Suspense>
          </div>
        </main>

        {/* The document named by ?document=, over whatever page is showing. */}
        <DocumentDrawerHost />

        {isDrawerLayout ? (
          <MobileDrawer isOpen={drawerOpen} onOpenChange={setDrawerOpen} swipeEnabled>
            <MenuPanel labels={labels} />
          </MobileDrawer>
        ) : null}

        {showBottomBar ? (
          <PrimaryNav
            variant="bottom"
            label={isDrawerLayout ? t('shell.nav.label', 'Main') : t('shell.nav.tabBar', 'Tab bar')}
          />
        ) : null}

        <CommandPalette
          isOpen={paletteOpen}
          onOpenChange={setPaletteOpen}
          sources={paletteSources}
          placeholder={t('shell.search.placeholder', 'Document, person, organisation or page')}
        />
      </div>
    </DocumentDrawerProvider>
  );
}

export default AppShell;
