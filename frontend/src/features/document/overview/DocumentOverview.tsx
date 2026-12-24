import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { apiErrorMessage, groupService, knowledgeService } from '../../../services/api';
import type { DocumentKnowledge, DocumentLink, DocumentProfile, SimilarDocuments } from '../../../types/generated';
import { Button, Card, Facts, IconButton, Notice, Skeleton, StatusMark, TruncatedText, useToast } from '../../../ui';
import { AutoFixHigh, Close, CreateNewFolder, Edit, Add } from '../../../ui/icons';
import { AddToGroupDialog, flattenGroups, notifyGroupsChanged, useGroups } from '../../groups';
import { SimilarList } from '../../likeness';
import { DocumentParties, WikiText } from '../../parties';
import { useDocumentDrawer } from '../drawer/DocumentDrawerContext';
import { EditDetailsDialog } from './EditDetailsDialog';
import { LinkDocumentDialog } from './LinkDocumentDialog';
import type { UseKnowledgeResult } from './useKnowledge';
import styles from './Overview.module.css';

export interface DocumentOverviewProps {
  state: UseKnowledgeResult;
  /** The document has a new name. */
  onRenamed: (name: string) => void;
  /** Documents like this one, once they are known. */
  similar?: SimilarDocuments | null;
}

/** What a document is about: summary, metadata, linked documents, groups and names it mentions. */
export function DocumentOverview({ state, onRenamed, similar = null }: DocumentOverviewProps) {
  const { t } = useTranslation();
  const { knowledge } = state;
  if (!knowledge) {
    return state.failed ? (
      <Notice
        tone="danger"
        title={t('knowledge.loadFailed', 'Could not load the overview')}
        action={
          <Button size="sm" variant="ghost" onPress={() => void state.refresh()}>
            {t('document.retry', 'Try again')}
          </Button>
        }
      />
    ) : (
      <Skeleton lines={6} label={t('shell.loading', 'Loading')} />
    );
  }
  return <Loaded knowledge={knowledge} state={state} onRenamed={onRenamed} similar={similar} />;
}

function Loaded({ knowledge, state, onRenamed, similar = null }: DocumentOverviewProps & { knowledge: DocumentKnowledge }) {
  const { t } = useTranslation();
  const { profile } = knowledge;
  // People and organisations have a section of their own.
  const entities = knowledge.entities.filter((e) => e.kind !== 'person' && e.kind !== 'organization');
  return (
    <div className={styles.overview}>
      <About knowledge={knowledge} state={state} onRenamed={onRenamed} />
      <DocumentParties documentId={profile.document_id} version={profile.analyzed_at} />
      <Links knowledge={knowledge} state={state} />
      <SimilarList found={similar} />
      <Groups knowledge={knowledge} refresh={state.refresh} />
      {entities.length > 0 ? (
        <Facts
          title={t('knowledge.mentions', 'Mentions')}
          items={groupByKind(entities).map(([kind, names]) => ({
            label: t(`knowledge.kinds.${kind}`, kind),
            value: names.join(', '),
          }))}
        />
      ) : null}
      {profile.ai_model ? (
        <p className={styles.hint}>
          {t('knowledge.filledBy', { model: profile.ai_model, defaultValue: 'Filled in by {{model}}. Check important details against the document.' })}
          {profile.ai_input_truncated ? ` ${t('knowledge.truncated', 'It read only the start and the end of this long document.')}` : ''}
        </p>
      ) : readByRules(profile) ? (
        <p className={styles.hint}>
          {t('knowledge.readByRules', 'Read from the document itself. Check a number or date written by hand: it can be misread.')}
        </p>
      ) : null}
    </div>
  );
}

/** Whether something was read in the head or at the foot of the paper and not entered by hand. */
function readByRules(profile: DocumentProfile): boolean {
  const read = ['document_type', 'correspondent', 'document_number', 'document_date', 'due_date', 'signer'] as const;
  return read.some((field) => profile[field] && !profile.locked_fields.includes(field));
}

function groupByKind(entities: DocumentKnowledge['entities']): [string, string[]][] {
  const kinds = new Map<string, string[]>();
  for (const { kind, name } of entities) kinds.set(kind, [...(kinds.get(kind) ?? []), name]);
  return [...kinds];
}

function Section({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <Card as="section" aria-label={title} className={styles.section}>
      <div className={styles.sectionHead}>
        <h3 className={styles.heading}>{title}</h3>
        {action}
      </div>
      {children}
    </Card>
  );
}

function About({ knowledge, state, onRenamed }: DocumentOverviewProps & { knowledge: DocumentKnowledge }) {
  const { t, i18n } = useTranslation();
  const toast = useToast();
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  const { profile } = knowledge;

  const saved = (next: DocumentKnowledge) => {
    state.setKnowledge(next);
    if (next.profile.name !== profile.name) onRenamed(next.profile.name);
  };

  const useSuggestion = async () => {
    if (!profile.suggested_name) return;
    setBusy(true);
    try {
      saved((await knowledgeService.update(profile.document_id, { name: profile.suggested_name })).data);
    } catch {
      toast.show({ title: t('knowledge.saveFailed', 'Could not save the changes'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  const analyze = async () => {
    setBusy(true);
    try {
      await knowledgeService.analyze(profile.document_id);
      await state.refresh();
    } catch (err) {
      toast.show({
        title: t('knowledge.analyzeFailed', 'Could not start the analysis'),
        description: apiErrorMessage(err) ?? undefined,
        tone: 'danger',
      });
    } finally {
      setBusy(false);
    }
  };

  const language = profile.language ? languageName(profile.language, i18n.language) : null;
  const facts = [
    { label: t('knowledge.type', 'Type'), value: profile.document_type },
    { label: t('knowledge.number', 'Number'), value: profile.document_number, mono: true },
    { label: t('knowledge.correspondent', 'From'), value: profile.correspondent },
    { label: t('knowledge.date', 'Document date'), value: profile.document_date, mono: true },
    { label: t('knowledge.due', 'Due'), value: profile.due_date, mono: true },
    { label: t('knowledge.signer', 'Signed by'), value: profile.signer },
    { label: t('knowledge.language', 'Language'), value: language },
    { label: t('knowledge.sourceName', 'Original file name'), value: profile.source_filename },
    ...Object.entries(profile.custom_metadata).map(([label, value]) => ({
      label,
      value: typeof value === 'string' ? <WikiText>{value}</WikiText> : JSON.stringify(value),
    })),
  ].flatMap((f) => (f.value ? [{ ...f, value: f.value }] : []));
  // A name the user chose needs no suggestion.
  const suggestion =
    profile.suggested_name !== profile.name && !profile.locked_fields.includes('name') ? profile.suggested_name : null;

  return (
    <>
    <Section
      title={t('knowledge.about', 'About')}
      action={
        <span className={styles.actions}>
          <Button size="sm" variant="ghost" icon={<Edit fontSize="inherit" />} onPress={() => setEditing(true)}>
            {t('common.actions.edit')}
          </Button>
          <Button size="sm" icon={<AutoFixHigh fontSize="inherit" />} isPending={busy || state.isAnalyzing} onPress={() => void analyze()}>
            {profile.analyzed_at ? t('knowledge.analyzeAgain', 'Analyse again') : t('knowledge.analyze', 'Analyse')}
          </Button>
        </span>
      }
    >
      {state.isAnalyzing || profile.analysis_status === 'failed' ? (
        <div className={styles.status}>
          {state.isAnalyzing ? (
            <StatusMark state="processing" label={t('knowledge.analyzing', 'Analysing')} />
          ) : (
            <StatusMark state="failed" label={t('knowledge.failed', 'Analysis failed')} />
          )}
          {profile.analysis_error ? <p className={styles.hint}>{profile.analysis_error}</p> : null}
        </div>
      ) : null}
      {suggestion ? (
        <Notice
          tone="info"
          title={t('knowledge.suggestedName', 'Suggested name')}
          action={
            <Button size="sm" variant="ghost" isDisabled={busy} onPress={() => void useSuggestion()}>
              {t('knowledge.useName', 'Use this name')}
            </Button>
          }
        >
          {suggestion}
        </Notice>
      ) : null}
      {profile.summary ? (
        <p className={styles.summary}>
          <WikiText>{profile.summary}</WikiText>
        </p>
      ) : null}
      {!profile.summary && facts.length === 0 ? (
        <p className={styles.hint}>
          {t('knowledge.empty', 'Nothing here yet. Have the document analysed, or fill in the details yourself.')}
        </p>
      ) : null}
      <EditDetailsDialog isOpen={editing} onClose={() => setEditing(false)} profile={profile} onSaved={saved} />
    </Section>
    {facts.length > 0 ? <Facts items={facts} /> : null}
    </>
  );
}

function languageName(code: string, locale: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: 'language' }).of(code) ?? code;
  } catch {
    return code;
  }
}

function Links({ knowledge, state }: { knowledge: DocumentKnowledge; state: UseKnowledgeResult }) {
  const { t } = useTranslation();
  const toast = useToast();
  const drawer = useDocumentDrawer();
  const [picking, setPicking] = useState(false);
  const { links, profile } = knowledge;
  const failed = () => toast.show({ title: t('knowledge.saveFailed', 'Could not save the changes'), tone: 'danger' });

  const link = async (id: string) => {
    setPicking(false);
    try {
      state.setKnowledge((await knowledgeService.link(profile.document_id, id)).data);
    } catch {
      failed();
    }
  };
  const unlink = async (item: DocumentLink) => {
    try {
      await knowledgeService.unlink(item.id);
      await state.refresh();
    } catch {
      failed();
    }
  };

  return (
    <Section
      title={t('knowledge.links', 'Linked documents')}
      action={
        <Button size="sm" variant="ghost" icon={<Add fontSize="inherit" />} onPress={() => setPicking(true)}>
          {t('knowledge.link', 'Link document')}
        </Button>
      }
    >
      {links.length === 0 ? <p className={styles.hint}>{t('knowledge.noLinks', 'No linked documents')}</p> : null}
      <ul className={styles.list}>
        {links.map((item) => (
          <li key={item.id} className={styles.row}>
            <span className={styles.rowMain}>
              <Link to={drawer.href(item.document_id)} replace state={drawer.linkState} className={styles.link}>
                <TruncatedText>{item.document_name}</TruncatedText>
              </Link>
              {item.reason ? (
                <span className={styles.reason}>
                  {item.origin === 'auto'
                    ? t('knowledge.bothMention', { names: item.reason, defaultValue: 'Both mention {{names}}' })
                    : item.reason}
                </span>
              ) : null}
            </span>
            <IconButton
              size="sm"
              label={t('knowledge.unlink', { name: item.document_name, defaultValue: 'Remove link to {{name}}' })}
              icon={<Close fontSize="small" />}
              onPress={() => void unlink(item)}
            />
          </li>
        ))}
      </ul>
      <LinkDocumentDialog
        isOpen={picking}
        onClose={() => setPicking(false)}
        exclude={[profile.document_id, ...links.map((l) => l.document_id)]}
        onPick={(id) => void link(id)}
      />
    </Section>
  );
}

function Groups({ knowledge, refresh }: { knowledge: DocumentKnowledge; refresh: () => Promise<void> }) {
  const { t } = useTranslation();
  const toast = useToast();
  const groups = useGroups() ?? [];
  const [adding, setAdding] = useState(false);
  const id = knowledge.profile.document_id;
  const nodes = flattenGroups(groups).filter((n) => knowledge.group_ids.includes(n.group.id));

  const remove = async (groupId: string) => {
    try {
      await groupService.removeDocument(groupId, id);
      notifyGroupsChanged();
      await refresh();
    } catch {
      toast.show({ title: t('groups.removeFailed', 'Could not remove from the group'), tone: 'danger' });
    }
  };

  return (
    <Section
      title={t('groups.title', 'Groups')}
      action={
        <Button size="sm" variant="ghost" icon={<CreateNewFolder fontSize="inherit" />} onPress={() => setAdding(true)}>
          {t('groups.addTitle', 'Add to group')}
        </Button>
      }
    >
      {nodes.length === 0 ? <p className={styles.hint}>{t('groups.inNone', 'Not in any group')}</p> : null}
      <ul className={styles.list}>
        {nodes.map(({ group, path }) => (
          <li key={group.id} className={styles.row}>
            <span className={styles.rowMain}>
              <Link to={`/documents?group=${group.id}`} className={styles.link}>
                <TruncatedText>{path.join(' / ')}</TruncatedText>
              </Link>
            </span>
            <IconButton
              size="sm"
              label={t('groups.removeFrom', { name: group.name, defaultValue: 'Remove from “{{name}}”' })}
              icon={<Close fontSize="small" />}
              onPress={() => void remove(group.id)}
            />
          </li>
        ))}
      </ul>
      <AddToGroupDialog isOpen={adding} onClose={() => setAdding(false)} documentIds={[id]} onAdded={() => void refresh()} />
    </Section>
  );
}
