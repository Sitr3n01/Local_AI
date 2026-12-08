// Command cia-tray is the server's headless helper. It used to be the IA Local
// tray; the desktop app's tray replaced the window, and what other programs
// call stays here under the same name and flags:
//
//   - no action: start the router and edge tasks and exit (the logon entry);
//   - -diagnose: print one sanitized status snapshot as JSON;
//   - -claude-open / -claude-local: open a Claude Desktop instance.
//
// The desktop app, the Claude Local shortcuts and Configure-ClaudeDesktop.ps1
// run it with these flags.
package main

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"

	"github.com/Sitr3n01/Local_AI/server/internal/panel"
)

var version = "dev"

func run(ctx context.Context, args []string, stdout, stderr io.Writer) error {
	flags := flag.NewFlagSet("cia-tray", flag.ContinueOnError)
	flags.SetOutput(stderr)
	configPath := flags.String("config", `C:\IA\local-ai-v2\config\panel.canary.json`, "path to the generated panel configuration")
	diagnose := flags.Bool("diagnose", false, "print one sanitized status snapshot and exit")
	openClaude := flags.Bool("claude-open", false, "open or foreground the signed-in Claude Desktop instance")
	openClaudeLocal := flags.Bool("claude-local", false, "open or foreground the Claude Desktop instance that uses this server, beside the signed-in one")
	if err := flags.Parse(args); err != nil {
		return err
	}
	if flags.NArg() != 0 {
		return fmt.Errorf("unexpected positional arguments: %v", flags.Args())
	}
	actions := 0
	for _, selected := range []bool{*diagnose, *openClaude, *openClaudeLocal} {
		if selected {
			actions++
		}
	}
	if actions > 1 {
		return errors.New("diagnose, Claude open, and Claude local actions are mutually exclusive")
	}
	config, err := panel.LoadConfig(*configPath)
	if err != nil {
		return err
	}
	controller, err := newAppController(config, version)
	if err != nil {
		return err
	}
	if *diagnose {
		snapshot, snapshotErr := controller.Snapshot(ctx)
		output := struct {
			Version  string   `json:"version"`
			Snapshot Snapshot `json:"snapshot"`
			Error    string   `json:"error,omitempty"`
		}{Version: version, Snapshot: snapshot}
		if snapshotErr != nil {
			output.Error = sanitizeDiagnosticError(snapshotErr)
		}
		encoder := json.NewEncoder(stdout)
		encoder.SetIndent("", "  ")
		if err := encoder.Encode(output); err != nil {
			return err
		}
		// Diagnostics carry degraded state in the JSON payload. Returning the
		// snapshot error here would make the Windows GUI entry point display a
		// modal MessageBox and block unattended health collection.
		return nil
	}
	if *openClaude || *openClaudeLocal {
		output := struct {
			Action string `json:"action"`
			Result string `json:"result"`
			Error  string `json:"error,omitempty"`
		}{Action: "claude-open", Result: "opened"}
		open := controller.LaunchClaudeDesktop
		if *openClaudeLocal {
			output.Action, open = "claude-local", controller.OpenClaudeLocal
		}
		operationErr := open(ctx)
		if operationErr != nil {
			output.Result = "failed"
			output.Error = sanitizeDiagnosticError(operationErr)
		}
		encoder := json.NewEncoder(stdout)
		encoder.SetIndent("", "  ")
		if err := encoder.Encode(output); err != nil {
			return err
		}
		if operationErr != nil {
			return fmt.Errorf("%s: %w", output.Action, operationErr)
		}
		return nil
	}
	// Without an action this is the logon entry the old tray left behind: start
	// the router and the edge, as the tray did when it opened, and exit. The
	// window is gone; the desktop app's tray is the only one now.
	return controller.StartServer(ctx)
}

func sanitizeDiagnosticError(err error) string {
	if err == nil {
		return ""
	}
	text := err.Error()
	if len(text) > 400 {
		text = text[:400]
	}
	return text
}

func headlessInvocation(args []string) bool {
	for _, arg := range args {
		switch arg {
		case "-diagnose", "--diagnose", "-claude-open", "--claude-open", "-claude-local", "--claude-local":
			return true
		}
	}
	return false
}
