# AK820-Linux website design system

Static, self-contained `website/` directory (no build step, no node/npm, no external
requests). Follows the shared **Atomic Visual System v3 — "Matte Technical"**
language: flat matte surfaces, 1 px hairlines, a warm orange keyboard-RGB accent,
genuine GUI screenshots and engineering-first typography. All CSS is inline per
page; fonts and images are self-hosted.

## Tokens

Defined in `:root` in `index.html`, `pl/index.html` and `404.html` (keep the three
in sync). Token names match the shared v3 contract.

| Token | Value | Use |
|---|---|---|
| `--color-bg` | `#101214` | Page background, terminal/code fill, inactive control fill |
| `--color-surface` | `#181B1E` | Cards, panels, header/footer surfaces, screenshot frames |
| `--color-surface-hover` | `#22262A` | Hover state for nav items, tabs, secondary buttons |
| `--color-border` | `#30363C` | 1 px hairline borders and dividers |
| `--color-border-strong` | `#5F6C79` | Borders of interactive controls (≥ 3:1 against `--color-bg`) |
| `--color-text` | `#E8EAED` | Primary text |
| `--color-text-muted` | `#9BA3AC` | Secondary text, captions, metadata |
| `--color-accent` | `#E8871E` | Brand accent: app icon key, primary button fill, focus ring |
| `--color-accent-strong` | `#F2B06A` | AA-safe accent **text** tint on dark surfaces |
| `--color-on-accent` | `#1A1206` | Dark ink on accent fills |
| `--color-success` | `#7FC49A` | Semantic success only |
| `--color-warning` | `#E4B45F` | Semantic warnings |
| `--color-danger` | `#E58585` | Reserved for error states |
| `--font-sans` | `"Inter", ui-sans-serif, system-ui, …` | UI and prose |
| `--font-mono` | `"JetBrains Mono", ui-monospace, …` | Code, commands, IDs, eyebrows, metadata |
| `--radius-sm` | `4px` | Badges, inline code, copy button |
| `--radius-button` | `6px` | Buttons, tabs, nav links, language switcher |
| `--radius-card` | `8px` | Cards, panels, terminal, screenshot frames |
| `--radius-lg` | `12px` | Reserved for composed panels |
| `--space-1` … `--space-9` | `4 / 8 / 12 / 16 / 24 / 32 / 48 / 64 / 96px` | Spacing scale |
| `--container-width` | `1280px` | `.wrap` max width (24px gutters, 18px ≤ 640px) |
| `--header-height` | `64px` | Sticky header and scroll-padding offset |
| `--transition-fast` / `--transition-normal` | `120ms` / `180ms` | Hover/focus transitions only |

## Typography

- H1: `clamp(2.375rem, 4.5vw, 3rem)` — 38–48px, tight tracking.
- H2: `clamp(1.75rem, 3vw, 2rem)` — 28–32px.
- H3 / card titles: `1.25rem` (20px).
- Body: 16px / 1.6; lead 16px / 1.65; card copy 15px / 1.55.
- Buttons and tabs: 14px, weight 600, 36–42px height.
- Metadata, eyebrows, captions: 12–13px, mostly mono.

## Components & conventions

- **Header/nav:** 64px sticky bar, solid `--color-bg`, 1 px bottom hairline — no
  blur or translucent fills. Links: Features, Background sync, Install, Download,
  FAQ, GitHub CTA, EN/PL language switcher. ≤ 860px collapses to a 40px menu
  button controlling `#primary-nav` with `aria-expanded`, click-to-close and
  outside/Escape semantics via inline JS. Skip link targets `#main`.
- **Buttons:** `.btn-primary` (accent fill, dark ink), `.btn-secondary` (surface +
  hairline border).
- **Terminal/code block:** surface card with hairline border, mono header row,
  copy button (`data-copy`, inline JS with textarea fallback) and preformatted
  commands. The one-command install line is repeated verbatim on both language
  pages and in the header/hero copy button. Long commands break with an explicit
  shell continuation (`\` + 4-space indent) and `.code-block` wraps
  (`white-space:pre-wrap; overflow-wrap:anywhere`) so nothing is clipped.
- **Hero brand visual:** `brand-lockup.svg` is the `na-ciemne` horizontal lockup
  from the project logo pack (`assets/logo/na-ciemne/logo.svg`, symbol +
  `AK820-Linux` wordmark). It sits in a `.hero-brand` figure at the top of the
  right hero column (`.hero-side`), above the install terminal, max 340px wide,
  with a mono caption. The header keeps the square `logo.svg` mark (same glyph
  as `favicon.svg`).
- **Requirements list:** `.req-list` is a `<dl>` under the Install lead paragraph
  — label/value rows (Keyboard / System / Access, PL: Klawiatura / System /
  Dostęp), 108px mono label column, hairline top divider, single column ≤ 520px.
- **Cards:** `.card`, `.note`, `.sync-step`, `.asset` — 8px radius, 1 px border,
  surface fill; no shadows, gradients, glass or pill radii.
- **Screenshots:** `shots/lighting.png` and `shots/keys.png` are genuine captures
  of the real `ak820-linux` window under Xvfb (`1000×760`), never mockups. Keep
  their width/height attributes and captions accurate in both languages.
- **Language:** `/` (EN) and `/pl/` (PL) keep exactly the same section ids
  (`top`, `features`, `sync`, `install`, `download`, `faq`) and matching content.
- **Downloads:** every link points at the pinned `v0.4.0` GitHub Release assets
  (Arch `.pkg.tar.zst`, Debian `.deb`, Fedora `.rpm`, generic tarball, source
  archive, `SHA256SUMS`, `SHA256SUMS.sig`).

## Checks

`python3 check.py` validates required files, metadata/canonical/hreflang, exactly
one `<h1>`, section parity, local links/assets, self-hosted fonts, forbidden
gradients/backdrop-filter/pill radii, `_headers` CSP, and presence of the public
installer command and release links.
