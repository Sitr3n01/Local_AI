//go:build monitorfixtures

package monitor

import (
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
	"sync"
	"time"
)

// This file exists only in a binary built with -tags monitorfixtures. It lets
// a developer replay recorded snapshots - a load in progress, a request being
// generated, a model that does not fit - to check the page in every state
// without loading anything. A release build never compiles it, so the routes
// and the override below do not exist there.
//
//	CIA_MONITOR_FIXTURES=<dir>   a folder of <name>.json snapshots, and
//	                             optionally <name>.history.json and
//	                             <name>.requests.json beside them
//	GET /api/fixture             lists the names and the one in use
//	GET /api/fixture?name=<name> switches to it ("live" goes back to the
//	                             real collector)
//
// Every timestamp in a fixture is moved by the time since the fixture was
// recorded, so countdowns and "há 3 s" read as they did when it was taken.

var fixtureName = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,40}$`)

type fixtureState struct {
	mu      sync.Mutex
	dir     string
	current string
}

var fixtures fixtureState

func init() {
	dir := os.Getenv("CIA_MONITOR_FIXTURES")
	if dir == "" {
		return
	}
	fixtures.dir = dir
	devRoute = fixtureRoute
	devBody = fixtureBody
}

func fixtureNames() []string {
	entries, err := os.ReadDir(fixtures.dir)
	if err != nil {
		return nil
	}
	var names []string
	for _, entry := range entries {
		name := entry.Name()
		if !strings.HasSuffix(name, ".json") || strings.Count(name, ".") != 1 {
			continue
		}
		base := strings.TrimSuffix(name, ".json")
		if fixtureName.MatchString(base) {
			names = append(names, base)
		}
	}
	sort.Strings(names)
	return names
}

// assetsFromDisk serves the page's files from CIA_MONITOR_ASSETS (the web
// folder of a checkout) instead of the embedded copy, so an edit shows on the
// next reload without a rebuild.
func assetsFromDisk(w http.ResponseWriter, r *http.Request) bool {
	dir := os.Getenv("CIA_MONITOR_ASSETS")
	if dir == "" {
		return false
	}
	var file, contentType string
	switch {
	case r.URL.Path == "/":
		file, contentType = "index.html", "text/html; charset=utf-8"
	case strings.HasPrefix(r.URL.Path, "/assets/") && !strings.Contains(r.URL.Path, ".."):
		file = strings.TrimPrefix(r.URL.Path, "/")
		var ok bool
		if contentType, ok = assetTypes[filepath.Ext(file)]; !ok {
			return false
		}
	default:
		return false
	}
	body, err := os.ReadFile(filepath.Join(dir, filepath.FromSlash(file)))
	if err != nil {
		return false
	}
	w.Header().Set("Content-Type", contentType)
	w.Header().Set("Cache-Control", "no-store")
	_, _ = w.Write(body)
	return true
}

func fixtureRoute(w http.ResponseWriter, r *http.Request) bool {
	if assetsFromDisk(w, r) {
		return true
	}
	if r.URL.Path != "/api/fixture" {
		return false
	}
	name := r.URL.Query().Get("name")
	fixtures.mu.Lock()
	if name == "live" {
		fixtures.current = ""
	} else if name != "" {
		for _, known := range fixtureNames() {
			if known == name {
				fixtures.current = name
			}
		}
	}
	current := fixtures.current
	fixtures.mu.Unlock()
	body, _ := json.Marshal(map[string]any{"current": current, "fixtures": fixtureNames()})
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Cache-Control", "no-store")
	_, _ = w.Write(body)
	return true
}

func fixtureBody(route string) ([]byte, bool) {
	fixtures.mu.Lock()
	current := fixtures.current
	fixtures.mu.Unlock()
	if current == "" {
		return nil, false
	}
	file := current + ".json"
	switch route {
	case "/api/history":
		file = current + ".history.json"
	case "/api/requests":
		file = current + ".requests.json"
	}
	raw, err := os.ReadFile(filepath.Join(fixtures.dir, file))
	if err != nil {
		return nil, false
	}
	snapshotRaw, err := os.ReadFile(filepath.Join(fixtures.dir, current+".json"))
	if err != nil {
		return nil, false
	}
	var head struct {
		GeneratedAt string `json:"generated_at"`
	}
	if json.Unmarshal(snapshotRaw, &head) != nil {
		return raw, true
	}
	recorded, err := time.Parse(time.RFC3339Nano, head.GeneratedAt)
	if err != nil {
		return raw, true
	}
	var value any
	if json.Unmarshal(raw, &value) != nil {
		return raw, true
	}
	shifted, err := json.Marshal(shiftTimes(value, time.Since(recorded)))
	if err != nil {
		return raw, true
	}
	return shifted, true
}

func shiftTimes(value any, delta time.Duration) any {
	switch typed := value.(type) {
	case map[string]any:
		for key, item := range typed {
			typed[key] = shiftTimes(item, delta)
		}
		return typed
	case []any:
		for index, item := range typed {
			typed[index] = shiftTimes(item, delta)
		}
		return typed
	case string:
		if len(typed) >= 20 && typed[4] == '-' && typed[10] == 'T' {
			if parsed, err := time.Parse(time.RFC3339Nano, typed); err == nil {
				return parsed.Add(delta).UTC().Format(time.RFC3339Nano)
			}
		}
		return typed
	default:
		return value
	}
}
