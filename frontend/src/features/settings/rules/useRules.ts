import { useCallback, useEffect, useRef, useState } from 'react';
import { ruleService, type Rule } from '../../../services/api';

/** How often the list is read again while a rule is at work. */
const WATCH_MS = 2_500;
/** A changed rule starts at once; its first documents show within this time. */
const SETTLE_MS = 12_000;

/** The user's rules. `watch` follows what a rule just saved or started does. */
export function useRules() {
  const [rules, setRules] = useState<Rule[] | null>(null);
  const [failed, setFailed] = useState(false);
  const watchUntil = useRef(0);
  const [watching, setWatching] = useState(false);

  const reload = useCallback(async () => {
    try {
      const res = await ruleService.list();
      if (Array.isArray(res?.data)) setRules(res.data);
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }, []);

  const watch = useCallback(() => {
    watchUntil.current = Date.now() + SETTLE_MS;
    setWatching(true);
    void reload();
  }, [reload]);

  useEffect(() => void reload(), [reload]);

  const running = rules?.some((r) => r.running) ?? false;
  useEffect(() => {
    if (!running && !watching) return;
    const timer = setInterval(() => {
      if (Date.now() > watchUntil.current) setWatching(false);
      void reload();
    }, WATCH_MS);
    return () => clearInterval(timer);
  }, [running, watching, reload]);

  return { rules, failed, reload, watch };
}
