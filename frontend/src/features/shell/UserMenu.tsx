import { Button as RACButton, Header, MenuSection, Separator, type Key } from 'react-aria-components';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { Avatar, Menu, MenuItem, MenuTrigger, SubmenuTrigger } from '../../ui';
import { Api, Brightness4, Brightness7, Check, ChevronRight, Language, Logout } from '../../ui/icons';
import { useAuth } from '../../contexts/AuthContext';
import { supportedLanguages, type SupportedLanguage } from '../../i18n/types';
import { useThemeMode } from '../../theme/useThemeMode';
import { TOOLS } from './destinations';
import styles from './UserMenu.module.css';

export const API_DOCS_PATH = '/swagger-ui';

const LANGUAGES = Object.entries(supportedLanguages) as [SupportedLanguage, string][];

/** Current UI language, reduced to a supported code ("de-DE" → "de"). */
function currentLanguage(lng: string | undefined): SupportedLanguage | undefined {
  const base = (lng ?? '').split('-')[0] as SupportedLanguage;
  return base in supportedLanguages ? base : undefined;
}

function LanguageItem() {
  const { t, i18n } = useTranslation();
  const current = currentLanguage(i18n.resolvedLanguage ?? i18n.language);
  const label = t('shell.language.label', 'Change language');
  return (
    <SubmenuTrigger>
      <MenuItem id="language" textValue={label}>
        <Language fontSize="inherit" aria-hidden="true" />
        <span className={styles.text}>{label}</span>
        <ChevronRight fontSize="inherit" aria-hidden="true" />
      </MenuItem>
      <Menu
        aria-label={label}
        selectionMode="single"
        selectedKeys={current ? [current] : []}
        onAction={(key: Key) => void i18n.changeLanguage(String(key))}
      >
        {LANGUAGES.map(([code, name]) => (
          <MenuItem key={code} id={code} textValue={name} lang={code}>
            {({ isSelected }) => (
              <>
                <span className={styles.text}>{name}</span>
                {isSelected ? <Check fontSize="inherit" aria-hidden="true" /> : null}
              </>
            )}
          </MenuItem>
        ))}
      </Menu>
    </SubmenuTrigger>
  );
}

/** The account's avatar; its menu holds the tools behind the library, how the app looks, and signing out. */
export function UserMenu() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { user, logout } = useAuth();
  const { mode, toggle } = useThemeMode();
  const themeLabel =
    mode === 'light' ? t('shell.theme.toDark', 'Switch to dark mode') : t('shell.theme.toLight', 'Switch to light mode');

  const onAction = (key: Key) => {
    const tool = TOOLS.find((d) => d.id === key);
    if (tool) navigate(tool.path);
    if (key === 'theme') toggle();
    if (key === 'api-docs') window.open(API_DOCS_PATH, '_blank', 'noopener,noreferrer');
    if (key === 'logout') {
      void logout();
      navigate('/login');
    }
  };

  return (
    <MenuTrigger>
      <RACButton
        className={styles.trigger}
        aria-label={
          user
            ? t('shell.user.menuFor', { name: user.username, defaultValue: 'Account menu, {{name}}' })
            : t('shell.user.menu', 'Account menu')
        }
      >
        <Avatar name={user?.username ?? '?'} kind="account" />
      </RACButton>
      <Menu aria-label={t('shell.user.menu', 'Account menu')} onAction={onAction}>
        {user ? (
          <MenuSection>
            <Header className={styles.header}>
              <span className={styles.name}>{user.username}</span>
              <span className={styles.email}>{user.email}</span>
            </Header>
          </MenuSection>
        ) : null}
        <MenuSection aria-label={t('shell.user.tools', 'Tools')}>
          {TOOLS.map((d) => (
            <MenuItem key={d.id} id={d.id} textValue={t(d.labelKey, d.fallback)}>
              <span aria-hidden="true" className={styles.icon}>
                {d.icon}
              </span>
              {t(d.labelKey, d.fallback)}
            </MenuItem>
          ))}
        </MenuSection>
        <Separator className={styles.separator} />
        <MenuSection aria-label={t('shell.user.appearance', 'Appearance')}>
          <MenuItem id="theme" textValue={themeLabel}>
            {mode === 'light' ? (
              <Brightness4 fontSize="inherit" aria-hidden="true" />
            ) : (
              <Brightness7 fontSize="inherit" aria-hidden="true" />
            )}
            {themeLabel}
          </MenuItem>
          <LanguageItem />
        </MenuSection>
        <Separator className={styles.separator} />
        <MenuSection aria-label={t('shell.user.menu', 'Account menu')}>
          <MenuItem id="api-docs" textValue={t('shell.user.apiDocs', 'API documentation')}>
            <Api fontSize="inherit" aria-hidden="true" />
            {t('shell.user.apiDocs', 'API documentation')}
          </MenuItem>
          <MenuItem id="logout" textValue={t('shell.user.logout', 'Log out')}>
            <Logout fontSize="inherit" aria-hidden="true" />
            {t('shell.user.logout', 'Log out')}
          </MenuItem>
        </MenuSection>
      </Menu>
    </MenuTrigger>
  );
}
