# ADR 0028: The IA_SH_2 app owns the logon entry in place of `cia-tray`

## Status

Accepted, 2026-12-05. The owner decided it on 2026-12-04 (decision 2 of the
IA_SH_2 migration plan, `docs/PLANO-MIGRACAO-LANCAMENTO.md` in IA_SH_2). It
amends [ADR 0021](0021-ia-local-tray-owns-startup.md), section 1 ("The tray is
the system's one startup entry"). Nothing in this repository changes behaviour:
the app does the switching, and this record states what it does to the entries
this repository installs.

## Context

ADR 0021 made `cia-tray.exe` the system's one startup entry:
`HKCU\...\Run\CIA Local AI v2 <Env>`, listed in Task Manager as "IA Local".
Starting it at logon put the icon next to the clock, and the tray started the
Router and Edge tasks.

IA_SH_2 is now the owner's front end for this server. It has its own tray window
with the same central (load, switch and unload models, start and stop the
server, open Claude Desktop) in the app's design, its own diagnostic, and an
option that starts the server when the app opens. Two icons for one server, both
starting at logon, would compete for the same actions and confuse which one is
in charge.

## Decision

1. **The app is the logon entry.** The IA_SH_2 option "Abrir o IA_SH_2 com o
   Windows" writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\IA_SH_2`
   = `"<app>.exe" --bandeja`. The app then starts hidden, with only its tray
   icon.
2. **The old entry is disabled, not removed.** The same option marks
   `CIA Local AI v2 <Env>` as disabled in
   `HKCU\...\Explorer\StartupApproved\Run`, with the same bytes Task Manager
   writes when the operator disables an entry there. The `Run` value itself, the
   Start-menu shortcut and `cia-tray.exe` stay as `Install-V2PanelStartup.ps1`
   left them.
3. **Turning the option off undoes only what the app wrote.** The app removes
   its own `Run` value and clears the `StartupApproved` mark only if the bytes
   there are still the ones it wrote. A choice the operator made in Task Manager
   afterwards is kept.
4. **The server still starts.** With "Iniciar o servidor junto" on (the app's
   default), the app starts the Router and Edge tasks when it opens, as
   `cia-tray` did, without loading a model.
5. **This repository does not fight it.** `Install-V2PanelStartup.ps1` already
   reports, and never changes, a choice recorded in `StartupApproved`. It keeps
   doing so: a redeploy does not re-enable the tray at logon.

## Consequences

- One icon at logon, the app's. `cia-tray.exe` remains installed and can still
  be opened by hand, for instance when the app is not installed.
- The contract between the app and this repository grows by two names: the
  `Run` value `CIA Local AI v2 <Env>` and its `StartupApproved` entry. Renaming
  either is a breaking change for IA_SH_2.
- The scheduled tasks are unchanged: they still have no trigger (ADR 0021), and
  whoever starts at logon starts them.
