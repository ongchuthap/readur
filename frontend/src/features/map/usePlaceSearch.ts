import { useCallback, useEffect, useRef, useState } from 'react';
import { mapService } from '../../services/api';
import type { FoundPlace } from '../../types/generated';

const DELAY_MS = 350;

/**
 * Places for what is being typed, from the names the server knows by itself. `askOnline` also asks
 * the geocoder, which is somebody else's server: only when the person says so.
 */
export function usePlaceSearch(words: string) {
  const [found, setFound] = useState<FoundPlace[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [isAsking, setAsking] = useState(false);
  const turn = useRef(0);

  const ask = useCallback(
    async (online: boolean) => {
      turn.current += 1;
      const mine = turn.current;
      setAsking(online);
      try {
        const { data } = await mapService.search(words, online);
        if (mine !== turn.current) return;
        setFound(data);
        setFailed(false);
      } catch {
        if (mine === turn.current) setFailed(true);
      }
      if (mine === turn.current) setAsking(false);
    },
    [words],
  );

  useEffect(() => {
    // Answers to earlier words no longer count.
    turn.current += 1;
    setFailed(false);
    setAsking(false);
    if (!words) {
      setFound(null);
      return undefined;
    }
    const timer = setTimeout(() => void ask(false), DELAY_MS);
    return () => clearTimeout(timer);
  }, [words, ask]);

  useEffect(
    () => () => {
      turn.current += 1;
    },
    [],
  );

  return { found, failed, isAsking, askOnline: () => void ask(true), clear: () => setFound(null) };
}
