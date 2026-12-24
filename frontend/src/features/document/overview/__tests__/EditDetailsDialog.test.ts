import { describe, expect, test } from 'vitest';
import type { DocumentProfile } from '../../../../types/generated';
import { changesFrom } from '../EditDetailsDialog';

const PROFILE: DocumentProfile = {
  document_id: 'd1',
  name: 'scan.pdf',
  source_filename: null,
  suggested_name: null,
  summary: 'Old',
  document_type: 'invoice',
  correspondent: null,
  document_number: '1204/QĐ-UBND',
  document_date: null,
  due_date: null,
  signer: null,
  language: 'vi',
  custom_metadata: { project: 'nhà', year: 2026 },
  locked_fields: [],
  ai_model: null,
  ai_input_truncated: false,
  analyzed_at: null,
  analysis_status: null,
  analysis_error: null,
};
const fields = {
  summary: 'Old',
  document_type: 'invoice',
  document_number: '1204/QĐ-UBND',
  correspondent: '',
  document_date: '',
  due_date: '',
  signer: '',
  language: 'vi',
};
const custom = [
  { id: 0, key: 'project', value: 'nhà' },
  { id: 1, key: 'year', value: '2026' },
];

describe('changesFrom', () => {
  test('an untouched form changes nothing, so nothing gets locked', () => {
    expect(changesFrom(PROFILE, { name: 'scan.pdf', fields, custom })).toEqual({});
  });

  test('sends edits, clears emptied fields and drops removed keys', () => {
    expect(
      changesFrom(PROFILE, {
        name: ' Hóa đơn ',
        fields: { ...fields, summary: '', correspondent: 'EVN', signer: 'Lê Thị Na' },
        custom: [{ id: 0, key: 'project', value: 'cơ quan' }, { id: 5, key: ' ', value: 'x' }],
      }),
    ).toEqual({
      name: 'Hóa đơn',
      summary: null,
      correspondent: 'EVN',
      signer: 'Lê Thị Na',
      custom_metadata: { project: 'cơ quan', year: null },
    });
  });
});
