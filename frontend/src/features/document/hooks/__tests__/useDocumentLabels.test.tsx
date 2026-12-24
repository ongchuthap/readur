import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, test, vi } from 'vitest';

const service = vi.hoisted(() => ({ getDocumentLabels: vi.fn(), list: vi.fn(), bulkAssign: vi.fn() }));
vi.mock('../../../../services/api', () => ({ labelService: service }));

import { useDocumentLabels } from '../useDocumentLabels';

const label = (id: string) => ({ id, name: id, color: '#000000', created_at: '', updated_at: '' });
const [tax, bills, home] = ['tax', 'bills', 'home'].map(label);
const onServer = (...labels: unknown[]) => service.getDocumentLabels.mockResolvedValue({ data: labels });

async function opened() {
  const hook = renderHook(() => useDocumentLabels('d1'));
  await waitFor(() => expect(hook.result.current.isLoading).toBe(false));
  return hook;
}

const names = (hook: Awaited<ReturnType<typeof opened>>) => hook.result.current.labels.map((l) => l.id);

beforeEach(() => {
  service.list.mockResolvedValue({ data: [tax, bills, home] });
  service.bulkAssign.mockResolvedValue({ data: {} });
});

describe('useDocumentLabels', () => {
  test('sends only what a save adds and removes', async () => {
    onServer(tax, bills);
    const hook = await opened();
    await act(async () => void (await hook.result.current.save([bills, home])));
    expect(service.bulkAssign.mock.calls).toEqual([
      [['d1'], ['home'], 'add'],
      [['d1'], ['tax'], 'remove'],
    ]);
    expect(names(hook)).toEqual(['bills', 'home']);
  });

  test('takes back only the part that failed', async () => {
    onServer(tax);
    service.bulkAssign.mockResolvedValueOnce({ data: {} }).mockRejectedValueOnce(new Error('nope'));
    const hook = await opened();
    let result;
    await act(async () => void (result = await hook.result.current.save([home])));
    expect(result).toEqual({ ok: false, restored: [home, tax] });
    expect(names(hook)).toEqual(['home', 'tax']);
  });

  test('labels read while a change is being stored do not undo it on screen', async () => {
    onServer(tax, bills);
    const hook = await opened();
    let stored: (value: unknown) => void = () => undefined;
    service.bulkAssign.mockImplementationOnce(() => new Promise((done) => (stored = done)));
    let saving: Promise<unknown> = Promise.resolve();
    act(() => void (saving = hook.result.current.save([bills])));
    // The analysis added "home"; the removal of "tax" is not stored yet.
    onServer(tax, bills, home);
    await act(async () => hook.result.current.reload());
    expect(names(hook)).toEqual(['bills']);
    onServer(bills, home);
    stored({ data: {} });
    await act(async () => void (await saving));
    await waitFor(() => expect(names(hook)).toEqual(['bills', 'home']));
  });

  test('a failed first read is reported, a failed later one keeps the labels', async () => {
    service.getDocumentLabels.mockRejectedValueOnce(new Error('offline'));
    const hook = await opened();
    expect(hook.result.current.failed).toBe(true);
    onServer(tax);
    act(() => hook.result.current.reload());
    await waitFor(() => expect(names(hook)).toEqual(['tax']));
    expect(hook.result.current.failed).toBe(false);
    service.getDocumentLabels.mockRejectedValueOnce(new Error('offline'));
    await act(async () => hook.result.current.reload());
    expect(hook.result.current.failed).toBe(false);
    expect(names(hook)).toEqual(['tax']);
  });
});
