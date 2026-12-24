import type { FileType } from '../../types/generated';

/** The families of formats the File type filter offers. */
export const TYPE_GROUPS = ['pdf', 'image', 'office', 'text', 'other'] as const satisfies readonly FileType[];
export type TypeGroup = FileType;

export const TYPE_GROUP_LABELS: Record<TypeGroup, { key: string; fallback: string }> = {
  pdf: { key: 'library.type.pdf', fallback: 'PDF' },
  image: { key: 'library.type.image', fallback: 'Images' },
  office: { key: 'library.type.office', fallback: 'Office' },
  text: { key: 'library.type.text', fallback: 'Text' },
  other: { key: 'library.type.other', fallback: 'Other' },
};
