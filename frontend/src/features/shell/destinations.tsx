import type { ReactNode } from 'react';
import { Cloud, Download, Group, Home, LibraryIcon, MapIcon, PhotoLibrary, Settings } from '../../ui/icons';

export type DestinationId = 'home' | 'library' | 'photos' | 'contacts' | 'map' | 'intake' | 'sources' | 'settings';

export interface Destination {
  id: DestinationId;
  /** i18n key and English fallback for the label. */
  labelKey: string;
  fallback: string;
  path: string;
  icon: ReactNode;
  /** Path prefixes that make this destination the current one. */
  matches: string[];
}

export const HOME_PATH = '/home';

/** The five places of the main navigation: where the user's things are. */
export const DESTINATIONS: readonly Destination[] = [
  {
    id: 'home',
    labelKey: 'shell.nav.home',
    fallback: 'Home',
    path: HOME_PATH,
    icon: <Home fontSize="inherit" />,
    matches: ['/home'],
  },
  {
    id: 'library',
    labelKey: 'shell.nav.library',
    fallback: 'Documents',
    path: '/documents',
    icon: <LibraryIcon fontSize="inherit" />,
    matches: ['/documents', '/search', '/trash'],
  },
  {
    id: 'photos',
    labelKey: 'shell.nav.photos',
    fallback: 'Photos',
    path: '/photos',
    icon: <PhotoLibrary fontSize="inherit" />,
    matches: ['/photos'],
  },
  {
    id: 'contacts',
    labelKey: 'shell.nav.contacts',
    fallback: 'Contacts',
    path: '/people',
    icon: <Group fontSize="inherit" />,
    matches: ['/people', '/organizations', '/relations', '/contacts'],
  },
  {
    id: 'map',
    labelKey: 'shell.nav.map',
    fallback: 'Map',
    path: '/map',
    icon: <MapIcon fontSize="inherit" />,
    matches: ['/map'],
  },
];

/** The machinery behind them, reached from the account menu (from the drawer on a phone). */
export const TOOLS: readonly Destination[] = [
  {
    id: 'intake',
    labelKey: 'shell.nav.intake',
    fallback: 'Intake',
    path: '/intake',
    icon: <Download fontSize="inherit" />,
    matches: ['/intake'],
  },
  {
    id: 'sources',
    labelKey: 'shell.nav.sources',
    fallback: 'Sources',
    path: '/sources',
    icon: <Cloud fontSize="inherit" />,
    matches: ['/sources'],
  },
  {
    id: 'settings',
    labelKey: 'shell.nav.settings',
    fallback: 'Settings',
    path: '/settings',
    icon: <Settings fontSize="inherit" />,
    matches: ['/settings'],
  },
];

/** The destination the pathname belongs to, if any. */
export function activeDestination(pathname: string): DestinationId | undefined {
  return [...DESTINATIONS, ...TOOLS].find((d) =>
    d.matches.some((m) => pathname === m || pathname.startsWith(`${m}/`)),
  )?.id;
}

export interface SectionLink {
  id: string;
  labelKey: string;
  fallback: string;
  path: string;
}

/** The pages of Contacts. */
export const CONTACT_SECTIONS: readonly SectionLink[] = [
  { id: 'people', labelKey: 'shell.nav.people', fallback: 'People', path: '/people' },
  { id: 'organizations', labelKey: 'shell.nav.organizations', fallback: 'Organisations', path: '/organizations' },
  { id: 'review', labelKey: 'parties.toReview', fallback: 'To decide', path: '/contacts/review' },
  { id: 'upcoming', labelKey: 'parties.upcoming', fallback: 'Coming up', path: '/contacts/upcoming' },
];

export const INTAKE_SECTIONS: readonly SectionLink[] = [
  { id: 'upload', labelKey: 'shell.intake.upload', fallback: 'Upload', path: '/intake?section=upload' },
  { id: 'attention', labelKey: 'shell.intake.attention', fallback: 'Needs attention', path: '/intake?section=attention' },
  { id: 'ignored', labelKey: 'shell.intake.ignored', fallback: 'Ignored files', path: '/intake?section=ignored' },
];

export const SOURCES_SECTIONS: readonly SectionLink[] = [
  { id: 'connections', labelKey: 'shell.intake.connections', fallback: 'Connections', path: '/sources?section=connections' },
  { id: 'watch', labelKey: 'shell.intake.watch', fallback: 'Watch folder', path: '/sources?section=watch' },
];

export const SETTINGS_SECTIONS: readonly SectionLink[] = [
  { id: 'general', labelKey: 'shell.settings.general', fallback: 'General', path: '/settings' },
  { id: 'labels', labelKey: 'shell.settings.labels', fallback: 'Labels', path: '/settings/labels' },
  { id: 'debug', labelKey: 'shell.settings.debug', fallback: 'Debug', path: '/settings/debug' },
];
