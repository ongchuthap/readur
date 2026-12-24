import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { DependentAccounts, PartyFact, PartyRecord } from '../../types/generated';
import { Button, EmptyState, IconButton, useToast } from '../../ui';
import { Add, ContentCopy, Delete, Edit, KeyRound } from '../../ui/icons';
import { copyText } from '../../lib/copyText';
import { ConfirmDialog } from '../intake/shared/parts';
import { AccountRow } from './AccountRow';
import type { Catalogue } from './catalogue';
import { partyHref } from './party';
import { shortName, type Services } from './services';
import { useAct } from './useAct';
import { useLoaded } from './useLoaded';
import { useWhole } from './useWhole';
import styles from './Parties.module.css';

/** The accounts recorded and checked, whichever field they are in. */
export const accountsOf = (record: PartyRecord, catalogue: Catalogue): PartyFact[] =>
  record.facts.filter((f) => f.status === 'accepted' && catalogue.find(record.kind, f.field)?.shape === 'account');

/** Accounts by kind of service, those of services nobody knows last. */
function byCategory(accounts: readonly PartyFact[], services: Services) {
  const of = (fact: PartyFact) => services.categoryOf(services.find(fact.service));
  const groups = services.categories.map((category) => ({
    key: category.key,
    name: services.nameOfCategory(category),
    accounts: accounts.filter((fact) => of(fact)?.key === category.key),
  }));
  const rest = accounts.filter((fact) => !of(fact));
  return { groups: groups.filter((g) => g.accounts.length > 0), rest };
}

export interface AccountsProps {
  record: PartyRecord;
  catalogue: Catalogue;
  services: Services;
  reveal: boolean;
  onAdd: () => void;
  onEdit: (account: PartyFact) => void;
}

/** Every account of a person or organisation, and what hangs on each phone number and email. */
export function Accounts({ record, catalogue, services, reveal, onAdd, onEdit }: AccountsProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const { act, busy } = useAct();
  const whole = useWhole(record.id);
  const [deleting, setDeleting] = useState<PartyFact | null>(null);
  const accounts = accountsOf(record, catalogue);
  const nameOf = (fact: PartyFact) => services.nameOf(fact) ?? catalogue.fieldName(record.kind, fact.field, fact.label);

  const add = (
    <Button size="sm" variant="primary" icon={<Add fontSize="inherit" />} onPress={onAdd}>
      {t('accounts.add', 'Add account')}
    </Button>
  );
  if (accounts.length === 0) {
    return (
      <EmptyState
        icon={<KeyRound />}
        title={t('accounts.none', 'No accounts yet')}
        description={t(
          'accounts.noneHint',
          'Zalo, Facebook, email, banks, electricity: paste a link or choose the service. Passwords are never stored.',
        )}
        action={add}
      />
    );
  }

  const copy = async (fact: PartyFact) => {
    const said = await whole(fact);
    if (!said) return;
    try {
      await copyText(said.identifier ?? said.value);
      toast.show({ title: t('accounts.copied', { name: nameOf(fact), defaultValue: '{{name}} copied' }), tone: 'success' });
    } catch {
      toast.show({ title: t('accounts.copyFailed', 'The browser did not allow copying'), tone: 'danger' });
    }
  };
  const edit = async (fact: PartyFact) => {
    const said = await whole(fact);
    if (said) onEdit(said);
  };
  const { groups, rest } = byCategory(accounts, services);
  const others = { key: 'other', name: t('accounts.others', 'Other services'), accounts: rest };

  return (
    <div className={styles.stack}>
      <div>{add}</div>
      {[...groups, ...(rest.length > 0 ? [others] : [])].map((group) => (
        <section key={group.key} aria-label={group.name} className={styles.group}>
          <h3 className={styles.heading}>{group.name}</h3>
          <ul className={styles.list}>
            {group.accounts.map((fact) => {
              const name = nameOf(fact);
              return (
                <AccountRow
                  key={fact.id}
                  fact={fact}
                  catalogue={catalogue}
                  services={services}
                  actions={
                    <>
                      {fact.identifier || fact.value ? (
                        <IconButton
                          size="sm"
                          label={t('accounts.copy', { name, defaultValue: 'Copy {{name}}' })}
                          icon={<ContentCopy fontSize="small" />}
                          onPress={() => void copy(fact)}
                        />
                      ) : null}
                      <IconButton
                        size="sm"
                        label={t('parties.edit', { name, defaultValue: 'Edit {{name}}' })}
                        icon={<Edit fontSize="small" />}
                        onPress={() => void edit(fact)}
                      />
                      <IconButton
                        size="sm"
                        label={t('parties.delete', { name, defaultValue: 'Delete {{name}}' })}
                        icon={<Delete fontSize="small" />}
                        onPress={() => setDeleting(fact)}
                      />
                    </>
                  }
                />
              );
            })}
          </ul>
        </section>
      ))}
      <IfLost record={record} nameOf={nameOf} reveal={reveal} />
      <ConfirmDialog
        isOpen={deleting !== null}
        onOpenChange={(open) => !open && setDeleting(null)}
        title={t('parties.deleteFact', { name: deleting ? nameOf(deleting) : '', defaultValue: 'Delete “{{name}}”?' })}
        confirmLabel={t('common.actions.delete')}
        isPending={busy}
        onConfirm={async () => {
          if (deleting) await act(() => partyService.deleteFact(deleting.id));
          setDeleting(null);
        }}
      >
        <p className={styles.hint}>{t('accounts.deleteHint', 'Only what is recorded here goes. The account itself is not closed.')}</p>
      </ConfirmDialog>
    </div>
  );
}

interface Hanging extends DependentAccounts {
  contact: PartyFact;
}

/** What would be out of reach without each phone number and email. */
function IfLost({ record, nameOf, reveal }: { record: PartyRecord; nameOf: (fact: PartyFact) => string; reveal: boolean }) {
  const { t } = useTranslation();
  const contacts = record.facts.filter((f) => ['phone', 'email'].includes(f.field) && f.status === 'accepted');
  const key = contacts.length > 0 ? `${contacts.map((c) => c.id).join(' ')} ${reveal}` : null;
  const { data } = useLoaded<Hanging[]>(key, async () => {
    const answers = await Promise.all(contacts.map((contact) => partyService.accountsOf(contact.id, reveal)));
    return { data: answers.map((answer, i) => ({ ...answer.data, contact: contacts[i] })) };
  });
  const hanging = (data ?? []).filter((d) => d.accounts.length + d.hidden > 0);
  if (hanging.length === 0) return null;
  const title = t('accounts.ifLost', 'If this number or email is lost');
  return (
    <section aria-label={title} className={styles.group}>
      <h3 className={styles.heading}>{title}</h3>
      <ul className={styles.list}>
        {hanging.map(({ contact, accounts, hidden }) => (
          <li key={contact.id} className={styles.fact}>
            <span className={styles.label}>{contact.value}</span>
            <span className={styles.rowMain}>
              {accounts.map(({ account }) => (
                <span key={account.id} className={styles.value}>
                  {nameOf(account)}
                  {account.party.id === record.id ? null : (
                    <>
                      {' ('}
                      <Link to={partyHref(account.party)} className={styles.link}>
                        {account.party.name}
                      </Link>
                      {')'}
                    </>
                  )}
                </span>
              ))}
              {hidden > 0 ? (
                <span className={styles.hint}>
                  {t('accounts.hidden', {
                    count: hidden,
                    defaultValue_one: '{{count}} more is hidden',
                    defaultValue_other: '{{count}} more are hidden',
                  })}
                </span>
              ) : null}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** How many services the summary names. */
const NAMED = 5;

export interface AccountsSummaryProps {
  record: PartyRecord;
  catalogue: Catalogue;
  services: Services;
  onShow: () => void;
  onAdd: () => void;
}

/** One line for all accounts among the other facts. */
export function AccountsSummary({ record, catalogue, services, onShow, onAdd }: AccountsSummaryProps) {
  const { t } = useTranslation();
  const { groups, rest } = byCategory(accountsOf(record, catalogue), services);
  const accounts = [...groups.flatMap((g) => g.accounts), ...rest];
  const names = [...new Set(accounts.map((f) => shortName(services.nameOf(f) ?? catalogue.fieldName(record.kind, f.field, f.label))))];
  const more = names.length - NAMED;
  const listed = names.slice(0, NAMED).join(', ');
  const title = t('accounts.title', 'Accounts');
  return (
    <section aria-label={title} className={styles.group}>
      <h3 className={styles.heading}>{title}</h3>
      {names.length > 0 ? (
        <div className={styles.head}>
          <span className={`${styles.rowMain} ${styles.value}`}>
            {more > 0 ? t('accounts.andMore', { names: listed, count: more, defaultValue: '{{names}} and {{count}} more' }) : listed}
          </span>
          <Button size="sm" variant="ghost" onPress={onShow}>
            {t('accounts.show', 'Show accounts')}
          </Button>
        </div>
      ) : (
        <span className={`${styles.actions} ${styles.missing}`}>
          <Button size="sm" variant="ghost" icon={<Add fontSize="inherit" />} onPress={onAdd}>
            {t('accounts.add', 'Add account')}
          </Button>
        </span>
      )}
    </section>
  );
}
