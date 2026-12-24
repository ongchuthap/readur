import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { relationService } from '../../services/api';
import type { MentionedIn, NetworkParty, PartyRecord } from '../../types/generated';
import { Button } from '../../ui';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import type { Catalogue } from '../parties/catalogue';
import { partyHref } from '../parties/party';
import { useLoaded } from '../parties/useLoaded';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import { aroundHref } from './address';
import { useWords, type Words } from './words';
import styles from '../parties/Parties.module.css';

/** How many of each are shown at first. */
const FIRST = 8;

/** What the archive says about a record besides its relations: who else is in the same papers, and where it is named. */
export function RecordLinks({ record, catalogue }: { record: PartyRecord; catalogue: Catalogue }) {
  const { t } = useTranslation();
  const words = useWords(catalogue);
  return (
    <>
      {record.off_diagram ? (
        <p className={styles.hint}>{t('relations.offDiagram', 'Left out of the diagrams')}</p>
      ) : (
        <Link to={aroundHref({ party: record.id })} className={styles.link}>
          {t('relations.toDiagram', 'Show in the diagram')}
        </Link>
      )}
      <OftenWith id={record.id} words={words} />
      <NamedIn id={record.id} words={words} />
    </>
  );
}

/** A name nobody confirmed has no record to open: it leads to the diagram around it. */
const whereTo = (party: NetworkParty) => (party.tentative ? aroundHref({ party: party.id }) : partyHref(party));

function OftenWith({ id, words }: { id: string; words: Words }) {
  const { t } = useTranslation();
  const faces = useFaces();
  const { data } = useLoaded(id, () => relationService.around(id, { types: ['papers'], limit: FIRST }));
  if (!data || data.nodes.length === 0) return null;
  const title = t('relations.often', 'Often in the same documents');
  return (
    <section className={styles.section} aria-label={title}>
      <h3 className={styles.heading}>{title}</h3>
      <ul className={styles.list}>
        {data.nodes.map(({ party, shared }) => (
          <li key={party.id} className={`${styles.row} ${styles.centered}`}>
            <FaceAvatar name={party.name} kind={party.kind} faceId={faces.get(party.id)} size="md" />
            <span className={styles.rowMain}>
              <span className={styles.value}>
                <Link to={whereTo(party)} className={styles.link}>
                  {party.name}
                </Link>
              </span>
              <span className={styles.hint}>
                {[words.shared(shared), party.tentative ? t('relations.unconfirmed', 'not confirmed yet') : null].filter(Boolean).join(', ')}
              </span>
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Notes, comments and documents that name the record. */
function NamedIn({ id, words }: { id: string; words: Words }) {
  const { t } = useTranslation();
  const { data, reload } = useLoaded(id, () => relationService.mentions(id, { limit: FIRST }));
  const [older, setOlder] = useState<MentionedIn[]>([]);
  useEffect(() => setOlder([]), [data]);
  if (!data || data.mentions.length === 0) return null;
  const mentions = [...data.mentions, ...older];
  const documents = mentions.filter((m) => m.place === 'text').length;
  const title = t('relations.namedIn', 'Named in');
  const showMore = () =>
    relationService
      .mentions(id, { limit: FIRST, offset: documents })
      .then((res) => setOlder((o) => [...o, ...res.data.mentions.filter((m) => m.place === 'text')]))
      .catch(reload);
  return (
    <section className={styles.section} aria-label={title}>
      <h3 className={styles.heading}>{title}</h3>
      <ul className={styles.list}>
        {mentions.map((mention, i) => (
          <Mention key={i} mention={mention} words={words} />
        ))}
      </ul>
      {documents < data.document_total ? (
        <span className={styles.actions}>
          <Button size="sm" variant="ghost" onPress={() => void showMore()}>
            {t('parties.showMore', 'Show more')}
          </Button>
        </span>
      ) : null}
    </section>
  );
}

function Mention({ mention: { place, document, party, quote, date }, words }: { mention: MentionedIn; words: Words }) {
  const { t } = useTranslation();
  const drawer = useDocumentDrawer();
  const places = {
    text: null,
    comment: t('relations.places.comment', 'in a comment'),
    document_note: t('relations.places.documentNote', 'in the notes on the document'),
    record_note: t('relations.places.recordNote', 'in a note'),
  };
  const about = [places[place], date ? words.day(date) : null].filter(Boolean).join(', ');
  return (
    <li className={styles.row}>
      <span className={styles.rowMain}>
        {document ? (
          <Link to={drawer.href(document.id)} state={drawer.linkState} className={styles.link}>
            {document.name}
          </Link>
        ) : party ? (
          <Link to={partyHref(party)} className={styles.link}>
            {party.name}
          </Link>
        ) : null}
        {about ? <span className={styles.hint}>{about}</span> : null}
        {quote ? <q className={styles.quote}>{quote}</q> : null}
      </span>
    </li>
  );
}
