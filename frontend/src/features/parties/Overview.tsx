import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, partyService } from '../../services/api';
import type { PartyFact, PartyRecord } from '../../types/generated';
import { Button, IconButton, Switch, useToast } from '../../ui';
import { Add, Delete, Edit } from '../../ui/icons';
import { ConfirmDialog } from '../intake/shared/parts';
import type { Catalogue } from './catalogue';
import { FactDialog } from './FactDialog';
import { FactRow } from './FactRow';
import { Proposals } from './Proposals';
import { useAct } from './useAct';
import styles from './Parties.module.css';

/** Every fact by group, with a way in for the fields still empty. */
export function Overview({ record, catalogue }: { record: PartyRecord; catalogue: Catalogue }) {
  const { t } = useTranslation();
  const toast = useToast();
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
  const add = (field: string | null) => setDialog({ open: true, editing: null, field });

  // A masked value has to be read in full before it can be changed.
  const edit = async (fact: PartyFact) => {
    try {
      const whole = fact.masked
        ? (await partyService.get(record.id, true)).data.facts.find((f) => f.id === fact.id)
        : fact;
      if (whole) setDialog({ open: true, editing: whole, field: null });
    } catch (err) {
      toast.show({
        title: t('parties.loadFailed', 'Could not load'),
        description: apiErrorMessage(err) ?? undefined,
        tone: 'danger',
      });
    }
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
          const own = fields.filter((f) => f.group === group.key);
          const facts = own.flatMap((f) => accepted.filter((fact) => fact.field === f.key));
          const empty = own.filter((f) => !filled.has(f.key) && (showEmpty || f.core));
          if (facts.length === 0 && empty.length === 0) return null;
          const title = catalogue.say(group);
          return (
            <section key={group.key} aria-label={title} className={styles.group}>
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
          );
        })}
      <FactDialog
        isOpen={dialog.open}
        onClose={() => setDialog((d) => ({ ...d, open: false }))}
        party={record}
        catalogue={catalogue}
        editing={dialog.editing}
        field={dialog.field}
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
