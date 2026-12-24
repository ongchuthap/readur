import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { DuplicatePair, PartyFact, PartyReview } from '../../types/generated';
import { Button, Card, Dialog, EmptyState } from '../../ui';
import { CheckCircleOutline } from '../../ui/icons';
import type { Catalogue } from './catalogue';
import { LinkingSwitch } from './LinkingSwitch';
import { MentionRow } from './MentionRow';
import { usePartyLink } from './party';
import { Proposals } from './Proposals';
import { useAct } from './useAct';
import { waiting } from './useReview';
import styles from './Parties.module.css';

/** What waits for a decision, and the switch for what finds it. */
export function ReviewQueue(props: { review: PartyReview; catalogue: Catalogue }) {
  return (
    <div className={styles.stack}>
      <LinkingSwitch />
      <Queue {...props} />
    </div>
  );
}

/** Names without a record, facts nobody has checked, and records that look alike. */
function Queue({ review, catalogue }: { review: PartyReview; catalogue: Catalogue }) {
  const { t } = useTranslation();
  const link = usePartyLink();
  const { mentions, proposals, duplicates } = review;
  if (waiting(review) === 0) {
    return (
      <EmptyState
        icon={<CheckCircleOutline fontSize="inherit" />}
        title={t('parties.reviewEmpty', 'Nothing to decide')}
        description={t('parties.reviewEmptyHint', 'Names found in new documents show up here when it is not certain who they are.')}
      />
    );
  }
  const byParty = new Map<string, PartyFact[]>();
  for (const fact of proposals) byParty.set(fact.party.id, [...(byParty.get(fact.party.id) ?? []), fact]);

  return (
    <div className={styles.stack}>
      {duplicates.length > 0 ? (
        <Section title={t('parties.duplicates', 'Records that look alike')} shown={duplicates.length} total={duplicates.length}>
          <ul className={styles.list}>
            {duplicates.map((pair) => (
              <DuplicateRow key={`${pair.first.id} ${pair.second.id}`} pair={pair} />
            ))}
          </ul>
        </Section>
      ) : null}
      {proposals.length > 0 ? (
        <Section title={t('parties.proposals', 'Found in documents, not checked')} shown={proposals.length} total={review.proposal_total}>
          {[...byParty.values()].map((facts) => (
            <div key={facts[0].party.id} className={styles.section}>
              <Link {...link(facts[0].party.id)} className={styles.link}>
                {facts[0].party.name}
              </Link>
              <Proposals facts={facts} catalogue={catalogue} />
            </div>
          ))}
        </Section>
      ) : null}
      {mentions.length > 0 ? (
        <Section title={t('parties.mentions', 'Names without a record')} shown={mentions.length} total={review.mention_total}>
          <ul className={styles.list}>
            {mentions.map((mention) => (
              <MentionRow key={mention.name} mention={mention} catalogue={catalogue} showDocuments />
            ))}
          </ul>
        </Section>
      ) : null}
    </div>
  );
}

function Section({ title, shown, total, children }: { title: string; shown: number; total: number; children: ReactNode }) {
  const { t } = useTranslation();
  return (
    <Card as="section" aria-label={title} className={styles.section}>
      <div className={styles.head}>
        <h2 className={styles.heading}>{title}</h2>
        <span className={styles.meta}>
          {shown < total ? t('parties.firstOf', { shown, total, defaultValue: '{{shown}} of {{total}}' }) : total}
        </span>
      </div>
      {children}
    </Card>
  );
}

function DuplicateRow({ pair }: { pair: DuplicatePair }) {
  const { t } = useTranslation();
  const link = usePartyLink();
  const { act, busy } = useAct();
  const [merging, setMerging] = useState(false);
  const { first, second } = pair;
  const merge = (keep: string, other: string) => {
    setMerging(false);
    void act(() => partyService.merge(keep, other));
  };
  return (
    <li className={`${styles.row} ${styles.wrapRow}`}>
      <span className={styles.rowMain}>
        <Link {...link(first.id)} className={styles.link}>
          {first.name}
        </Link>
        <Link {...link(second.id)} className={styles.link}>
          {second.name}
        </Link>
        <span className={styles.hint}>{t('parties.both', { what: pair.reason, defaultValue: 'Both have {{what}}' })}</span>
      </span>
      <span className={styles.actions}>
        <Button size="sm" isDisabled={busy} onPress={() => setMerging(true)}>
          {t('parties.merge', 'Merge…')}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          isDisabled={busy}
          onPress={() => void act(() => partyService.markDistinct(first.id, second.id))}
        >
          {t('parties.different', 'Not the same')}
        </Button>
      </span>
      <Dialog isOpen={merging} onOpenChange={setMerging} title={t('parties.keepWhich', 'Which name stays?')}>
        <div className={styles.section}>
          <p className={styles.hint}>
            {t('parties.mergeHint', 'Facts and documents of both are shown together. You can separate them again later.')}
          </p>
          <span className={styles.actions}>
            <Button onPress={() => merge(first.id, second.id)}>{first.name}</Button>
            <Button onPress={() => merge(second.id, first.id)}>{second.name}</Button>
          </span>
        </div>
      </Dialog>
    </li>
  );
}
