import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import type { LabelData } from '../../labels/Label';
import { holdPage } from '../../../lib/holdPage';
import { useUploadQueue, type UploadQueue } from './useUploadQueue';

export interface LanguageChoice {
  languages: string[];
  primary: string;
}

export interface Uploads {
  queue: UploadQueue;
  /** Labels every uploaded file gets. */
  labels: LabelData[];
  setLabels: (labels: LabelData[]) => void;
  /** Languages picked for these uploads; null leaves it to the saved settings. */
  languageChoice: LanguageChoice | null;
  chooseLanguages: (choice: LanguageChoice) => void;
}

const UploadContext = createContext<Uploads | null>(null);

const primaryFirst = ({ languages, primary }: LanguageChoice) =>
  languages.includes(primary) ? [primary, ...languages.filter((l) => l !== primary)] : languages;

/**
 * Files being added, and what applies to them. Kept above the pages, so looking at another tab or
 * page neither stops an upload nor forgets the files still waiting.
 */
export function UploadProvider({ children }: { children: ReactNode }) {
  const [labels, setLabels] = useState<LabelData[]>([]);
  const [languageChoice, chooseLanguages] = useState<LanguageChoice | null>(null);
  const chosen = useRef({ labels, languageChoice });
  chosen.current = { labels, languageChoice };
  const queue = useUploadQueue(() => ({
    labelIds: chosen.current.labels.map((label) => label.id),
    languages: chosen.current.languageChoice ? primaryFirst(chosen.current.languageChoice) : [],
  }));

  const unfinished = queue.items.some((i) => i.status === 'pending' || i.status === 'uploading');
  useEffect(() => (unfinished ? holdPage() : undefined), [unfinished]);

  return (
    <UploadContext.Provider value={{ queue, labels, setLabels, languageChoice, chooseLanguages }}>
      {children}
    </UploadContext.Provider>
  );
}

export function useUploads(): Uploads {
  const uploads = useContext(UploadContext);
  if (!uploads) throw new Error('useUploads must be used inside UploadProvider');
  return uploads;
}
