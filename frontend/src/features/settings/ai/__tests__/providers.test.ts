import { describe, expect, test } from 'vitest';
import { isRemote } from '../providers';

describe('isRemote', () => {
  test.each([
    'http://localhost:11434',
    'http://127.0.0.1:1234/v1',
    'http://192.168.1.20:8000/v1',
    'http://172.20.0.3',
    'http://ollama:11434',
    'http://nas.local:11434',
    'http://host.docker.internal:11434',
    'http://[::1]:11434',
  ])('%s stays at home', (url) => expect(isRemote('openai_compatible', url)).toBe(false));

  test('public addresses and cloud defaults are remote', () => {
    expect(isRemote('openai_compatible', 'https://openrouter.ai/api/v1')).toBe(true);
    expect(isRemote('ollama', 'https://ollama.example.com')).toBe(true);
    expect(isRemote('anthropic', undefined)).toBe(true);
    expect(isRemote('ollama', undefined)).toBe(false);
  });
});
