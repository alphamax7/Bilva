# Flow Launcher

| | |
|---|---|
| Repo | https://github.com/Flow-Launcher/Flow.Launcher |
| Licence | MIT |
| Language | C# / WPF (.NET) |
| Stars | 16.5k (2027-01-01) |
| Status | active, pushed 2026-12-29 |

Read 2027-01-01: README, the source tree (about 1,000 paths), the Explorer
plugin's three search backends, the plugin interfaces and `Result`.

## What it is

A keyboard launcher: type, get results from plugins, press Enter. Ships
plugins for programs, files (Explorer), web search, calculator, Windows
settings, shell, browser bookmarks, plugins manager, process killer, URL.

## Worth using in Bilva

- **Three file-search backends behind one interface**
  (`Plugins/Flow.Launcher.Plugin.Explorer/Search/`):
  - **Everything** — `Search/Everything/EverythingAPI.cs`, `EverythingApiV3.cs`,
    `Everything3ApiDllImport.cs`, the `Everything.dll` / `Everything3.dll` SDK
    shipped in the plugin. The query builder (`EverythingHelper.PrepareQuery`)
    maps a leading `@` to regex mode, `parent:"…"` (non-recursive) and
    `content:"…"` for content search. The API returns highlight indexes, used
    for `TitleHighlightData`.
  - **Windows Index** — `Search/WindowsIndex/WindowsIndex.cs` talks **OLE DB**
    (`System.Data.OleDb`, provider for `Microsoft.Search.Interop`), builds
    `SELECT TOP n System.FileName, System.ItemUrl, System.ItemType FROM
    SystemIndex WHERE … ORDER BY …`, escapes OLE DB reserved characters with a
    regex, and turns `System.ItemUrl` (`file:…`) into a local path (encoding
    `#` as `%23` first). A ready reference if Bilva ever wants the Windows
    search index next to Everything.
  - **Directory walk** — `Search/DirectoryInfo/DirectoryInfoSearch.cs`, the
    fallback when neither index is available.
  - The provider interfaces (`Search/IProvider/IIndexProvider.cs`,
    `IPathIndexProvider.cs`, `IContentIndexProvider.cs`) are a clean way to
    keep the three behind one call.
- **Action keywords**: each prefix maps to a keyword and an allowed result
  type list (`_allowedTypesByActionKeyword`: file search, folder search,
  both); results dedupe through a `PathEqualityComparator` (title + subtitle,
  case-insensitive).
- **Plugin contract** (`Flow.Launcher.Plugin/Interfaces/IPlugin.cs`,
  `Result.cs`): `Query(Query) -> List<Result>`, `Init(PluginInitContext)`;
  each `Result` carries `Title`, `SubTitle`, `Score` (`MaxScore`),
  `Action`/`AsyncAction`, `IcoPath`, `AutoCompleteText`, `TitleHighlightData`,
  optional `PreviewPanel`. `IAsyncPlugin` for slow sources, `IResultUpdateRegister`
  for results that arrive after the query returns — the model Bilva's quick
  search should follow.
- **Calculator plugin** (`Plugins/Flow.Launcher.Plugin.Calculator`) — the
  expression evaluation Bilva's quick search is missing (`15% of 80`).

## What breaks in practice

- The Everything backend needs the Everything service running; when it is not,
  the plugin falls back to the directory walk (the same fallback Bilva's
  `search.rs` needs).
- Windows Index results lag behind the indexer — new files do not appear until
  Windows indexes them.
- Plugin store and plugin API versions have their own migration path
  (`plugin_api_v2`), a reminder that a plugin contract needs a version field.

## Licence note

MIT — usable with attribution in `NOTICE`. The code is C#/WPF; a Rust port
would be a rewrite of the query builders, not a copy.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §14 (licence). Open item in
[`TODO.md`](../TODO.md): "Everything IPC for instant file search".
