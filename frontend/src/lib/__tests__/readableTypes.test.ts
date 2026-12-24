import { UPLOAD_EXTENSIONS, typeFamilies, typeNames } from '../readableTypes';

const t = (_key: string, fallback: string) => fallback;

describe('typeNames', () => {
  test('names a type once, however it is spelled', () => {
    expect(typeNames(['pdf', 'jpg', 'jpeg', 'tif', 'tiff'])).toEqual(['PDF', 'JPG', 'TIFF']);
  });

  test('keeps the second spelling when it is the only one', () => {
    expect(typeNames(['jpeg'])).toEqual(['JPEG']);
  });
});

describe('typeFamilies', () => {
  test('everything that may be uploaded fits into eight names', () => {
    expect(typeFamilies(UPLOAD_EXTENSIONS, t)).toEqual([
      'PDF',
      'Word',
      'Excel',
      'PowerPoint',
      'OpenDocument',
      'pictures',
      'text',
      'web pages and data',
    ]);
  });

  test('a family with a type missing is told one by one, so nothing is promised that is refused', () => {
    expect(typeFamilies(['pdf', 'docx', 'png', 'jpg', 'epub'], t)).toEqual(['PDF', 'DOCX', 'PNG', 'JPG', 'EPUB']);
  });
});
