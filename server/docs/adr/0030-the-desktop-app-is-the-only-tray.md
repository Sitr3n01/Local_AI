# ADR 0030: The desktop app is the only tray; `cia-tray` keeps only its headless part

## Status

Accepted, 2026-12-08. The owner asked for it with the merge of this server and
the IA_SH_2 desktop app into one repository, Local_AI. It amends
[ADR 0021](0021-ia-local-tray-owns-startup.md) (the flyout) and
[ADR 0028](0028-ia-sh-2-owns-the-logon-entry.md) (the app's `Run` value, now
named after the app's new name, Local AI).

## Context

Since ADR 0028 the desktop app owns the logon entry and has its own tray window
with the same central: load, switch and unload models, start and stop the
server, open Claude Desktop. The server still shipped its own Win32 flyout
(`internal/trayui`, about 3,700 lines with tests), a second interface for the
same actions in another design.

`cia-tray.exe` is not only that window. Other programs call its headless modes:

- the desktop app runs `-claude-open` and `-claude-local` to open Claude
  Desktop, and `-diagnose` to show whether Claude Desktop and its gateway are
  ready;
- the "Claude Local" shortcuts that `New-V2ClaudeShortcuts.ps1` creates on the
  owner's desktop point at `cia-tray.exe -claude-local`;
- `Configure-ClaudeDesktop.ps1` reads `-diagnose`;
- the `Run` entry ADR 0021 installed starts it with no flags at logon, which
  started the router and edge tasks.

## Decision

1. **The window goes.** `internal/trayui` and the icon generator that drew its
   mark are removed. The controller loses the actions only the window used
   (pick, load, switch and unload a model, stop the server, open the monitor).
2. **The executable stays, same name and flags.** `-diagnose`, `-claude-open`
   and `-claude-local` behave as before, and the diagnosis keeps its JSON shape.
   Nothing that calls them changes: the app, the shortcuts, the scripts, the
   build and the release transaction.
3. **With no flags it starts the server and exits.** A logon entry the owner
   kept from ADR 0021 still brings the router and edge up, now without an icon.
   The app's option from ADR 0028 still disables that entry when the app takes
   over.

## Consequences

- One tray, in the app's design. The server is headless apart from the
  browser monitor, which stays as the data source of the app's server panel.
- The name `cia-tray` no longer describes the binary. Renaming it would break
  the shortcuts already on the desktop and needs a transition in the app, the
  scripts and the release; it is left for a later decision.
- Rolling back to an earlier release restores the old `cia-tray.exe` with its
  window, which coexists with the app as it did before this record.
