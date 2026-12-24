import { describe, expect, it } from 'vitest';
import { emailConfig, emailFromConfig, EMPTY_EMAIL, validateEmail, withEncryption } from '../emailForm';

const filled = { ...EMPTY_EMAIL, host: 'imap.example.com' };

describe('withEncryption', () => {
  it('changes the usual port with it and keeps one of your own', () => {
    expect(withEncryption(filled, 'starttls').port).toBe(143);
    expect(withEncryption({ ...filled, encryption: 'none', port: 143 }, 'tls').port).toBe(993);
    expect(withEncryption({ ...filled, port: 1993 }, 'starttls').port).toBe(1993);
  });
});

describe('the stored config', () => {
  it('comes back as it was', () => {
    const form = { ...filled, from_contains: ['evn'], max_age_days: 0, after_import: 'move' as const, move_to_folder: 'Hóa đơn' };
    expect(emailFromConfig(emailConfig(form))).toEqual(form);
  });

  it('forgets the folder when messages are not moved', () => {
    expect(emailConfig({ ...filled, move_to_folder: 'Done' }).move_to_folder).toBeNull();
  });

  it('falls back to the defaults for what is missing or unknown', () => {
    expect(emailFromConfig({ host: 'a', encryption: 'ssl', from_contains: 'x' })).toEqual({ ...EMPTY_EMAIL, host: 'a' });
  });
});

describe('validateEmail', () => {
  const errors = (patch: Partial<typeof filled>) => validateEmail({ ...filled, ...patch }, ['INBOX']);

  it('accepts a plain server name', () => {
    expect(errors({})).toEqual({});
    expect(errors({ host: ' 192.168.1.5 ' })).toEqual({});
  });

  it.each(['https://imap.example.com', 'imap.example.com:993', 'an@example.com', 'a b'])('refuses %s as a server', (host) => {
    expect(errors({ host })).toEqual({ host: 'host' });
  });

  it('keeps numbers in their range', () => {
    expect(errors({ port: 0, max_age_days: -1, min_image_kb: NaN })).toEqual({
      port: 'range',
      max_age_days: 'range',
      min_image_kb: 'range',
    });
  });

  it('wants another folder to move messages to', () => {
    expect(errors({ after_import: 'move' })).toEqual({ move_to_folder: 'required' });
    expect(errors({ after_import: 'move', move_to_folder: 'INBOX' })).toEqual({ move_to_folder: 'sameFolder' });
    expect(errors({ after_import: 'move', move_to_folder: 'Done' })).toEqual({});
  });
});
