package main

import "time"

// Model is the operator-facing projection of one manifest entry deployed to
// this environment. Available means the edge publishes it right now.
type Model struct {
	ID          string
	DisplayName string
	Available   bool
}

// Snapshot is a side-effect-free view of provider and operator state, printed
// by -diagnose. The desktop app and Configure-ClaudeDesktop.ps1 read its
// Claude fields; the rest is the same health picture the old flyout showed.
type Snapshot struct {
	Environment string
	// EdgeReachable is true when the edge answered either its status or its
	// readiness route, ready or not; false means nothing listens.
	EdgeReachable bool
	ProviderReady bool
	// ReadyNote says why a reachable edge is not ready, when the reason is
	// that its default model does not fit.
	ReadyNote       string
	UpstreamReady   bool
	StatusAvailable bool
	SelectedModel   string
	// SelectionNote explains a selection this helper could not honour, such as a
	// saved model that has since been retired. It is empty when the saved
	// selection is the one in use.
	SelectionNote   string
	ActiveModel     string
	Active          int
	Queued          int
	MaxActive       int
	MaxQueue        int
	CapacityOK      bool
	CapacityNote    string
	ClaudeAvailable bool
	ClaudeDetail    string
	ClaudeGatewayOK bool
	Models          []Model
	UpdatedAt       time.Time
}
