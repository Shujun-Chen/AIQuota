// AIQuota menu bar app (Go + cgo Objective-C bridge + Rust core CLI).
//
// Go owns the state, the 15-minute refresh timer, the embedded HTTP server and
// the menu bar title; the Rust binary `aiquota-cli` does all credential reading
// and provider requests; the TypeScript bundle in web/dist is the panel UI.
package main

/*
#cgo CFLAGS: -fobjc-arc
#cgo LDFLAGS: -framework Cocoa -framework WebKit -framework Foundation
#include <stdlib.h>
#include "bridge.h"
*/
import "C"

import (
	"context"
	"embed"
	"encoding/json"
	"flag"
	"fmt"
	"io/fs"
	"math"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"sync"
	"time"
)

//go:embed web/dist
var webFS embed.FS

type quotaProvider struct {
	ID          string            `json:"id"`
	Name        string            `json:"name"`
	Remaining   *float64          `json:"remaining"`
	AmountText  *string           `json:"amountText"`
	Subtitle    string            `json:"subtitle"`
	DetailLines []string          `json:"detailLines"`
	Error       *string           `json:"error"`
	Windows     []json.RawMessage `json:"windows"`
}

type quotaDoc struct {
	GeneratedAt string          `json:"generatedAt"`
	Providers   []quotaProvider `json:"providers"`
}

type appState struct {
	mu         sync.Mutex
	raw        []byte
	doc        *quotaDoc
	fetchedAt  time.Time
	lastErr    string
	refreshing bool
	didFinish  bool
}

type application struct {
	cli  string
	port int
	st   appState
}

var global *application

func (a *application) menuInfo() (title string, colorHex string) {
	a.st.mu.Lock()
	defer a.st.mu.Unlock()
	if a.st.doc != nil {
		lowest := math.Inf(1)
		found := false
		for _, p := range a.st.doc.Providers {
			if p.Remaining != nil && *p.Remaining < lowest {
				lowest = *p.Remaining
				found = true
			}
		}
		if found {
			switch {
			case lowest >= 60:
				colorHex = "#04B54B"
			case lowest >= 25:
				colorHex = "#F5A623"
			default:
				colorHex = "#F73646"
			}
			return fmt.Sprintf("%d%%", int(math.Round(lowest))), colorHex
		}
	}
	if a.st.refreshing || !a.st.didFinish {
		return "…", "#8E8E93"
	}
	return "!", "#FF9500"
}

func (a *application) refresh() {
	a.st.mu.Lock()
	if a.st.refreshing {
		a.st.mu.Unlock()
		return
	}
	a.st.refreshing = true
	a.st.mu.Unlock()

	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, a.cli)
	cmd.Env = os.Environ()
	out, err := cmd.Output()

	var doc quotaDoc
	var parseErr error
	if err == nil {
		parseErr = json.Unmarshal(out, &doc)
	}

	a.st.mu.Lock()
	defer a.st.mu.Unlock()
	a.st.refreshing = false
	a.st.didFinish = true
	switch {
	case err != nil:
		a.st.lastErr = "aiquota-cli 执行失败: " + err.Error()
	case parseErr != nil:
		a.st.lastErr = "aiquota-cli 输出无法解析"
	default:
		a.st.raw = out
		a.st.doc = &doc
		a.st.fetchedAt = time.Now()
		a.st.lastErr = ""
	}
}

func (a *application) handleQuota(w http.ResponseWriter, r *http.Request) {
	a.st.mu.Lock()
	raw := a.st.raw
	a.st.mu.Unlock()
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.Header().Set("Cache-Control", "no-store")
	if raw == nil {
		_, _ = w.Write([]byte("{\"generatedAt\":\"\",\"providers\":[]}"))
		return
	}
	_, _ = w.Write(raw)
}

func (a *application) handleMeta(w http.ResponseWriter, r *http.Request) {
	a.st.mu.Lock()
	meta := map[string]any{
		"refreshing": a.st.refreshing,
		"lastError":  a.st.lastErr,
		"hasData":    a.st.raw != nil,
		"fetchedAt":  "",
	}
	if !a.st.fetchedAt.IsZero() {
		meta["fetchedAt"] = a.st.fetchedAt.UTC().Format(time.RFC3339)
	}
	a.st.mu.Unlock()
	writeJSON(w, http.StatusOK, meta)
}

func (a *application) handleRefresh(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSON(w, http.StatusMethodNotAllowed, map[string]any{"error": "POST only"})
		return
	}
	go a.refresh()
	writeJSON(w, http.StatusOK, map[string]any{"ok": true})
}

func (a *application) handleQuit(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSON(w, http.StatusMethodNotAllowed, map[string]any{"error": "POST only"})
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{"ok": true})
	go func() {
		time.Sleep(120 * time.Millisecond)
		os.Exit(0)
	}()
}

func writeJSON(w http.ResponseWriter, code int, v any) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.WriteHeader(code)
	_ = json.NewEncoder(w).Encode(v)
}

func (a *application) routes() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("/api/quota", a.handleQuota)
	mux.HandleFunc("/api/meta", a.handleMeta)
	mux.HandleFunc("/api/refresh", a.handleRefresh)
	mux.HandleFunc("/api/quit", a.handleQuit)
	dist, err := fs.Sub(webFS, "web/dist")
	if err != nil {
		panic(err)
	}
	files := http.FileServer(http.FS(dist))
	mux.Handle("/", http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/" {
			w.Header().Set("Cache-Control", "no-store")
		}
		files.ServeHTTP(w, r)
	}))
	return mux
}

func resolveCLI(explicit string) string {
	candidates := []string{}
	if explicit != "" {
		candidates = append(candidates, explicit)
	}
	if env := os.Getenv("AIQUOTA_CLI"); env != "" {
		candidates = append(candidates, env)
	}
	if exe, err := os.Executable(); err == nil {
		dir := filepath.Dir(exe)
		candidates = append(candidates,
			filepath.Join(dir, "aiquota-cli"),
			filepath.Join(dir, "..", "aiquota-cli"),
			filepath.Join(dir, "..", "rust", "target", "release", "aiquota-cli"),
			filepath.Join(dir, "..", "..", "rust", "target", "release", "aiquota-cli"),
		)
	}
	candidates = append(candidates, "rust/target/release/aiquota-cli")
	if home, err := os.UserHomeDir(); err == nil {
		candidates = append(candidates, filepath.Join(home, ".minimax", "aiQuota", "bin", "aiquota-cli"))
	}
	candidates = append(candidates, "aiquota-cli")
	for _, c := range candidates {
		if p, err := exec.LookPath(c); err == nil {
			return p
		}
	}
	return "aiquota-cli"
}

// Exported to Objective-C: current menu bar title and colour.
//
//export aiquotaMenuTitle
func aiquotaMenuTitle() *C.char {
	if global == nil {
		return C.CString("…")
	}
	title, _ := global.menuInfo()
	return C.CString(title)
}

//export aiquotaMenuColorHex
func aiquotaMenuColorHex() *C.char {
	if global == nil {
		return C.CString("#8E8E93")
	}
	_, hex := global.menuInfo()
	return C.CString(hex)
}

func main() {
	cliFlag := flag.String("cli", "", "path to aiquota-cli (default: env AIQUOTA_CLI, bundle neighbour, repo build, PATH)")
	serveOnly := flag.Bool("serve-only", false, "run only the local HTTP server (no menu bar UI)")
	flag.Parse()

	a := &application{cli: resolveCLI(*cliFlag)}
	global = a

	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		fmt.Fprintln(os.Stderr, "listen error:", err)
		os.Exit(1)
	}
	a.port = ln.Addr().(*net.TCPAddr).Port
	srv := &http.Server{Handler: a.routes(), ReadHeaderTimeout: 5 * time.Second}

	go func() { _ = srv.Serve(ln) }()
	go a.refresh()
	go func() {
		ticker := time.NewTicker(15 * time.Minute)
		defer ticker.Stop()
		for range ticker.C {
			a.refresh()
		}
	}()

	if *serveOnly {
		fmt.Printf("AIQuota server-only: http://127.0.0.1:%d/ (cli: %s)\n", a.port, a.cli)
		select {}
	}
	C.run_menu_bar(C.int(a.port))
}
