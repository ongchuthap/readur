import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { queueService } from '../../services/api';
import { PageHeader } from '../shell';
import { fetchArrivals, weekTotal } from './arrivals';
import { ComingUp } from './ComingUp';
import { fetchFailedOcr, fetchQueueFigures, POLL_MS } from './data';
import { Decisions } from './Decisions';
import { Latest } from './Latest';
import { MarkAllSeen } from './MarkAllSeen';
import { OftenSeen } from './OftenSeen';
import { StatusLine } from './StatusLine';
import { useResource } from './useResource';
import styles from './Home.module.css';

const HOME_KINDS = ['document'] as const;
const MINUTE_MS = 60_000;

/** Today, still right after midnight in a tab left open. */
function useToday(): string {
  const { i18n } = useTranslation();
  const say = () =>
    new Intl.DateTimeFormat(i18n.language, { weekday: 'long', day: 'numeric', month: 'long' }).format(new Date());
  const [today, setToday] = useState(say);
  useEffect(() => {
    setToday(say());
    const timer = window.setInterval(() => setToday(say()), MINUTE_MS);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [i18n.language]);
  return today.charAt(0).toLocaleUpperCase(i18n.language) + today.slice(1);
}

/** The newest things on the table, then what to decide, what is coming up and who turns up a lot. */
export default function Home() {
  const today = useToday();
  const arrivals = useResource(fetchArrivals, POLL_MS);
  const failed = useResource(fetchFailedOcr, POLL_MS);
  const queue = useResource(fetchQueueFigures, POLL_MS);
  const busy = queue.data ? queue.data.processing + queue.data.pending > 0 : false;
  const ocr = useResource(() => queueService.getOcrStatus().then((r) => r.data), POLL_MS);
  const lanes = arrivals.data;

  return (
    <>
      <PageHeader
        title={today}
        actions={
          <>
            <StatusLine
              today={lanes?.reduce((sum, lane) => sum + lane.today, 0)}
              week={lanes ? weekTotal(lanes) : undefined}
              queue={queue.data}
              isPaused={busy && (ocr.data?.is_paused ?? false)}
            />
            <MarkAllSeen kinds={HOME_KINDS} />
          </>
        }
      />
      <Latest />
      <div className={styles.panels}>
        <Decisions failed={failed} lanes={lanes} />
        <ComingUp />
        <OftenSeen />
      </div>
    </>
  );
}
