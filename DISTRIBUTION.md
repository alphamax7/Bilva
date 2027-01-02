# Distribution checklist — `PROBLEMS.md` §15, `TODO.md` Phase 5

What a Bilva release needs, in order. Nothing here is done yet: there is no
release, no installer and no signature.

## 1. The build

| piece | status |
|---|---|
| `bilva-wallpaper` (wallpaper host, wgpu 31) | builds on Windows; runs at ~35 fps on the RTX 3050 |
| `spike-b` (wgpu 31 DComp spike) | throwaway — not shipped |
| `bilva-shell` + `bilva-glass` (glass layer, wgpu 31) | runs: glass items over a captured backdrop, click-through, hot reload |

The release is one folder with two binaries:

```
bilva-wallpaper.exe   the wallpaper host (behind the desktop icons)
bilva-shell.exe       the glass shell (over the windows)
run.ps1               starts both, Ctrl+C stops both
README.md  LICENSE  NOTICE  bilva.toml.example
```

`scripts/release.ps1` builds both in release mode and packs them; `scripts/run.ps1`
starts **one** process — the shell hosts the wallpaper on its own device and
adapter — and `run.ps1 -Separate` starts the two binaries apart (`-Static` runs
the shell with no wallpaper host). Both are on wgpu 31. See the README's
*Known limits*.

## 2. The archive

- `bilva-<version>-win-x64.zip` containing the exe and `LICENSE`, `NOTICE`,
  `README.md`.
- The version is `Cargo.toml`'s `version`; print it on start-up
  (`bilva-wallpaper 0.1.0` already prints).
- Zip with `Compress-Archive` (PowerShell) or `7z a -tzip`.

## 3. The checksum

```
certutil -hashfile bilva-0.1.0-win-x64.zip SHA256
```

Paste the hash on the release page next to the download link. (GitHub also
shows a SHA-256 for every release asset.)

## 4. Code signing

Decided: **not signed** for the first releases. A code-signing certificate is
a recurring cost and an identity check; the project is Apache-2.0 and the
source is public. Note in the README that the binary is unsigned, so
SmartScreen may show "Windows protected your PC" → *More info* → *Run anyway*.

## 5. Smart App Control

Windows 11's Smart App Control blocks unsigned executables with no
reputation. The README must say: if Smart App Control is on, either turn it
off (it cannot be turned back on without a reset) or run from source with
`cargo run --release`.

## 6. The update check

The shape BubuOS uses, worth copying when Bilva ships releases:

1. A small `version.txt` next to the download on the release page (just the
   version number, e.g. `0.1.0`).
2. On start (or on a menu item) the app fetches it over HTTPS and compares it
   with its own version. A newer one offers the download.
3. The download goes to `%TEMP%`, its **SHA-256 is checked against the hash
   published with the release** (section 3) before anything runs, then it is
   started silently (`/SILENT /NORESTART` for an installer, or the two exes
   replaced with the app closed).
4. No other host is contacted. The release page is the only update source.

Not implemented in Bilva yet — `scripts/release.ps1` already prints the hash
that step 3 needs.

## 7. Before publishing

- [ ] Run `scripts/release.ps1` from the repository root: it builds `bilva-wallpaper.exe` and `bilva-shell.exe` in release mode, copies them with README/LICENSE/NOTICE/bilva.toml.example/run.ps1 into `dist/`, zips it to `bilva-release.zip` and prints the SHA-256 to publish.
- [ ] `cargo test` green on the release commit (root: 221 pure-logic tests; `bilva-glass`: 9 render tests; `bilva-shell`: 12 unit tests).
- [ ] `cargo test --test windows -- --test-threads=1` green on Windows 11.
- [ ] `cargo run --release --bin bilva-wallpaper` shows the wallpaper behind
      the icons, and Ctrl+Alt+Shift+Q / Ctrl+C restores the desktop.
- [ ] `LICENSE`, `NOTICE`, `COMPATIBILITY.md` are in the zip.
- [ ] The README states: Windows 11 24H2+ only, Rust + wgpu only, no web
      technology, unsigned binary.
