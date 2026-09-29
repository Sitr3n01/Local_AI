package monitor

import (
	"context"
	"errors"
	"regexp"
	"strconv"
	"sync"
	"time"

	"github.com/sitr3n/local-ai-provider/internal/adminpipe"
)

// The monitor exposes exactly two mutations: switch to a model, and unload the
// loaded one. Both travel over the edge's DACL-protected administrative pipe,
// which the operating system authenticates, so the monitor still holds no
// credential. What it adds is a route from a browser page to that pipe, and
// every control in this file and in server.go exists to keep that route from
// being usable by anything but the operator in front of the machine:
//
//   - the request must come from this page, in this user's browser
//     (server.go: sameOrigin, peer check);
//   - the operator must confirm it in a native dialog the page cannot reach,
//     which expires on its own (approve_windows.go) - ADR 0018's control 1;
//   - the model must be one the edge itself lists, and only one operation may
//     be pending at a time.
//
// Drain and resume are deliberately absent: they are release-transaction
// verbs, not something a status page should be one click away from.
const (
	actionSwitch = adminpipe.OperationSwitch
	actionUnload = adminpipe.OperationUnload

	// operationTimeout bounds the pipe exchange. A switch returns only once the
	// new model has loaded, and the largest profiles take minutes to map.
	operationTimeout = 5 * time.Minute
)

// Operation states, in order.
const (
	stateAwaitingConfirmation = "awaiting_confirmation"
	stateRunning              = "running"
	stateSucceeded            = "succeeded"
	stateFailed               = "failed"
	stateDeclined             = "declined"
	stateExpired              = "expired"
)

// ControlOptions says how the monitor reaches the administrative pipe. An empty
// Pipe disables the controls.
type ControlOptions struct {
	Pipe   string
	Server string
}

type approval int

const (
	approvalDeclined approval = iota
	approvalGranted
	approvalExpired
)

// approvalRequest is what the confirmation dialog shows. Every string in it
// comes from the edge's status, which binds model IDs and names to the manifest.
type approvalRequest struct {
	Environment string
	Action      string
	Model       string
	DisplayName string
	Replaces    string
}

type approver interface {
	approve(approvalRequest) approval
}

type adminExecutor interface {
	Execute(ctx context.Context, request adminpipe.Request) (adminpipe.Result, error)
}

type operationView struct {
	ID          string `json:"id"`
	Action      string `json:"action"`
	Model       string `json:"model"`
	State       string `json:"state"`
	Error       string `json:"error,omitempty"`
	RequestedAt string `json:"requested_at"`
	FinishedAt  string `json:"finished_at,omitempty"`
}

type controlView struct {
	Available bool           `json:"available"`
	Reason    string         `json:"reason,omitempty"`
	Operation *operationView `json:"operation,omitempty"`
}

// actionError is a refusal made before anything was attempted. Code is one of
// the fixed strings below; the page maps it to a sentence.
type actionError struct {
	Status int
	Code   string
}

type controller struct {
	environment string
	reason      string
	executor    adminExecutor
	approver    approver
	status      func() *edgeStatus
	refresh     func()
	now         func() time.Time
	log         func(event string, fields map[string]any)

	mu      sync.Mutex
	nextID  uint64
	pending bool
	current *operationView
}

func (c *controller) view() controlView {
	if c == nil {
		return controlView{Reason: "disabled"}
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	out := controlView{Available: c.reason == "", Reason: c.reason}
	if c.current != nil {
		operation := *c.current
		out.Operation = &operation
	}
	return out
}

// start validates a request and, if it may proceed, begins it in the
// background: the confirmation dialog blocks for up to approvalTimeout and the
// operation itself for minutes, and neither should hold an HTTP request open.
func (c *controller) start(action, model string) (operationView, *actionError) {
	if c == nil || c.reason != "" {
		return operationView{}, &actionError{Status: 503, Code: "controls_unavailable"}
	}
	if action != actionSwitch && action != actionUnload {
		return operationView{}, &actionError{Status: 400, Code: "unknown_action"}
	}
	modelID, err := adminpipe.ValidateModelID(model)
	if err != nil || modelID != model {
		return operationView{}, &actionError{Status: 400, Code: "invalid_model"}
	}
	status := c.status()
	if status == nil {
		return operationView{}, &actionError{Status: 503, Code: "status_unavailable"}
	}
	displayName, listed := rosterName(status, modelID)
	if !listed {
		return operationView{}, &actionError{Status: 404, Code: "unknown_model"}
	}
	switch {
	case action == actionSwitch && status.ActiveModel == modelID:
		return operationView{}, &actionError{Status: 409, Code: "model_already_loaded"}
	case action == actionUnload && status.ActiveModel != modelID:
		return operationView{}, &actionError{Status: 409, Code: "model_not_loaded"}
	case status.Gate.Active > 0 || status.Gate.Queued > 0:
		// The edge refuses control while inference holds the gate. Saying so
		// here spares the operator a dialog whose answer cannot matter.
		return operationView{}, &actionError{Status: 409, Code: "inference_busy"}
	}
	replaces := ""
	if action == actionSwitch && status.ActiveModel != "" {
		replaces, _ = rosterName(status, status.ActiveModel)
	}

	c.mu.Lock()
	if c.pending {
		c.mu.Unlock()
		return operationView{}, &actionError{Status: 409, Code: "operation_in_progress"}
	}
	c.pending = true
	c.nextID++
	operation := &operationView{
		ID:          "op-" + strconv.FormatUint(c.nextID, 10),
		Action:      action,
		Model:       modelID,
		State:       stateAwaitingConfirmation,
		RequestedAt: c.now().UTC().Format(time.RFC3339Nano),
	}
	c.current = operation
	view := *operation
	c.mu.Unlock()

	c.log("operation", map[string]any{"id": view.ID, "action": action, "model": modelID, "state": view.State})
	go c.run(operation, approvalRequest{
		Environment: c.environment,
		Action:      action,
		Model:       modelID,
		DisplayName: displayName,
		Replaces:    replaces,
	})
	return view, nil
}

func (c *controller) run(operation *operationView, request approvalRequest) {
	switch c.approver.approve(request) {
	case approvalGranted:
	case approvalExpired:
		c.finish(operation, stateExpired, "")
		return
	default:
		c.finish(operation, stateDeclined, "")
		return
	}

	c.setState(operation, stateRunning)
	ctx, cancel := context.WithTimeout(context.Background(), operationTimeout)
	defer cancel()
	_, err := c.executor.Execute(ctx, adminpipe.Request{Operation: request.Action, ModelID: request.Model})
	if err != nil {
		c.finish(operation, stateFailed, failureCode(err))
		return
	}
	c.finish(operation, stateSucceeded, "")
}

func (c *controller) setState(operation *operationView, state string) {
	c.mu.Lock()
	operation.State = state
	view := *operation
	c.mu.Unlock()
	c.log("operation", map[string]any{"id": view.ID, "action": view.Action, "model": view.Model, "state": state})
}

func (c *controller) finish(operation *operationView, state, code string) {
	c.mu.Lock()
	operation.State = state
	operation.Error = code
	operation.FinishedAt = c.now().UTC().Format(time.RFC3339Nano)
	c.pending = false
	view := *operation
	c.mu.Unlock()
	fields := map[string]any{"id": view.ID, "action": view.Action, "model": view.Model, "state": state}
	if code != "" {
		fields["error"] = code
	}
	c.log("operation", fields)
	if c.refresh != nil {
		// The page should see the new model at once, not at the next poll.
		c.refresh()
	}
}

func rosterName(status *edgeStatus, id string) (string, bool) {
	for _, model := range status.Models {
		if model.ID == id {
			if model.DisplayName != "" {
				return model.DisplayName, true
			}
			return id, true
		}
	}
	return "", false
}

var safeFailureCode = regexp.MustCompile(`^[a-z][a-z0-9_]{0,63}$`)

// failureCode reduces an error to a code the page can translate. The edge's
// own codes are fixed strings it chose; anything else - including a transport
// failure whose text names a path - collapses to a generic code rather than
// being passed through.
func failureCode(err error) string {
	var pipeErr *adminpipe.Error
	switch {
	case errors.As(err, &pipeErr) && safeFailureCode.MatchString(pipeErr.Code):
		return pipeErr.Code
	case errors.Is(err, adminpipe.ErrNotListening):
		return "admin_pipe_not_listening"
	case errors.Is(err, adminpipe.ErrUnsupported):
		return "admin_pipe_unsupported"
	case errors.Is(err, context.DeadlineExceeded):
		return "admin_timeout"
	default:
		return "admin_transport_failed"
	}
}
