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


## The two search backends (read 2027-01-01)

`Plugins/Flow.Launcher.Plugin.Explorer/Search/` — `Everything/` and
`WindowsIndex/`.

### Everything (`EverythingApiDllImport.cs`, `EverythingAPI.cs`)

Flow Launcher calls the **Everything SDK DLL** (not the WM_COPYDATA IPC):

* `Everything_SetSearchW(query)`, `Everything_SetSort(...)`,
  `Everything_SetRequestFlags(EVERYTHING_REQUEST_FULL_PATH_AND_FILE_NAME |
  EVERYTHING_REQUEST_RUN_COUNT)`, `Everything_SetMax(n)` / `SetOffset(n)`,
  `Everything_SetMatchPath/Case/WholeWord/Regex(bool)`;
* `Everything_QueryW(true)` — wait for the result; false → check
  `Everything_GetLastError()`;
* `Everything_GetNumResults()`, `Everything_GetResultFullPathNameW(idx, buf,
  len)`, `Everything_IsFolderResult(idx)`, `Everything_GetTotResults()`;
* `Everything_Reset()` after the batch.

The DLL (Everything64.dll) is loaded by name; the SDK's own DLL path is
configured in the plugin settings. For a Rust program the same functions can
be called from the DLL with `LoadLibrary`/`GetProcAddress`, or the
WM_COPYDATA IPC can be used with no DLL at all.

### The Windows Index (`WindowsIndex.cs`, `QueryConstructor.cs`)

* **OLE DB** via `System.Data.OleDb`: `OleDbConnection(connectionString)` →
  `OleDbCommand(query)` → `ExecuteReaderAsync`. The connection string comes
  from a query helper built on **`Microsoft.Search.Interop`** (the Windows
  Search API's `ISearchQueryHelper`), which supplies the provider and the
  `SystemIndex` catalog.
* The query is **SQL over the SystemIndex catalog**:
  `SELECT TOP n System.FileName, System.ItemUrl, System.ItemType FROM
  SystemIndex WHERE <scope> <constraints> ORDER BY <order>`; the content
  search adds `CONTAINS(...)`-style constraints on `System.FileName` /
  content properties.
* A reserved-character regex guards user text before it goes into the SQL
  (OLE DB keywords and `%`, `_`, `[`, `]`).

Bilva's search is a name-only walk (`bilva::filesearch`, depth 4, 20 000
entries). The cheap next step is the Everything DLL/IPC; the Windows Index
would be an OLE DB client, which is much more code for a worse index.

MIT — usable with attribution in `NOTICE`. The code is C#/WPF; a Rust port
would be a rewrite of the query builders, not a copy.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §14 (licence). Open item in
[`TODO.md`](../TODO.md): "Everything IPC for instant file search".
