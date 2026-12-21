package main

import (
	"bytes"
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestFraming(t *testing.T) {
	for _, want := range []string{"", "مرحبًا\nبالجميع\r\n", "%25%0A%0D", strings.Repeat("%", maxBody)} {
		got, err := field(scanner(strings.NewReader(frame(want))), maxBody)
		if err != nil || got != want {
			t.Fatalf("frame round trip failed: %v (%d bytes)", err, len(want))
		}
	}
	if _, err := body(strings.NewReader(strings.Repeat("a", maxBody+1))); err == nil {
		t.Fatal("accepted oversized body")
	}
}
func TestRequest(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "POST" || r.URL.RequestURI() != "/echo?q=%25" || r.Header.Get("Content-Type") != "text/plain" {
			t.Errorf("unexpected request %v", r)
		}
		p, _ := io.ReadAll(r.Body)
		w.Header().Set("Content-Type", "text/plain")
		w.WriteHeader(201)
		_, _ = w.Write(p)
	}))
	defer srv.Close()
	u, err := origin(srv.URL)
	if err != nil {
		t.Fatal(err)
	}
	code, typ, p, err := request(context.Background(), srv.Client(), u, "POST", "/echo?q=%25", "text/plain", "مرحبا\n%0A")
	if err != nil || code != 201 || typ != "text/plain" || p != "مرحبا\n%0A" {
		t.Fatalf("%d %q %q %v", code, typ, p, err)
	}
	for _, path := range []string{"https://example.test/", "//example.test/", "/a#x", "/a\nb"} {
		if _, _, _, err := request(context.Background(), srv.Client(), u, "GET", path, "", ""); err == nil {
			t.Errorf("accepted %q", path)
		}
	}
}
func TestBurhanRoundTrip(t *testing.T) {
	engine := os.Getenv("BURHAN_ENGINE")
	if engine == "" {
		t.Skip("set BURHAN_ENGINE to test the real compiler and runtime")
	}
	if !filepath.IsAbs(engine) {
		t.Fatal("BURHAN_ENGINE must be an absolute path")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	server, cleanup, err := compile(ctx, engine, "demo-server.burhan")
	if err != nil {
		t.Fatal(err)
	}
	defer cleanup()
	caller, drop, err := compile(ctx, engine, "demo-client.burhan")
	if err != nil {
		t.Fatal(err)
	}
	defer drop()
	srv := httptest.NewServer(reply(engine, server, make(chan struct{}, 4)))
	defer srv.Close()
	u, err := origin(srv.URL)
	if err != nil {
		t.Fatal(err)
	}
	var out bytes.Buffer
	if err = client(ctx, engine, caller, u, &out); err != nil {
		t.Fatal(err)
	}
	if want := "200\n{\"حالة\":\"جاهز\"}\n"; out.String() != want {
		t.Fatalf("got %q, want %q", out.String(), want)
	}
	code, _, got, err := request(ctx, srv.Client(), u, "POST", "/echo", "text/plain", "أ\r\nب %0D")
	if err != nil || code != 200 || got != "أ\r\nب %0D" {
		t.Fatalf("echo: %d %q %v", code, got, err)
	}
	code, _, got, err = request(ctx, srv.Client(), u, "GET", "/missing", "", "")
	if err != nil || code != 404 || got != "المسار غير موجود" {
		t.Fatalf("404: %d %q %v", code, got, err)
	}
}
