import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import type { SimilarDocuments } from '../../services/api';
import { Button, Card, TruncatedText } from '../../ui';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import overview from '../document/overview/Overview.module.css';
import { facts } from './facts';

const SHOWN = 5;

/** Documents about the same things, the most alike first. */
export function SimilarList({ found }: { found: SimilarDocuments | null }) {
  const { t } = useTranslation();
  const drawer = useDocumentDrawer();
  const [all, setAll] = useState(false);
  const similar = found?.similar ?? [];
  if (similar.length === 0) return null;
  const title = t('likeness.similar', 'Similar documents');
  return (
    <Card as="section" aria-label={title} className={overview.section}>
      <h3 className={overview.heading}>{title}</h3>
      <ul className={overview.list}>
        {(all ? similar : similar.slice(0, SHOWN)).map(({ document }) => (
          <li key={document.id} className={overview.row}>
            <span className={overview.rowMain}>
              <Link to={drawer.href(document.id)} replace state={drawer.linkState} className={overview.link}>
                <TruncatedText>{document.name}</TruncatedText>
              </Link>
              {facts(document) ? <span className={overview.reason}>{facts(document)}</span> : null}
            </span>
          </li>
        ))}
      </ul>
      {similar.length > SHOWN && !all ? (
        <div>
          <Button size="sm" variant="ghost" onPress={() => setAll(true)}>
            {t('likeness.showAll', { count: similar.length, defaultValue: 'Show all {{count}}' })}
          </Button>
        </div>
      ) : null}
    </Card>
  );
}
