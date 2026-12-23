import type { AiProviderKind, AiProviderResponse, SaveAiProvider } from '../../../types/generated';

export const KINDS: readonly AiProviderKind[] = ['ollama', 'openai_compatible', 'anthropic'];

/** What to suggest for each kind; the address is where it is reached when none is given. */
export const KIND_HINTS: Record<AiProviderKind, { address: string; model: string; needsKey: boolean }> = {
  ollama: { address: 'http://localhost:11434', model: 'qwen3:4b', needsKey: false },
  openai_compatible: { address: 'https://api.openai.com/v1', model: '', needsKey: false },
  anthropic: { address: 'https://api.anthropic.com', model: 'claude-opus-5-6', needsKey: true },
};

/** A stored provider as the body that saves it again; without a key, the stored one is kept. */
export function toSave(p: AiProviderResponse): SaveAiProvider {
  return {
    name: p.name,
    kind: p.kind,
    base_url: p.base_url ?? undefined,
    model: p.model,
    is_active: p.is_active,
    auto_analyze: p.auto_analyze,
    auto_rename: p.auto_rename,
    create_labels: p.create_labels,
    extract_facts: p.extract_facts,
    send_private: p.send_private,
    max_input_chars: p.max_input_chars,
    concurrency: p.concurrency,
  };
}

/** True when the documents' text leaves the user's own network: a public address. */
export function isRemote(kind: AiProviderKind, baseUrl: string | null | undefined): boolean {
  let host: string;
  try {
    host = new URL(baseUrl || KIND_HINTS[kind].address).hostname;
  } catch {
    return false;
  }
  if (host === '[::1]' || /^\[f[cd]/.test(host)) return false;
  if (/^(127|10)\.|^192\.168\.|^172\.(1[6-9]|2\d|3[01])\./.test(host)) return false;
  return host.includes('.') && !/\.(local|lan|internal|home|localhost)$/.test(host);
}
