import type { TFunction } from 'i18next';

interface EmailFailure {
  key: string;
  fallback: string;
  /** What the server calls it in a stored error (src/services/email/error.rs). */
  test: RegExp;
}

/** Why a mailbox could not be read, by the code a connection test answers with. */
export const EMAIL_FAILURES: Readonly<Record<string, EmailFailure>> = {
  app_password: {
    test: /wants an app password/i,
    key: 'emailSource.errors.appPassword',
    fallback: 'This provider wants an app password. Create one in the security settings of your mail account.',
  },
  passwords_off: {
    test: /no longer lets programs sign in/i,
    key: 'emailSource.errors.passwordsOff',
    fallback: 'This provider no longer lets programs sign in with a password, so Readur cannot read this mailbox.',
  },
  needs_encryption: {
    test: /only accepts a password over an encrypted/i,
    key: 'emailSource.errors.needsEncryption',
    fallback: 'The mail server only takes a password over an encrypted connection. Choose TLS or STARTTLS.',
  },
  wrong_password: {
    test: /mail server refused the user name or the password/i,
    key: 'emailSource.errors.wrongPassword',
    fallback: 'The user name or the password is wrong. If two-step sign-in is on, you need an app password.',
  },
  key_changed: {
    test: /enter the password again/i,
    key: 'emailSource.errors.keyChanged',
    fallback: 'The stored password can no longer be read. Enter it again.',
  },
  folder_missing: {
    test: /was not found in the mailbox/i,
    key: 'emailSource.errors.folderMissing',
    fallback: 'A folder is not in this mailbox. Choose from the folders it has.',
  },
  certificate: {
    test: /certificate of the mail server/i,
    key: 'emailSource.errors.certificate',
    fallback: "The certificate of the mail server isn't trusted, has expired or belongs to another address.",
  },
  no_starttls: {
    test: /does not offer STARTTLS/i,
    key: 'emailSource.errors.noStartTls',
    fallback: 'The mail server does not offer STARTTLS on this port. Try TLS on port 993.',
  },
  tls: {
    test: /encrypted connection \(TLS\) could not/i,
    key: 'emailSource.errors.tls',
    fallback: 'The encrypted connection could not be set up. Check the port and the encryption.',
  },
  timeout: {
    test: /mail server did not answer in time/i,
    key: 'emailSource.errors.timeout',
    fallback: 'The mail server did not answer. Check the port and the encryption.',
  },
  unreachable: {
    test: /mail server could not be reached/i,
    key: 'emailSource.errors.unreachable',
    fallback: "Can't reach the mail server. Check its address and the port.",
  },
  dropped: {
    test: /connection to the mail server broke off/i,
    key: 'emailSource.errors.dropped',
    fallback: 'The connection to the mail server broke off. The rest is read next time.',
  },
};

/** The answer to a connection test in the reader's language, or as the server wrote it. */
export function connectionTestText(
  t: TFunction,
  answer: { code?: string | null; message?: string; folders?: string[]; success?: boolean } | undefined,
): string | undefined {
  const failure = answer?.code ? EMAIL_FAILURES[answer.code] : undefined;
  if (failure) return t(failure.key, failure.fallback);
  if (answer?.success && answer.folders) {
    return t('emailSource.connected', 'Connected. Now tick the mail folders to read.');
  }
  return answer?.message;
}
