/** Endings a file name gets from its format, which say nothing the thumbnail does not already show. */
const KNOWN = new Set(
  ('pdf doc docx odt rtf txt md csv xls xlsx ods ppt pptx odp html htm eml msg epub json xml log ' +
    'jpg jpeg png gif bmp tif tiff webp heic heif').split(' '),
);

/** A document's name as shown to people: without the file ending, unless nothing would be left. */
export function documentTitle(name: string): string {
  const dot = name.lastIndexOf('.');
  if (dot <= 0 || !KNOWN.has(name.slice(dot + 1).toLowerCase())) return name;
  return name.slice(0, dot).trim() || name;
}
