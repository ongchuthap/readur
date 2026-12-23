import { useEffect, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { aiProviderService, apiErrorMessage } from '../../../services/api';
import type { AiProviderKind, AiProviderResponse, SaveAiProvider } from '../../../types/generated';
import { Button, Dialog, Notice, Select, SelectItem, Switch, TextField } from '../../../ui';
import formStyles from '../form/form.module.css';
import { isRemote, KIND_HINTS, KINDS, toSave } from './providers';

const MIN_CHARS = 1000;
const MAX_CHARS = 400_000;
const DEFAULT_CHARS = 12_000;

const NEW: SaveAiProvider = {
  name: '',
  kind: 'ollama',
  model: KIND_HINTS.ollama.model,
  is_active: true,
  auto_analyze: true,
  auto_rename: false,
  create_labels: true,
  extract_facts: true,
  send_private: false,
  max_input_chars: DEFAULT_CHARS,
  concurrency: 1,
};

export interface ProviderDialogProps {
  isOpen: boolean;
  onClose: () => void;
  /** The provider being edited, or null to add one. */
  provider: AiProviderResponse | null;
  onSaved: () => void;
}

/** Where a model runs, which one, and what it may do to documents. */
export function ProviderDialog({ isOpen, onClose, provider, onSaved }: ProviderDialogProps) {
  const { t } = useTranslation();
  const [form, setForm] = useState<SaveAiProvider>(NEW);
  const [key, setKey] = useState('');
  const [chars, setChars] = useState(String(DEFAULT_CHARS));
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setForm(provider ? toSave(provider) : NEW);
    setChars(String(provider?.max_input_chars ?? DEFAULT_CHARS));
    setKey('');
    setError(null);
  }, [isOpen, provider]);

  const set = <K extends keyof SaveAiProvider>(field: K, value: SaveAiProvider[K]) =>
    setForm((f) => ({ ...f, [field]: value }));
  const chooseKind = (kind: AiProviderKind) =>
    setForm((f) => ({
      ...f,
      kind,
      base_url: undefined,
      model: f.model === KIND_HINTS[f.kind].model ? KIND_HINTS[kind].model : f.model,
    }));

  const kindName = t(`settings.ai.kinds.${form.kind}`, form.kind);
  const limit = Number(chars);
  const limitOk = Number.isInteger(limit) && limit >= MIN_CHARS && limit <= MAX_CHARS;
  const valid = form.model.trim() !== '' && limitOk;

  const submit = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!valid || saving) return;
    setSaving(true);
    setError(null);
    const body: SaveAiProvider = {
      ...form,
      name: form.name.trim() || kindName,
      max_input_chars: limit,
      ...(key.trim() ? { api_key: key.trim() } : {}),
    };
    try {
      if (provider) await aiProviderService.update(provider.id, body);
      else await aiProviderService.create(body);
      onSaved();
      onClose();
    } catch (err) {
      setError(apiErrorMessage(err) ?? t('settings.ai.saveFailed', 'Could not save the provider'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !saving && onClose()}
      title={provider ? t('settings.ai.edit', 'Edit provider') : t('settings.ai.add', 'Add provider')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" onPress={() => void submit()} isPending={saving} isDisabled={!valid}>
            {t('common.actions.save')}
          </Button>
        </>
      }
    >
      <form className={formStyles.form} onSubmit={(e) => void submit(e)} noValidate>
        <Select
          label={t('settings.ai.kind', 'Kind')}
          items={KINDS.map((id) => ({ id, name: t(`settings.ai.kinds.${id}`, id) }))}
          selectedKey={form.kind}
          onSelectionChange={(k) => chooseKind(k as AiProviderKind)}
        >
          {(item) => <SelectItem id={item.id}>{item.name}</SelectItem>}
        </Select>
        <TextField label={t('settings.ai.name', 'Name')} placeholder={kindName} value={form.name} onChange={(v) => set('name', v)} maxLength={100} />
        <TextField
          label={t('settings.ai.address', 'Address')}
          placeholder={KIND_HINTS[form.kind].address}
          description={form.kind === 'ollama' ? t('settings.ai.addressDocker', 'From a Docker container, Ollama on the same computer is at http://host.docker.internal:11434.') : undefined}
          value={form.base_url ?? ''}
          onChange={(v) => set('base_url', v || undefined)}
        />
        <TextField label={t('settings.ai.model', 'Model')} isRequired value={form.model} onChange={(v) => set('model', v)} />
        {form.kind === 'ollama' ? null : (
          <TextField
            label={t('settings.ai.key', 'API key')}
            type="password"
            autoComplete="off"
            isRequired={KIND_HINTS[form.kind].needsKey && !provider?.has_api_key}
            description={provider?.has_api_key ? t('settings.ai.keyStored', 'A key is stored. Leave empty to keep it; changing the address removes it.') : undefined}
            value={key}
            onChange={setKey}
          />
        )}
        {isRemote(form.kind, form.base_url) ? (
          <Notice tone="warning" live="off" title={t('settings.ai.remote', 'Documents leave this server')}>
            {t('settings.ai.remoteHint', 'The text of every analysed document is sent to this provider. Use a local model to keep documents at home.')}
          </Notice>
        ) : null}
        <TextField
          label={t('settings.ai.maxChars', 'Characters read per document')}
          description={t('settings.ai.maxCharsHint', 'Of a longer document, only the start and the end are read. Small models work best with 8,000 to 16,000.')}
          inputMode="numeric"
          value={chars}
          onChange={setChars}
          isInvalid={!limitOk}
          errorMessage={t('settings.ai.maxCharsRange', 'Enter a whole number from 1,000 to 400,000.')}
        />
        <div className={formStyles.switches}>
          <Switch label={t('settings.ai.active', 'Use this provider')} description={t('settings.ai.activeHint', 'One provider is in use at a time.')} isSelected={form.is_active} onChange={(v) => set('is_active', v)} />
          <Switch label={t('settings.ai.auto', 'Analyse new documents automatically')} isSelected={form.auto_analyze} onChange={(v) => set('auto_analyze', v)} />
          <Switch label={t('settings.ai.rename', 'Rename documents automatically')} description={t('settings.ai.renameHint', 'Otherwise the name is only suggested. Names you typed are never replaced.')} isSelected={form.auto_rename} onChange={(v) => set('auto_rename', v)} />
          <Switch label={t('settings.ai.createLabels', 'Create new labels')} description={t('settings.ai.createLabelsHint', 'Otherwise only labels you already have are assigned.')} isSelected={form.create_labels} onChange={(v) => set('create_labels', v)} />
          <Switch label={t('settings.ai.extractFacts', 'Look for facts about people and organisations')} description={t('settings.ai.extractFactsHint', 'A second question per document. What it finds waits for your approval.')} isSelected={form.extract_facts} onChange={(v) => set('extract_facts', v)} />
          {isRemote(form.kind, form.base_url) ? (
            <Switch label={t('settings.ai.sendPrivate', 'Also send private papers')} description={t('settings.ai.sendPrivateHint', 'Identity papers, health records and bank statements are otherwise kept from this provider and not analysed.')} isSelected={form.send_private} onChange={(v) => set('send_private', v)} />
          ) : null}
        </div>
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </form>
    </Dialog>
  );
}
