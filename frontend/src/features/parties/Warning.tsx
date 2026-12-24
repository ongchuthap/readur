import { useTranslation } from 'react-i18next';
import { Warning as WarningIcon } from '../../ui/icons';
import styles from './Parties.module.css';

/** Something about a value that does not add up. */
export function Warning({ code }: { code: string }) {
  const { t } = useTranslation();
  const said: Record<string, string> = {
    id_length: t('parties.warnings.id_length', 'Check it: an ID number has 9 or 12 digits.'),
    id_birth_year: t('parties.warnings.id_birth_year', 'Check it: the number does not match the year of birth.'),
    id_sex: t('parties.warnings.id_sex', 'Check it: the number does not match the sex.'),
    tax_code: t('parties.warnings.tax_code', 'Check it: this is not a valid Vietnamese tax code.'),
    account_format: t('parties.warnings.account_format', 'Check it: this service gives out other numbers or names.'),
  };
  return (
    <span className={styles.warning}>
      <WarningIcon fontSize="inherit" aria-hidden="true" />
      {said[code] ?? code}
    </span>
  );
}
