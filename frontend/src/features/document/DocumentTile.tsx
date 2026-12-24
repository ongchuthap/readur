import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { documentTitle } from '../../lib/documentTitle';
import { shortType } from '../../lib/fileType';
import { formatRelativeTime } from '../../lib/relativeTime';
import type { DocumentGlance } from '../../types/generated';
import { DocumentCard, StatusMark, type CardLabel, type DocumentCardProps } from '../../ui';
import { isBulkArrival, useBulkArrivals } from '../board/litFeeders';
import { useShownLit } from '../board/litStore';
import { litTagOf } from '../board/litTag';
import { DocumentThumbnail } from './DocumentThumbnail';
import { ocrState } from './format';

/** The fields of a document its tile reads. */
export interface TileDocument {
  id: string;
  original_filename?: string | null;
  filename?: string;
  mime_type?: string;
  created_at?: string;
  ocr_status?: string | null;
  ocr_progress_current?: number;
  ocr_progress_total?: number;
  labels?: readonly CardLabel[];
  glance?: DocumentGlance;
}

const A4 = 0.7071;
/** Panoramas and receipts would take a whole row, or a sliver of one. */
const NARROWEST = 0.55;
const WIDEST = 1.9;

const fileName = (doc: TileDocument) => doc.original_filename || doc.filename || '';

/** Width divided by height as shown on a shelf: a picture's own, A4 for the page of anything else. */
export function tileRatio(glance: DocumentGlance | undefined): number {
  if (!glance?.width || !glance.height) return A4;
  return Math.min(WIDEST, Math.max(NARROWEST, glance.width / glance.height));
}

/** "3 thg 11", with the year when it is not this one. The server's dates carry no time zone. */
export function shortDay(day: string, locale: string, now = new Date()): string {
  const date = new Date(`${day.slice(0, 10)}T00:00:00Z`);
  if (Number.isNaN(date.getTime())) return '';
  const year = date.getUTCFullYear() === now.getFullYear() ? undefined : 'numeric';
  return new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short', year, timeZone: 'UTC' }).format(date);
}

/** The quiet line: its deadline ahead, who sent it and when, or when and where; what is known at
 * once when nothing is. */
export function tileMeta(
  doc: TileDocument,
  locale: string,
  now = Date.now(),
  dueText: (day: string) => string = (day) => day,
): string {
  const { glance } = doc;
  const day = (value: string | null | undefined) => (value ? shortDay(value, locale, new Date(now)) : null);
  // One that is past says nothing of whether it was met.
  const deadline = (value: string | null | undefined) =>
    value && new Date(`${value}T23:59:59`).getTime() >= now ? dueText(shortDay(value, locale, new Date(now))) : null;
  const known = glance?.is_photo
    ? [day(glance.taken_at), glance.place]
    : [deadline(glance?.due_date), glance?.correspondent || glance?.document_type, day(glance?.document_date)];
  const said = known.filter(Boolean);
  if (said.length > 0) return said.join(', ');
  return [shortType(doc.mime_type ?? ''), formatRelativeTime(doc.created_at, { locale, now })].filter(Boolean).join(', ');
}

function Reading({ doc }: { doc: TileDocument }) {
  const total = doc.ocr_progress_total ?? 0;
  const progress = total > 0 ? { current: doc.ocr_progress_current ?? 0, total } : undefined;
  return <StatusMark state={ocrState(doc.ocr_status)} progress={progress} size="sm" />;
}

export interface DocumentTileProps
  extends Pick<
    DocumentCardProps,
    'href' | 'routerOptions' | 'onOpen' | 'isSelected' | 'onSelectionChange' | 'selectLabel' | 'quickActions' | 'as'
  > {
  doc: TileDocument;
  /** `shelf` keeps each thing's own shape at one height; `grid` crops all to the same two shapes. */
  layout?: 'grid' | 'shelf';
  /** Said instead of who and when, e.g. where a search matched. */
  meta?: ReactNode;
}

/** A document or photo as it lies on Home, in the library and in a group. */
export function DocumentTile({ doc, layout = 'grid', meta, ...card }: DocumentTileProps) {
  const { t, i18n } = useTranslation();
  const { lit, reason } = useShownLit('document', doc.id);
  // One of many that came in at once: new, though not flagged on its own.
  const inBulk = useBulkArrivals() > 0 && isBulkArrival(doc.id);
  const name = fileName(doc);
  const state = ocrState(doc.ocr_status);
  const isPhoto = doc.glance?.is_photo ?? false;
  // A photo without words on it is not a failure worth showing.
  const status = state === 'completed' || (isPhoto && state === 'failed') ? undefined : <Reading doc={doc} />;
  const words = { new: t('board.tag.new', 'New'), changed: t('board.tag.changed', 'Changed') };
  const tag = lit ? litTagOf(reason) : inBulk ? 'new' : null;
  return (
    <DocumentCard
      {...card}
      title={documentTitle(name)}
      fullName={name}
      kind={isPhoto ? 'photo' : 'paper'}
      ratio={layout === 'shelf' ? tileRatio(doc.glance) : undefined}
      thumbnail={<DocumentThumbnail documentId={doc.id} mimeType={doc.mime_type ?? ''} size="page" />}
      meta={meta ?? tileMeta(doc, i18n.language, Date.now(), (day) => t('library.due.on', { day, defaultValue: 'Due {{day}}' }))}
      status={status}
      labels={doc.labels}
      newLabel={tag ? words[tag] : undefined}
    />
  );
}
