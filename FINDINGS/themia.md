# Themia

| | |
|---|---|
| Repo | **none — closed source.** A GitHub search for "Themia widgets" returns nothing. |
| Licence | Proprietary: free tier + $19 one-time Pro |
| Language | Tauri (Rust + web view), native binary under 10 MB |
| Stars | n/a |
| Status | active (the Themia blog is the source of the list this folder studies) |

Read 2026-12-31: the Themia blog post "10 Best Free Windows Desktop Customization Tools" (21 Apr 2026) and the Themia blog index. No source, no issue tracker to read.

## What it is

A modern desktop widget app: live widgets (files, weather, CPU/GPU/RAM/disk/network, notes, to-do, clock, battery, email, calendar, stocks, GitHub) dropped on the desktop, laid out per screen, themed in one click, dragged anywhere. Free tier: every widget type, up to 10 widgets across 2 screens. Pro lifts the cap (unlimited widgets, unlimited screens, 5 devices).

## Worth using in Bilva

- **The widget catalogue** — files, weather, system stats, notes, to-do, clock, battery, email, calendar, stocks, GitHub. A concrete list for Bilva's widget set; the first five are local and cheap, the last four need accounts.
- **The free-tier model**: every feature type free, only scale gated (10 widgets / 2 screens). If Bilva ever ships a free/paid split, that is the generous shape.
- **"Under 10 MB, fast startup"** — a Tauri app: Rust host plus a web view. Bilva can beat it with no web view at all.
- **Visual editor, no INI or Lua** — the article's selling point against Rainmeter. Bilva's config should be a UI first and a file second.
- **Connected widgets work on the free tier** (IMAP/CalDAV/Google/Microsoft) — the auth surface is the hard part, not the widget.

## Issues read

None — closed source, no public issue tracker. The only public signals are the blog posts; the article lists no known bugs.

## Licence note

Proprietary. **No code.** Feature list and pricing model only.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §14 (licence).
