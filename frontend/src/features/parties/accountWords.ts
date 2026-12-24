import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, ErrorCodes, ErrorHelper } from '../../services/api';
import type { AccountState, AfterDeath, LoginRole, NotAnAccount, TwoFactor } from '../../types/generated';

/** The fixed answers about an account, in words. */
export function useAccountWords() {
  const { t } = useTranslation();
  const state: Record<AccountState, string> = {
    active: t('accounts.state.active', 'In use'),
    rarely_used: t('accounts.state.rarely_used', 'Rarely used'),
    locked: t('accounts.state.locked', 'Locked'),
    compromised: t('accounts.state.compromised', 'Taken over by somebody else'),
    closed: t('accounts.state.closed', 'Closed'),
    memorial: t('accounts.state.memorial', 'In memory'),
  };
  const twoFactor: Record<TwoFactor, string> = {
    none: t('accounts.twoFactor.none', 'None'),
    sms: t('accounts.twoFactor.sms', 'Code by SMS'),
    app: t('accounts.twoFactor.app', 'Code from an app'),
    hardware_key: t('accounts.twoFactor.hardware_key', 'Security key'),
    passkey: t('accounts.twoFactor.passkey', 'Passkey'),
    unknown: t('accounts.twoFactor.unknown', 'Not known'),
  };
  const afterDeath: Record<AfterDeath, string> = {
    keep: t('accounts.afterDeath.keep', 'Keep it'),
    delete: t('accounts.afterDeath.delete', 'Delete it'),
    hand_over: t('accounts.afterDeath.hand_over', 'Hand it over'),
    download: t('accounts.afterDeath.download', 'Download what is in it'),
  };
  const role: Record<LoginRole, string> = {
    login: t('accounts.role.login', 'Sign in'),
    recovery: t('accounts.role.recovery', 'Get back in'),
    second_factor: t('accounts.role.second_factor', 'Receive codes'),
  };
  const problem: Record<NotAnAccount, string> = {
    other_page: t('accounts.problem.other_page', 'This link opens a group, a post or another page, not somebody’s account.'),
    short_link: t('accounts.problem.short_link', 'A short link does not say whose account it is. It is kept as it is; add the number or user name if you know it.'),
    misread_code: t('accounts.problem.misread_code', 'The payment code was not read correctly. Copy it again.'),
    no_account_in_code: t('accounts.problem.no_account_in_code', 'This payment code is of a shop or a card and has no account number.'),
    collection_number: t('accounts.problem.collection_number', 'This number was made for one payment. It is not the receiver’s own account.'),
  };
  const refused = refusedIn(t);
  return { state, twoFactor, afterDeath, role, problem, refused };
}

const refusedIn = (t: TFunction) =>
  t(
    'accounts.refused',
    'This looks like a password, a PIN, a code or a whole card number. Readur does not store those. Write where it is kept instead.',
  );

/** Why a fact, or an account, was not saved. */
export function useSaveError({ isAccount = false } = {}) {
  const { t } = useTranslation();
  return (err: unknown) => {
    if (ErrorHelper.isErrorCode(err, ErrorCodes.SECRET_REFUSED)) return refusedIn(t);
    if (isAccount && ErrorHelper.isErrorCode(err, ErrorCodes.CONFLICT)) {
      return t('accounts.alreadyThere', 'This account is already on the record, or you rejected it before.');
    }
    return apiErrorMessage(err) ?? t('parties.saveFailed', 'Could not save the change');
  };
}
