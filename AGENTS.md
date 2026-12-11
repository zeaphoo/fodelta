# Agent instructions

## Changelog and releases

Every user-visible change must be recorded in the `Unreleased` section of `CHANGELOG.md`.

- **English first, Chinese second.** Write the whole release section in English under the
  `Added` / `Changed` / `Fixed` headings, then repeat the same items in Chinese in one block at
  the end of the section (`### 中文`, grouped as `**新增**` / `**变更**` / `**修复**`). Do not
  interleave the two languages item by item.
- **Describe the goal and the effect.** Keep each item to one or two sentences about what the
  user gets or what no longer breaks. Do not name files, functions, flags or internal mechanics
  unless they are part of the user-facing contract.
- **Be concise.** Group related commits into one item; do not enumerate commits or
  implementation steps.
- **Release.** When cutting a version, move `Unreleased` to `## [x.y.z] - YYYY-MM-DD`, keep the
  English-then-Chinese order, update `Cargo.toml` and `Cargo.lock`, commit as
  `chore(release): x.y.z`, tag `vx.y.z`, and push both the commit and the tag.
- **Verify the release.** The tag triggers `.github/workflows/release.yml`. The release body is
  the version's `CHANGELOG.md` section, so it must exist and be non-empty. Check that the workflow
  succeeds and the GitHub Release contains every artifact, `SHA256SUMS`, and readable notes; never
  leave a tag whose release failed or whose notes are empty.

## Documentation

- `README.md` is the English landing page; `README.zh-CN.md` is the Chinese mirror.
- Every user-facing document under `docs/` has an English `X.md` and a Chinese `X.zh-CN.md`, with
  links to each other at the top. English is the default.
- Update both languages in the same change, and keep their content equivalent.
- Keep the README focused on the motivation, core architecture, installation and usage. Project
  layout and contributor details belong in `docs/development.md`.
- The project is licensed under Apache-2.0 with a single `LICENSE` file.
