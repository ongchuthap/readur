import api from './client'
import type { CreateRule, PreviewRule, Rule, RulePreview, UpdateRule } from '../../types/generated'

export type { CreateRule, Rule, RuleActions, RulePreview } from '../../types/generated'

/** What is done by itself to documents that match a filter (`/rules`). */
export const ruleService = {
  /** Every rule in the order they are applied, each with how many documents it was applied to. */
  list: () => api.get<Rule[]>('/rules'),
  create: (data: CreateRule) => api.post<Rule>('/rules', data),
  update: (id: string, data: UpdateRule) => api.put<Rule>(`/rules/${id}`, data),
  /** Forgets the rule; what it did stays. */
  delete: (id: string) => api.delete(`/rules/${id}`),
  /** Goes through every document that matches now, in the background. */
  run: (id: string) => api.post<Rule>(`/rules/${id}/run`),
  /** What a rule would find, and call the documents. Changes nothing. */
  preview: (data: PreviewRule) => api.post<RulePreview>('/rules/preview', data),
}
