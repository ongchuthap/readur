import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { aiProviderService, knowledgeService } from '../../../services/api';
import type { AiProviderResponse } from '../../../types/generated';
import AiSection from '../ai/AiSection';
import { ok, renderSettings } from './settingsTestUtils';

vi.mock('../../../services/api', async (importOriginal) =>
  (await import('./apiMock')).mockApiModule(importOriginal),
);

const LOCAL: AiProviderResponse = {
  id: 'p1',
  name: 'Home',
  kind: 'ollama',
  base_url: 'http://ollama:11434',
  has_api_key: false,
  model: 'qwen3:4b',
  is_active: true,
  auto_analyze: true,
  auto_rename: false,
  create_labels: true,
  max_input_chars: 12000,
  concurrency: 1,
};
const list = vi.spyOn(aiProviderService, 'list');
const create = vi.spyOn(aiProviderService, 'create');
const update = vi.spyOn(aiProviderService, 'update');
const status = vi.spyOn(knowledgeService, 'status');

const render = () => renderSettings(<AiSection />, { path: '/settings/ai' });

beforeEach(() => {
  list.mockResolvedValue(ok([]) as never);
  create.mockResolvedValue(ok(LOCAL) as never);
  update.mockResolvedValue(ok(LOCAL) as never);
  status.mockResolvedValue(
    ok({ model: 'qwen3:4b', auto_analyze: true, pending: 1, processing: 1, completed: 5, failed: 1, never_analyzed: 2 }) as never,
  );
});

describe('AiSection', () => {
  it('adds a local provider without asking for a key or warning', async () => {
    render();
    await userEvent.click(await screen.findByRole('button', { name: 'Add provider' }));
    const dialog = await screen.findByRole('dialog', { name: 'Add provider' });
    expect(within(dialog).queryByLabelText('API key')).toBeNull();
    expect(within(dialog).queryByText('Documents leave this server')).toBeNull();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(create).toHaveBeenCalledWith(
        expect.objectContaining({ kind: 'ollama', name: 'Ollama (local)', model: 'qwen3:4b', is_active: true, auto_rename: false }),
      ),
    );
  });

  it('warns when documents go to a public address and keeps the stored key', async () => {
    list.mockResolvedValue(
      ok([{ ...LOCAL, kind: 'openai_compatible', base_url: 'https://openrouter.ai/api/v1', has_api_key: true }]) as never,
    );
    render();
    await userEvent.click(await screen.findByRole('button', { name: 'Edit Home' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit provider' });
    expect(within(dialog).getByText('Documents leave this server')).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(update).toHaveBeenCalled());
    expect(update.mock.calls[0][1]).not.toHaveProperty('api_key');
  });

  it('offers to analyse what is left', async () => {
    list.mockResolvedValue(ok([LOCAL]) as never);
    const analyzeAll = vi.spyOn(knowledgeService, 'analyzeAll').mockResolvedValue(ok({ queued: 3 }) as never);
    render();
    await userEvent.click(await screen.findByRole('button', { name: 'Analyse 3 remaining' }));
    expect(analyzeAll).toHaveBeenCalled();
    expect(await screen.findByText('3 documents queued')).toBeInTheDocument();
  });
});
