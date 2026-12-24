import { useMemo, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link, useNavigate } from 'react-router-dom';
import { relationService } from '../../services/api';
import type { ResolvedName } from '../../types/generated';
import { Button, Menu, MenuItem, MenuTrigger } from '../../ui';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { partyHref } from './party';
import { useLoaded } from './useLoaded';
import styles from './WikiText.module.css';

/** `[[Name]]`, on one line. */
const LINK = /\[\[([^[\]\n]{1,300})\]\]/g;

/** The names written as `[[Name]]`, each once. */
export const namesIn = (text: string): string[] => [...new Set([...text.matchAll(LINK)].map((m) => m[1].trim()).filter(Boolean))];

/** Text the user wrote, with each `[[Name]]` as a link to the record or document of that name. */
export function WikiText({ children: text }: { children: string }) {
  const names = useMemo(() => namesIn(text), [text]);
  const { data } = useLoaded(names.length ? JSON.stringify(names) : null, () => relationService.resolve(names));
  if (names.length === 0) return <>{text}</>;

  const means = new Map(names.map((name, i) => [name, data?.at(i)]));
  const parts: ReactNode[] = [];
  let at = 0;
  for (const found of text.matchAll(LINK)) {
    parts.push(text.slice(at, found.index));
    parts.push(<Meaning key={found.index} written={found[0]} name={found[1].trim()} means={means.get(found[1].trim())} />);
    at = found.index + found[0].length;
  }
  parts.push(text.slice(at));
  return <>{parts}</>;
}

function Meaning({ written, name, means }: { written: string; name: string; means?: ResolvedName }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const drawer = useDocumentDrawer();
  if (means?.party) {
    return (
      <Link to={partyHref(means.party)} className={styles.link}>
        {name}
      </Link>
    );
  }
  if (means?.document) {
    return (
      <Link to={drawer.href(means.document.id)} replace={drawer.id !== null} state={drawer.linkState} className={styles.link}>
        {name}
      </Link>
    );
  }
  if (means && means.candidates.length > 0) {
    return (
      <MenuTrigger>
        <Button size="sm" variant="ghost" className={styles.several}>
          {t('parties.several', { name, count: means.candidates.length, defaultValue: '{{name}}, {{count}} records' })}
        </Button>
        <Menu
          aria-label={t('parties.whoIs', { name, defaultValue: 'Who is “{{name}}”?' })}
          onAction={(key) => {
            const chosen = means.candidates.find((c) => c.id === key);
            if (chosen) navigate(partyHref(chosen));
          }}
        >
          {means.candidates.map((c) => (
            <MenuItem key={c.id} id={c.id}>
              {c.name}
            </MenuItem>
          ))}
        </Menu>
      </MenuTrigger>
    );
  }
  // Nothing of this name, or not known yet: as it was written.
  return <>{written}</>;
}
