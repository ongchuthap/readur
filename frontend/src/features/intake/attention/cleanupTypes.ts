/** Body of the cleanup endpoints (DELETE /documents/cleanup/*), in preview or delete mode. */
export interface CleanupDocument {
  id: string;
  filename: string;
  original_filename?: string | null;
  file_size?: number;
  ocr_confidence?: number | null;
  ocr_status?: string | null;
  created_at: string;
}

export interface CleanupResponse {
  success?: boolean;
  message: string;
  /** Missing from an older server: then nothing is known to match, and nothing may be deleted. */
  matched_count?: number;
  deleted_documents?: string[];
  in_trash?: boolean;
  deleted_count?: number;
  document_ids?: string[];
  documents?: CleanupDocument[];
}

/** How many rows of a preview are listed; the rest are counted. */
export const PREVIEW_ROWS = 20;

/** How many documents a preview found. */
export function matchedCount(preview: CleanupResponse | null): number {
  return preview?.matched_count ?? 0;
}
