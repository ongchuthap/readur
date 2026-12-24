import { Fragment, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { PartyFact, PartyRecord } from '../../types/generated';
import { Button, IconButton, Switch } from '../../ui';
import { Add, Delete, Edit } from '../../ui/icons';
import { ConfirmDialog } from '../intake/shared/parts';
import { AccountsSummary } from './Accounts';
import type { Catalogue } from './catalogue';
import { FactDialog } from './FactDialog';
import { FactRow } from './FactRow';
import { Proposals } from './Proposals';
import type { Services } from './services';
import { useAct } from './useAct';
import { useWhole } from './useWhole';
import styles from './Parties.module.css';

export interface OverviewProps {
  record: PartyRecord;
  catalogue: Catalogue;
  services: Services | null;
  onShowAccounts: () => void;
  /** An account is to be added, to one field of the catalogue or to whichever its service is in. */
  onAddAccount: (field: string | null) => void;
}

/** Every fact by group, with a way in for the fields still empty. */
export function Overview({ record, catalogue, services, onShowAccounts, onAddAccount }: OverviewProps) {
  const { t } = useTranslation();
  const whole = useWhole(record.id);
  const { act, busy } = useAct();
  const [showEmpty, setShowEmpty] = useState(false);
  const [dialog, setDialog] = useState<{ open: boolean; editing: PartyFact | null; field: string | null }>({
    open: false,
    editing: null,
    field: null,
  });
  const [deleting, setDeleting] = useState<PartyFact | null>(null);

  const accepted = record.facts.filter((f) => f.status === 'accepted');
  const proposed = record.facts.filter((f) => f.status === 'proposed');
  const filled = new Set(accepted.map((f) => f.field));
  const fields = catalogue.fields.filter((f) => f.kind === record.kind);
  // Accounts have a list of their own; where the first of them would be is a line about them all.
  const accountsIn = services ? fields.find((f) => f.shape === 'account')?.group : null;
  const add = (field: string | null) => setDialog({ open: true, editing: null, field });

  // A masked value has to be read in full before it can be changed.
  const edit = async (fact: PartyFact) => {
    const said = await whole(fact);
    if (said) setDialog({ open: true, editing: said, field: null });
  };

  return (
    <div className={styles.stack}>
      {proposed.length > 0 ? (
        <section aria-label={t('parties.proposals', 'Found in documents, not checked')} className={`${styles.section} ${styles.toCheck}`}>
          <h3 className={styles.heading}>{t('parties.proposals', 'Found in documents, not checked')}</h3>
          <Proposals facts={proposed} catalogue={catalogue} />
        </section>
      ) : null}
      <div className={styles.head}>
        <Button size="sm" variant="primary" icon={<Add fontSize="inherit" />} onPress={() => add(null)}>
          {t('parties.addFact', 'Add information')}
        </Button>
        <Switch label={t('parties.showEmpty', 'Show every field')} isSelected={showEmpty} onChange={setShowEmpty} />
      </div>
      {catalogue.groups
        .filter((g) => g.kind === record.kind)
        .map((group) => {
          const own = fields.filter((f) => f.group === group.key && f.shape !== 'account');
          const facts = own.flatMap((f) => accepted.filter((fact) => fact.field === f.key));
          const empty = own.filter((f) => !filled.has(f.key) && (showEmpty || f.core));
          const accounts =
            services && group.key === accountsIn ? (
              <AccountsSummary
                record={record}
                catalogue={catalogue}
                services={services}
                onShow={onShowAccounts}
                onAdd={() => onAddAccount(null)}
              />
            ) : null;
          if (facts.length === 0 && empty.length === 0) return accounts && <Fragment key={group.key}>{accounts}</Fragment>;
          const title = catalogue.say(group);
          return (
            <Fragment key={group.key}>
              <section aria-label={title} className={styles.group}>
                <h3 className={styles.heading}>{title}</h3>
                {facts.length > 0 ? (
                  <ul className={styles.list}>
                    {facts.map((fact) => {
                      const name = catalogue.fieldName(record.kind, fact.field, fact.label);
                      return (
                        <FactRow
                          key={fact.id}
                          fact={fact}
                          catalogue={catalogue}
                          actions={
                            <>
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
                ) : null}
                {empty.length > 0 ? (
                  <span className={`${styles.actions} ${styles.missing}`}>
                    {empty.map((field) => (
                      <Button key={field.key} size="sm" variant="ghost" icon={<Add fontSize="inherit" />} onPress={() => add(field.key)}>
                        {catalogue.say(field)}
                      </Button>
                    ))}
                  </span>
                ) : null}
              </section>
              {accounts}
            </Fragment>
          );
        })}
      <FactDialog
        isOpen={dialog.open}
        onClose={() => setDialog((d) => ({ ...d, open: false }))}
        party={record}
        catalogue={catalogue}
        editing={dialog.editing}
        field={dialog.field}
        onAccount={(field) => {
          setDialog((d) => ({ ...d, open: false }));
          onAddAccount(field);
        }}
      />
      <ConfirmDialog
        isOpen={deleting !== null}
        onOpenChange={(open) => !open && setDeleting(null)}
        title={t('parties.deleteFact', {
          name: deleting ? catalogue.fieldName(record.kind, deleting.field, deleting.label) : '',
          defaultValue: 'Delete “{{name}}”?',
        })}
        confirmLabel={t('common.actions.delete')}
        isPending={busy}
        onConfirm={async () => {
          if (deleting) await act(() => partyService.deleteFact(deleting.id));
          setDeleting(null);
        }}
      >
        <p className={styles.hint}>{t('parties.deleteFactHint', 'The document it came from is kept.')}</p>
      </ConfirmDialog>
    </div>
  );
}
