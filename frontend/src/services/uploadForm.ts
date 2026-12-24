/**
 * Body of POST /documents. The file's own date goes ahead of the file, where the server needs it
 * by the time the file arrives: a photo without a date of its own is filed under it.
 */
export function uploadForm(file: File, languages: readonly string[] = []): FormData {
  const form = new FormData();
  const modified = new Date(file.lastModified);
  if (file.lastModified > 0 && !Number.isNaN(modified.getTime())) {
    form.append('original_modified_at', modified.toISOString());
  }
  languages.forEach((language, i) => form.append(`ocr_languages[${i}]`, language));
  form.append('file', file);
  return form;
}
