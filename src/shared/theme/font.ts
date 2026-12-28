// Font keys persisted in `Settings.font` (`src-tauri/src/settings/mod.rs`), mapped to the CSS
// variable each font was given. `inter` is the default - `applyFont.ts` and `globals.css` make
// `--font-sans` fall back to `--font-inter` without any override. Every other key is a selectable
// override. The CSS variables are declared in `globals.css`; the fonts are loaded via index.html
// Google Fonts link.
export const FONT_CSS_VARS = {
  inter: '--font-inter',
  audiowide: '--font-audiowide',
  blackOpsOne: '--font-black-ops-one',
  bungee: '--font-bungee',
  cinzelDecorative: '--font-cinzel-decorative',
  michroma: '--font-michroma',
  monoton: '--font-monoton',
  montserrat: '--font-montserrat',
  orbitron: '--font-orbitron',
  silkscreen: '--font-silkscreen',
  zenDots: '--font-zen-dots',
} as const

export type FontPreset = keyof typeof FONT_CSS_VARS

// Display order for the Customization settings tab's font picker - `inter` (the default) first,
// then every other font alphabetical by display name.
export const FONT_KEYS: FontPreset[] = [
  'inter',
  'audiowide',
  'blackOpsOne',
  'bungee',
  'cinzelDecorative',
  'michroma',
  'monoton',
  'montserrat',
  'orbitron',
  'silkscreen',
  'zenDots',
]

// Display name shown in the font picker.
export const FONT_DISPLAY_NAMES: Record<FontPreset, string> = {
  inter: 'Inter (default)',
  audiowide: 'Audiowide',
  blackOpsOne: 'Black Ops One',
  bungee: 'Bungee',
  cinzelDecorative: 'Cinzel Decorative',
  michroma: 'Michroma',
  monoton: 'Monoton',
  montserrat: 'Montserrat',
  orbitron: 'Orbitron',
  silkscreen: 'Silkscreen',
  zenDots: 'Zen Dots',
}

// Per-font visual size correction multiplied into every Tailwind `--text-*` token via
// `--font-size-scale`. Only list an entry for a font that actually needs correcting; applyFont.ts
// falls back to 1 (no-op) for missing keys.
export const FONT_SIZE_SCALE: Partial<Record<FontPreset, number>> = {
  bungee: 0.9,
  cinzelDecorative: 0.9,
  michroma: 0.9,
  monoton: 0.9,
  orbitron: 0.95,
  silkscreen: 0.9,
  zenDots: 0.9,
}
