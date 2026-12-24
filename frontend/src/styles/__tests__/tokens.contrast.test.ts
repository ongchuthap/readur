import { describe, it, expect } from 'vitest';
import { readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
// @ts-expect-error: a plain .mjs helper shared with the CLI check, without type declarations.
import { ACCENT_HUE_GAP, PAIRS, blockVars, check, contrast, hueFailures, hueOf, parseThemes } from '../../../../scripts/contrast-check.mjs';

const css = readFileSync(resolve(__dirname, '../tokens.css'), 'utf8');
const themes = parseThemes(css) as Record<'light' | 'dark', Record<string, string>>;

type Pair = [string, string, number];

describe.each(['light', 'dark'] as const)('tokens contrast (%s)', (name) => {
  const t = themes[name];

  it.each(PAIRS as Pair[])('%s on %s is at least %s:1', (fg, bg, min) => {
    expect(t[fg], `--${fg}`).toMatch(/^#[0-9A-Fa-f]{6}$/);
    expect(t[bg], `--${bg}`).toMatch(/^#[0-9A-Fa-f]{6}$/);
    expect(contrast(t[fg], t[bg])).toBeGreaterThanOrEqual(min);
  });

  it('defines eight source hues, each with a tint', () => {
    for (let n = 1; n <= 8; n += 1) {
      expect(t[`src-${n}`]).toBeDefined();
      expect(t[`src-${n}-soft`]).toBeDefined();
    }
  });

  it('declares the same token names as the other theme', () => {
    expect(Object.keys(t).sort()).toEqual(Object.keys(themes.light).sort());
  });
});

describe('contrast-check script', () => {
  it('reports no failures for the shipped tokens', () => {
    expect(check(css)).toEqual([]);
  });

  it('keeps every source hue away from the accent', () => {
    expect(hueFailures(css)).toEqual([]);
    expect(ACCENT_HUE_GAP).toBeGreaterThanOrEqual(25);
  });

  it('reports a source hue that sits on the accent', () => {
    const accentSource = css.replace(/--src-1: #[0-9A-F]{6};/, `--src-1: ${themes.light.accent};`);
    expect(hueFailures(accentSource)).toEqual([expect.objectContaining({ theme: 'light', token: 'src-1' })]);
  });

  it('measures hue in degrees', () => {
    expect(hueOf('#FF0000')).toBeCloseTo(0);
    expect(hueOf('#00FF00')).toBeCloseTo(120);
    expect(hueOf('#0000FF')).toBeCloseTo(240);
    expect(hueOf('#808080')).toBe(0);
  });

  it('reports a failing pair', () => {
    const broken = css.replace(/--fg-meta: #[0-9A-F]{6};/, '--fg-meta: #C0C4C8;');
    const failures = check(broken) as { theme: string; fg: string }[];
    expect(failures.some((f) => f.theme === 'light' && f.fg === 'fg-meta')).toBe(true);
  });
});

describe('names in use', () => {
  const src = resolve(__dirname, '../..');
  const read = (ending: RegExp) =>
    (readdirSync(src, { recursive: true }) as string[])
      .filter((file) => ending.test(file) && !file.includes('__tests__'))
      .map((file) => [file, readFileSync(resolve(src, file), 'utf8')] as const);

  it('are all defined, in the tokens, a stylesheet or a component', () => {
    const sheets = read(/\.css$/);
    const definition = /(--[a-z][\w-]*)['"]?\]?\s*[:,]/g;
    const defined = new Set([...sheets, ...read(/\.tsx?$/)].flatMap(([, text]) => [...text.matchAll(definition)].map((m) => m[1])));
    // React Aria sets the width of what opened a popover.
    defined.add('--trigger-width');
    const missing = sheets.flatMap(([file, text]) =>
      [...text.matchAll(/var\((--[a-z][\w-]*)/g)].filter((m) => !defined.has(m[1])).map((m) => `${file}: ${m[1]}`),
    );
    expect(missing).toEqual([]);
  });
});

describe('tokens before the theme is set', () => {
  it('a dark system gets the dark tokens until data-theme is set', () => {
    const media = css.indexOf('@media (prefers-color-scheme: dark)');
    expect(media).toBeGreaterThan(-1);
    const selector = css.indexOf(':root:not([data-theme])', media);
    expect(selector).toBeGreaterThan(media);
    expect(blockVars(css.slice(media), ':root:not([data-theme])')).toEqual(themes.dark);
  });
});

describe('shape scale', () => {
  const px = (name: string) => Number(css.match(new RegExp(`--${name}:\\s*(\\d+)px;`))?.[1]);

  it('gives a paper the squarest corners and grows them with the surface', () => {
    const scale = ['radius-paper', 'radius-sm', 'radius', 'radius-lg', 'radius-xl', 'radius-pill'].map(px);
    expect(scale.every((n) => n > 0)).toBe(true);
    expect(scale).toEqual([...scale].sort((a, b) => a - b));
  });
});

describe('tokens every theme has', () => {
  it.each(['light', 'dark'] as const)('%s defines the interaction tokens', (name) => {
    for (const k of ['accent-soft-hover', 'focus-halo', 'hover', 'press', 'glass', 'scrim', 'shadow-paper', 'seal']) expect(themes[name][k], k).toBeDefined();
  });

  it('sets all text in the one family drawn for Vietnamese', () => {
    expect(css).toMatch(/--font-ui:\s*"Be Vietnam Pro"/);
    expect(css).toMatch(/--font-data:\s*var\(--font-ui\)/);
  });
});
