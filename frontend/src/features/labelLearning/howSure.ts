import type { TFunction } from 'i18next';
import type { LearnedLabel } from '../../services/api';

/** How well a label is known, in a sentence. */
export function howSure(t: TFunction, label: LearnedLabel, leastExamples: number): string {
  const right = Math.round((label.precision ?? 0) * 100);
  switch (label.trust) {
    case 'sure':
      return t('labelLearning.sure', {
        right,
        defaultValue: 'Sure: right {{right}} times in 100 when tested',
      });
    case 'suggests':
      // Then it is these that keep it from being sure.
      if (label.others > 0) {
        return t('labelLearning.suggestsOthers', {
          count: label.others,
          defaultValue: 'Only suggested: {{count}} documents without a label of yours look the same',
        });
      }
      return t('labelLearning.suggests', {
        right,
        defaultValue: 'Only suggested: right {{right}} times in 100 when tested',
      });
    case 'silent':
      return t('labelLearning.silent', 'No pattern found, so it is never suggested');
    default:
      return label.examples < leastExamples
        ? t('labelLearning.tooFew', {
            count: leastExamples - label.examples,
            defaultValue: 'Give it to {{count}} more documents to have it suggested',
          })
        : t('labelLearning.notYet', 'Not learned yet');
  }
}
