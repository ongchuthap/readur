import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import type { PartyRecord, PartyRef } from '../../types/generated';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import type { Catalogue } from './catalogue';
import { capacity, partyHref, period } from './party';
import styles from './Parties.module.css';

interface Relation {
  id: string;
  label: string;
  party: PartyRef;
  more: string;
}

/** Who a record is related to, whichever of the two records says so. */
export function Relations({ record, catalogue }: { record: PartyRecord; catalogue: Catalogue }) {
  const { t } = useTranslation();
  const faces = useFaces();
  const more = (fact: { value: string; start?: string | null; end?: string | null }, other: PartyRef) =>
    [capacity(fact.value, other), period(fact)].filter(Boolean).join(', ');
  const relations: Relation[] = [
    ...record.facts.flatMap((f) =>
      f.related && f.status === 'accepted'
        ? [{ id: f.id, label: catalogue.fieldName(record.kind, f.field), party: f.related, more: more(f, f.related) }]
        : [],
    ),
    ...record.incoming.map((r) => ({ id: r.fact_id, label: catalogue.say(r.label), party: r.party, more: more(r, r.party) })),
  ];
  const hidden =
    record.hidden_incoming > 0 ? (
      <p className={styles.hint}>
        {t('parties.hiddenRelations', {
          count: record.hidden_incoming,
          defaultValue_one: '{{count}} more is private on the other record',
          defaultValue_other: '{{count}} more are private on the other record',
        })}
      </p>
    ) : null;
  if (relations.length === 0) {
    return hidden ?? <p className={styles.hint}>{t('parties.noRelations', 'No relations yet')}</p>;
  }
  return (
    <>
      <ul className={styles.list}>
        {relations.map((r) => (
          <li key={r.id} className={`${styles.row} ${styles.centered}`}>
            <FaceAvatar name={r.party.name} kind={r.party.kind} faceId={faces.get(r.party.id)} size="md" />
            <span className={styles.rowMain}>
              <span className={styles.value}>
                <Link to={partyHref(r.party)} className={styles.link}>
                  {r.party.name}
                </Link>
              </span>
              <span className={styles.hint}>{[r.label, r.more].filter(Boolean).join(', ')}</span>
            </span>
          </li>
        ))}
      </ul>
      {hidden}
    </>
  );
}
