import { useEffect, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { ErrorCodes, ErrorHelper, partyService } from '../../services/api';
import type { PartyKind, Recognised, Service } from '../../types/generated';
import { Button, Notice, SearchField, TruncatedText } from '../../ui';
import { Add } from '../../ui/icons';
import { useAccountWords } from './accountWords';
import { shortName, type Services } from './services';
import styles from './Accounts.module.css';

const READ_DELAY_MS = 250;
/** What may hold an account rather than a service's name: a digit, a link, an address, a user name. */
const MAY_HOLD_ACCOUNT = /\d|[./@:_]/;

export interface Picked {
  /** Null for one Readur does not know. */
  service: Service | null;
  /** Its name, when Readur does not know it. */
  provider: string;
  read: Recognised | null;
}

export interface ServicePickerProps {
  kind: PartyKind;
  /** Only services of this field of the catalogue. */
  field?: string | null;
  services: Services;
  onPick: (picked: Picked) => void;
}

/** One line to paste a link into, or to find the service by name. */
export function ServicePicker({ kind, field, services, onPick }: ServicePickerProps) {
  const { t } = useTranslation();
  const words = useAccountWords();
  const [text, setText] = useState('');
  const { read, isRefused } = useRecognised(text);
  const typed = text.trim();
  const found = services.find(read?.service);
  const offered = found ? [] : services.offered(kind, typed, typed ? null : field);
  // A bare number is no name of a service; it is kept for the one chosen next.
  const provider = typed && !found && !read?.identifier && !read?.url ? typed : '';
  const isNamed = offered.some((s) => s.name.toLowerCase() === provider.toLowerCase());

  const pick = (service: Service | null) => onPick({ service, provider: service ? '' : provider, read });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const first = found ?? offered[0];
    if (typed && first) pick(first);
  };

  return (
    <form className={styles.picker} onSubmit={submit}>
      <SearchField
        label={t('accounts.pick', 'Paste a link, or choose the service')}
        placeholder={t('accounts.pickPlaceholder', 'facebook.com/…, a payment code, or a name')}
        value={text}
        onChange={setText}
        autoFocus
      />
      {isRefused ? <Notice tone="warning">{words.refused}</Notice> : null}
      {read?.problem ? <Notice tone="warning">{words.problem[read.problem]}</Notice> : null}
      {found ? (
        <Button className={styles.found} onPress={() => pick(found)}>
          {services.mark(found)}
          <span className={styles.foundWords}>
            <span className={styles.serviceName}>{found.name}</span>
            <span className={styles.hint}>
              {[read?.identifier, read?.holder ?? read?.display_name].filter(Boolean).join(', ') || services.identifiedBy(found)}
            </span>
          </span>
        </Button>
      ) : null}
      {offered.length > 0 ? (
        <ul className={styles.services}>
          {offered.map((service) => (
            <li key={service.key}>
              <Button variant="ghost" className={styles.service} onPress={() => pick(service)}>
                {services.mark(service)}
                <span className={styles.choice}>{shortName(service.name)}</span>
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
      {provider && !isNamed ? (
        <Button variant="ghost" className={styles.unknown} icon={<Add fontSize="inherit" />} onPress={() => pick(null)}>
          <TruncatedText>{t('accounts.unknown', { name: provider, defaultValue: 'Another service: “{{name}}”' })}</TruncatedText>
        </Button>
      ) : null}
      {typed ? null : <p className={styles.hint}>{t('accounts.pickMore', 'There are many more: type a name to find them.')}</p>}
    </form>
  );
}

/** What the server makes of a pasted line. */
function useRecognised(text: string) {
  const [state, setState] = useState<{ read: Recognised | null; isRefused: boolean }>({ read: null, isRefused: false });
  const line = text.trim();
  useEffect(() => {
    if (!MAY_HOLD_ACCOUNT.test(line)) {
      setState({ read: null, isRefused: false });
      return undefined;
    }
    let live = true;
    const timer = setTimeout(() => {
      partyService
        .recognise(line)
        .then(({ data }) => live && setState({ read: data, isRefused: false }))
        .catch((err) => live && setState({ read: null, isRefused: ErrorHelper.isErrorCode(err, ErrorCodes.SECRET_REFUSED) }));
    }, READ_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [line]);
  return state;
}
