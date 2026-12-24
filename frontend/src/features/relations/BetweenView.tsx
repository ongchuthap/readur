import { useTranslation } from 'react-i18next';
import { relationService } from '../../services/api';
import type { LeftOut as Left, LeftOutWhy, NetworkLink, NetworkParty, Way } from '../../types/generated';
import { Button, EmptyState, LineSample, NodeCard, Skeleton } from '../../ui';
import { Share } from '../../ui/icons';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import type { Catalogue } from '../parties/catalogue';
import { LoadFailed } from '../parties/LoadFailed';
import { useLoaded } from '../parties/useLoaded';
import { EVERYBODY, type UseAddress } from './address';
import { EvidencePanel } from './EvidencePanel';
import { Split } from './Split';
import { useWords, type Words } from './words';
import styles from './Relations.module.css';

export interface BetweenViewProps {
  from: string;
  to: string;
  catalogue: Catalogue;
  address: UseAddress;
}

/** How two are linked, step by step. */
export function BetweenView({ from, to, catalogue, address: { address, go, change } }: BetweenViewProps) {
  const { t } = useTranslation();
  const words = useWords(catalogue);
  const { all } = address;
  const { data, failed, reload } = useLoaded(`${from} ${to} ${all} ${address.suggested}`, () =>
    relationService.connection(from, to, { include: all ? EVERYBODY : undefined, suggested: address.suggested }),
  );
  if (!data) return failed ? <LoadFailed onRetry={reload} /> : <Skeleton lines={5} label={t('shell.loading', 'Loading')} />;

  const { pick, with: other } = address;
  const names = new Map(data.ways.flatMap((way) => way.steps.map((s) => [s.party.id, s.party.name])));
  const isPicked = !!pick && !!other && names.has(pick) && names.has(other);
  return (
    <Split
      aside={
        isPicked ? (
          <EvidencePanel key={`${other} ${pick}`} a={other} b={pick} catalogue={catalogue} words={words} onCenter={() => go({ view: 'around', who: pick, to: null })} />
        ) : data.ways.length === 0 ? null : (
          <div className={styles.panelHead}>
            <h2 className={styles.panelTitle}>{t('relations.whyTitle', 'What links them')}</h2>
            <p className={styles.summary}>{t('relations.whyHint', 'Pick a step to see the documents and the words behind it.')}</p>
          </div>
        )
      }
      title={(pick && names.get(pick)) || ''}
      isPicked={isPicked}
      onClose={() => change({ pick: null, with: null })}
    >
      {data.ways.length === 0 ? (
        <EmptyState
          icon={<Share fontSize="inherit" />}
          title={t('relations.noWay', 'No link found')}
          description={t('relations.noWayHint', { count: data.max_steps, defaultValue: 'Looked up to {{count}} steps away.', defaultValue_one: 'Looked 1 step away.' })}
        />
      ) : (
        <ol className={styles.ways}>
          {data.ways.map((way) => (
            <li key={way.steps.map((s) => s.party.id).join(' ')}>
              <Chain
                way={way}
                words={words}
                picked={isPicked ? [other, pick] : null}
                onPick={(a, b) => change(pick === b && other === a ? { pick: null, with: null } : { pick: b, with: a })}
              />
            </li>
          ))}
        </ol>
      )}
      <LeftOut of={data.left_out} words={words} onAll={() => change({ all: true, pick: null, with: null })} />
    </Split>
  );
}

interface ChainProps {
  way: Way;
  words: Words;
  picked: [string, string] | null;
  onPick: (a: string, b: string) => void;
}

function Chain({ way: { steps }, words, picked, onPick }: ChainProps) {
  const faces = useFaces();
  const card = (party: NetworkParty, isEnd: boolean) => (
    <NodeCard
      mark={<FaceAvatar name={party.name} kind={party.kind} faceId={faces.get(party.id)} />}
      name={party.name}
      isTentative={party.tentative}
      isMiddle={isEnd}
    />
  );
  return (
    <ol className={styles.chain}>
      {steps.map(({ party, link }, i) => {
        const before = steps[i - 1]?.party;
        return (
          <li key={party.id} className={styles.step}>
            {link && before ? (
              <Button variant="ghost" className={styles.because} aria-pressed={picked?.[0] === before.id && picked[1] === party.id} onPress={() => onPick(before.id, party.id)}>
                <LineSample look={link.kind} />
                <span>{because(link, party, words)}</span>
              </Button>
            ) : null}
            <span className={styles.stepCard}>{card(party, i === 0 || i === steps.length - 1)}</span>
          </li>
        );
      })}
    </ol>
  );
}

/** What the next one is to the one before. */
const because = (link: NetworkLink, next: NetworkParty, words: Words): string =>
  link.b === next.id ? words.short(link, next) : (words.shared(link.shared) ?? words.short(link, next));

const WHY: Record<LeftOutWhy, { key: string; text: string }> = {
  myself: { key: 'relations.why.myself', text: 'your own record' },
  everywhere: { key: 'relations.why.everywhere', text: 'in nearly every document' },
  off_diagram: { key: 'relations.why.offDiagram', text: 'kept off the diagrams' },
};

/** Who was not looked at, and why. */
export function LeftOut({ of, words, onAll }: { of: readonly Left[]; words: Words; onAll: () => void }) {
  const { t } = useTranslation();
  if (of.length === 0) return null;
  const canInclude = of.some((l) => l.why !== 'off_diagram');
  return (
    <p className={styles.hint}>
      {t('relations.leftOut', {
        names: words.list(of.map((l) => `${l.party.name} (${t(WHY[l.why].key, WHY[l.why].text)})`)),
        defaultValue: 'Left out: {{names}}.',
      })}{' '}
      {canInclude ? (
        <Button size="sm" variant="ghost" onPress={onAll}>
          {t('relations.include', 'Include them')}
        </Button>
      ) : null}
    </p>
  );
}
