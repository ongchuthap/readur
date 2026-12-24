/** The part of the source form that only a mailbox has: its state, its config and its rules. */
import type { EmailAfterImport, EmailEncryption } from '../types/generated';

export interface EmailFormData {
  host: string;
  port: number;
  encryption: EmailEncryption;
  from_contains: string[];
  subject_contains: string[];
  file_patterns: string[];
  exclude_patterns: string[];
  max_age_days: number;
  min_image_kb: number;
  inline_images: boolean;
  after_import: EmailAfterImport;
  move_to_folder: string;
}

/** The lists of the e-mail fields. */
export type EmailListKey = 'from_contains' | 'subject_contains' | 'file_patterns' | 'exclude_patterns';

export const EMAIL_LISTS: readonly EmailListKey[] = [
  'from_contains',
  'subject_contains',
  'file_patterns',
  'exclude_patterns',
];

export const INBOX = 'INBOX';
const TLS_PORT = 993;
const PLAIN_PORT = 143;
const MAX_PORT = 65535;
export const MAX_AGE_DAYS = 3650;
export const MAX_IMAGE_KB = 100 * 1024;

export const EMPTY_EMAIL: EmailFormData = {
  host: '',
  port: TLS_PORT,
  encryption: 'tls',
  from_contains: [],
  subject_contains: [],
  file_patterns: [],
  exclude_patterns: [],
  max_age_days: 30,
  min_image_kb: 20,
  inline_images: false,
  after_import: 'nothing',
  move_to_folder: '',
};

export const portOf = (encryption: EmailEncryption) => (encryption === 'tls' ? TLS_PORT : PLAIN_PORT);

/** Another encryption usually means another port; a port of one's own is kept. */
export function withEncryption(form: EmailFormData, encryption: EmailEncryption): EmailFormData {
  const port = form.port === portOf(form.encryption) ? portOf(encryption) : form.port;
  return { ...form, encryption, port };
}

const oneOf = <T extends string>(value: unknown, known: readonly T[], fallback: T): T =>
  known.includes(value as T) ? (value as T) : fallback;
const texts = (value: unknown): string[] =>
  Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string') : [];
const number = (value: unknown, fallback: number) => (typeof value === 'number' ? value : fallback);

export function emailFromConfig(config: Record<string, unknown>): EmailFormData {
  return {
    host: typeof config.host === 'string' ? config.host : '',
    port: number(config.port, TLS_PORT),
    encryption: oneOf(config.encryption, ['tls', 'starttls', 'none'] as const, 'tls'),
    from_contains: texts(config.from_contains),
    subject_contains: texts(config.subject_contains),
    file_patterns: texts(config.file_patterns),
    exclude_patterns: texts(config.exclude_patterns),
    max_age_days: number(config.max_age_days, EMPTY_EMAIL.max_age_days),
    min_image_kb: number(config.min_image_kb, EMPTY_EMAIL.min_image_kb),
    inline_images: config.inline_images === true,
    after_import: oneOf(config.after_import, ['nothing', 'mark_read', 'move'] as const, 'nothing'),
    move_to_folder: typeof config.move_to_folder === 'string' ? config.move_to_folder : '',
  };
}

export function emailConfig(form: EmailFormData) {
  return {
    ...form,
    host: form.host.trim(),
    move_to_folder: form.after_import === 'move' ? form.move_to_folder.trim() : null,
  };
}

export type EmailField = 'host' | 'port' | 'max_age_days' | 'min_image_kb' | 'move_to_folder';
export type EmailErrorCode = 'required' | 'host' | 'range' | 'sameFolder';
export type EmailErrors = Partial<Record<EmailField, EmailErrorCode>>;

const isWhole = (value: number, min: number, max: number) =>
  Number.isInteger(value) && value >= min && value <= max;

export function validateEmail(form: EmailFormData, folders: string[]): EmailErrors {
  const errors: EmailErrors = {};
  const host = form.host.trim();
  if (!host) errors.host = 'required';
  else if (/[\s/@]|:\d+$/.test(host)) errors.host = 'host';
  if (!isWhole(form.port, 1, MAX_PORT)) errors.port = 'range';
  if (!isWhole(form.max_age_days, 0, MAX_AGE_DAYS)) errors.max_age_days = 'range';
  if (!isWhole(form.min_image_kb, 0, MAX_IMAGE_KB)) errors.min_image_kb = 'range';
  if (form.after_import === 'move') {
    const target = form.move_to_folder.trim();
    if (!target) errors.move_to_folder = 'required';
    else if (folders.includes(target)) errors.move_to_folder = 'sameFolder';
  }
  return errors;
}
