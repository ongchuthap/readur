import { useCallback, useEffect, useRef, useState } from 'react';
import {
  libraryCheckService,
  type FindingKind,
  type LibraryCheck,
  type LibraryFindings,
} from '../../../services/api/libraryCheck';

/** How often a running check is asked how far it is. */
export const CHECK_POLL_MS = 2000;
/** A list longer than this is for a backup, not for repairing by hand. */
export const FINDINGS_SHOWN = 200;

export type Findings = Record<FindingKind, LibraryFindings>;

const KINDS: readonly FindingKind[] = ['missing', 'damaged', 'left_over'];

/** The last check and what is wrong now; followed while a check runs. */
export function useLibraryCheck() {
  const [check, setCheck] = useState<LibraryCheck | null>(null);
  const [findings, setFindings] = useState<Findings | null>(null);
  const [failed, setFailed] = useState(false);
  const latest = useRef(0);

  const reload = useCallback(async () => {
    const mine = ++latest.current;
    try {
      const [status, ...lists] = await Promise.all([
        libraryCheckService.status(),
        ...KINDS.map((kind) => libraryCheckService.findings({ kind, limit: FINDINGS_SHOWN })),
      ]);
      if (mine !== latest.current) return;
      setCheck(status.data);
      setFindings({ missing: lists[0].data, damaged: lists[1].data, left_over: lists[2].data });
      setFailed(false);
    } catch {
      if (mine === latest.current) setFailed(true);
    }
  }, []);

  useEffect(() => {
    void reload();
    return () => {
      latest.current += 1;
    };
  }, [reload]);

  const running = check?.run?.state === 'running';
  useEffect(() => {
    if (!running) return undefined;
    const timer = window.setInterval(() => void reload(), CHECK_POLL_MS);
    return () => window.clearInterval(timer);
  }, [running, reload]);

  return { check, findings, failed, running, reload };
}
