/** The MIME type of each file extension the server keeps and reads. */
const MIME_TYPES: Record<string, string> = {
  pdf: 'application/pdf',
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  heic: 'image/heic',
  heif: 'image/heif',
  webp: 'image/webp',
  gif: 'image/gif',
  bmp: 'image/bmp',
  tif: 'image/tiff',
  tiff: 'image/tiff',
  doc: 'application/msword',
  docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  odt: 'application/vnd.oasis.opendocument.text',
  ods: 'application/vnd.oasis.opendocument.spreadsheet',
  odp: 'application/vnd.oasis.opendocument.presentation',
  txt: 'text/plain',
  md: 'text/markdown',
  csv: 'text/csv',
  html: 'text/html',
  htm: 'text/html',
};

/** Kept too, though the server finds little or no text in them, or they are data, not documents. */
const OTHER_MIME_TYPES: Record<string, string> = {
  rtf: 'application/rtf',
  xls: 'application/vnd.ms-excel',
  ppt: 'application/vnd.ms-powerpoint',
  json: 'application/json',
  xml: 'application/xml',
  yaml: 'application/yaml',
  yml: 'application/yaml',
};

/** Every document and image type the server reads. */
export const READABLE_EXTENSIONS: string[] = Object.keys(MIME_TYPES);

/** What may be uploaded, for as long as the server has not said. */
export const UPLOAD_EXTENSIONS: string[] = [...READABLE_EXTENSIONS, ...Object.keys(OTHER_MIME_TYPES)];

export function mimeTypeOf(extension: string): string | undefined {
  return MIME_TYPES[extension] ?? OTHER_MIME_TYPES[extension];
}

/** Second spellings of a type, for lists people read. */
const SAME_AS: Record<string, string> = { jpeg: 'jpg', tif: 'tiff', htm: 'html', heif: 'heic', yml: 'yaml' };

/** Types people think of together. A name without a key is a product's and stays as it is. */
const FAMILIES: { name: string; key?: string; of: string[] }[] = [
  { name: 'PDF', of: ['pdf'] },
  { name: 'Word', of: ['doc', 'docx'] },
  { name: 'Excel', of: ['xls', 'xlsx'] },
  { name: 'PowerPoint', of: ['ppt', 'pptx'] },
  { name: 'OpenDocument', of: ['odt', 'ods', 'odp'] },
  { name: 'pictures', key: 'fileFamilies.pictures', of: ['jpg', 'png', 'heic', 'webp', 'gif', 'bmp', 'tiff'] },
  { name: 'text', key: 'fileFamilies.text', of: ['txt', 'md', 'csv', 'rtf'] },
  { name: 'web pages and data', key: 'fileFamilies.data', of: ['html', 'json', 'xml', 'yaml'] },
];

/** What may be added, in a few words: a family is named when all of it is taken, else its types one by one. */
export function typeFamilies(extensions: readonly string[], t: (key: string, fallback: string) => string): string[] {
  const names = typeNames(extensions);
  const taken = (ext: string) => names.includes(ext.toUpperCase());
  const whole = FAMILIES.filter((family) => family.of.every(taken));
  const known = new Set(whole.flatMap((family) => family.of.map((ext) => ext.toUpperCase())));
  return [...whole.map(({ name, key }) => (key ? t(key, name) : name)), ...names.filter((name) => !known.has(name))];
}

/** The types as people know them, each once: PDF, PNG, JPG… */
export function typeNames(extensions: readonly string[]): string[] {
  return extensions
    .filter((ext) => !(SAME_AS[ext] && extensions.includes(SAME_AS[ext])))
    .map((ext) => ext.toUpperCase());
}
