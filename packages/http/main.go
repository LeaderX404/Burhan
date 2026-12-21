// burhan-http is an optional native HTTP host for trusted Burhan programs.
package main

import (
	"bufio"
	"bytes"
	"context"
	"errors"
	"flag"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/url"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unicode/utf8"
)

const maxBody = 64 << 10
const timeout = 5 * time.Second

var codec = strings.NewReplacer("%", "%25", "\r", "%0D", "\n", "%0A")
var decode = strings.NewReplacer("%25", "%", "%0D", "\r", "%0A", "\n")
var types = map[string]bool{"text/plain": true, "application/json": true, "text/html": true, "": true}

func frame(fields ...string) string {
	for i, v := range fields {
		fields[i] = codec.Replace(v)
	}
	return strings.Join(fields, "\n") + "\n"
}

func field(r *bufio.Scanner, max int) (string, error) {
	if !r.Scan() {
		return "", errors.New("حقل HTTP ناقص أو أكبر من الحد")
	}
	s := decode.Replace(r.Text())
	if !utf8.ValidString(s) || len(s) > max {
		return "", errors.New("حقل HTTP غير صالح")
	}
	return s, nil
}

func scanner(r io.Reader) *bufio.Scanner {
	s := bufio.NewScanner(r)
	s.Buffer(make([]byte, 4096), 3*maxBody+1024)
	return s
}

func body(r io.Reader) (string, error) {
	b, err := io.ReadAll(io.LimitReader(r, maxBody+1))
	if err != nil {
		return "", err
	}
	if len(b) > maxBody || !utf8.Valid(b) {
		return "", errors.New("المتن ليس UTF-8 أو أكبر من 64 KiB")
	}
	return string(b), nil
}

func compile(ctx context.Context, engine, source string) (string, func(), error) {
	dir, err := os.MkdirTemp("", "burhan-http-")
	if err != nil {
		return "", nil, err
	}
	done := func() { _ = os.RemoveAll(dir) }
	pkg := filepath.Join(dir, "script.brh")
	cmd := exec.CommandContext(ctx, engine, "compile", source, pkg)
	cmd.Stderr = os.Stderr
	if err = cmd.Run(); err != nil {
		done()
		return "", nil, fmt.Errorf("تعذر تجميع برنامج برهان: %w", err)
	}
	return pkg, done, nil
}

func reply(engine, pkg string, slots chan struct{}) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		select {
		case slots <- struct{}{}:
			defer func() { <-slots }()
		default:
			http.Error(w, "busy", 503)
			return
		}
		switch r.Method {
		case "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS":
		default:
			http.Error(w, "method not supported", 405)
			return
		}
		data, err := body(r.Body)
		if err != nil {
			http.Error(w, "invalid UTF-8 body or body too large", 400)
			return
		}
		if len(r.URL.RequestURI()) > 4096 || len(r.Header.Get("Content-Type")) > 256 {
			http.Error(w, "request metadata too large", 400)
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), timeout)
		defer cancel()
		cmd := exec.CommandContext(ctx, engine, "exec", pkg)
		cmd.Stdin = strings.NewReader(frame(r.Method, r.URL.RequestURI(), r.Header.Get("Content-Type"), data))
		var out bytes.Buffer
		cmd.Stdout = &bounded{target: &out, left: 3*maxBody + 1024}
		if cmd.Run() != nil {
			http.Error(w, "Burhan handler failed", 502)
			return
		}
		result := scanner(&out)
		status, e1 := field(result, 3)
		typ, e2 := field(result, 64)
		payload, e3 := field(result, maxBody)
		code, e4 := strconv.Atoi(status)
		if e1 != nil || e2 != nil || e3 != nil || e4 != nil || code < 200 || code > 599 || !types[typ] || result.Scan() || result.Err() != nil {
			http.Error(w, "invalid Burhan response", 502)
			return
		}
		if typ == "" {
			typ = "text/plain"
		}
		w.Header().Set("Content-Type", typ+"; charset=utf-8")
		w.Header().Set("X-Content-Type-Options", "nosniff")
		w.WriteHeader(code)
		if r.Method != "HEAD" && code != 204 && code != 205 && code != 304 {
			_, _ = io.WriteString(w, payload)
		}
	})
}

type bounded struct {
	target io.Writer
	left   int
}

func (b *bounded) Write(p []byte) (int, error) {
	if len(p) > b.left {
		return 0, errors.New("خرج برهان تجاوز الحد")
	}
	n, e := b.target.Write(p)
	b.left -= n
	return n, e
}

func origin(raw string) (*url.URL, error) {
	u, err := url.Parse(raw)
	if err != nil || u.Hostname() == "" || u.User != nil || u.Opaque != "" || u.Fragment != "" || u.RawQuery != "" || u.ForceQuery || (u.Path != "" && u.Path != "/") || (u.Scheme != "http" && u.Scheme != "https") {
		return nil, errors.New("حدد أصل HTTP(S) صريحًا، دون بيانات دخول أو مسار")
	}
	return u, nil
}

func request(ctx context.Context, c *http.Client, base *url.URL, method, path, typ, data string) (int, string, string, error) {
	switch method {
	case "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS":
	default:
		return 0, "", "", errors.New("طريقة HTTP غير مدعومة")
	}
	if len(path) > 4096 || !strings.HasPrefix(path, "/") || strings.HasPrefix(path, "//") || strings.ContainsAny(path, "\\#\r\n") || !types[typ] || len(data) > maxBody {
		return 0, "", "", errors.New("مسار أو نوع أو متن غير صالح")
	}
	rel, err := url.ParseRequestURI(path)
	if err != nil || rel.IsAbs() || rel.Host != "" {
		return 0, "", "", errors.New("يجب أن يبقى المسار على الأصل المحدد")
	}
	u := *base
	u.Path = rel.Path
	u.RawPath = rel.RawPath
	u.RawQuery = rel.RawQuery
	u.ForceQuery = rel.ForceQuery
	req, err := http.NewRequestWithContext(ctx, method, u.String(), strings.NewReader(data))
	if err != nil {
		return 0, "", "", err
	}
	if typ != "" {
		req.Header.Set("Content-Type", typ)
	}
	res, err := c.Do(req)
	if err != nil {
		return 0, "", "", err
	}
	defer res.Body.Close()
	payload, err := body(res.Body)
	return res.StatusCode, res.Header.Get("Content-Type"), payload, err
}

func client(ctx context.Context, engine, pkg string, base *url.URL, out io.Writer) error {
	cmd := exec.CommandContext(ctx, engine, "exec", pkg)
	cmd.Stderr = os.Stderr
	in, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	from, err := cmd.StdoutPipe()
	if err != nil {
		_ = in.Close()
		return err
	}
	if err = cmd.Start(); err != nil {
		_ = in.Close()
		_ = from.Close()
		return err
	}
	defer func() {
		_ = in.Close()
		_ = from.Close()
		_ = cmd.Process.Kill()
		if cmd.ProcessState == nil {
			_ = cmd.Wait()
		}
	}()
	s := scanner(from)
	method, e1 := field(s, 12)
	path, e2 := field(s, 4096)
	typ, e3 := field(s, 64)
	data, e4 := field(s, maxBody)
	if e1 != nil || e2 != nil || e3 != nil || e4 != nil {
		return errors.New("طلب برهان غير صالح")
	}
	tr := http.DefaultTransport.(*http.Transport).Clone()
	tr.Proxy = nil
	tr.MaxResponseHeaderBytes = 16 << 10
	defer tr.CloseIdleConnections()
	transport := &http.Client{Transport: tr, Timeout: timeout, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	status, kind, payload, err := request(ctx, transport, base, method, path, typ, data)
	if err != nil {
		return fmt.Errorf("تعذر طلب HTTP: %w", err)
	}
	if _, err = io.WriteString(in, frame(strconv.Itoa(status), kind, payload)); err != nil {
		return err
	}
	_ = in.Close()
	for s.Scan() {
		if _, err = fmt.Fprintln(out, s.Text()); err != nil {
			return err
		}
	}
	if err = s.Err(); err != nil {
		return err
	}
	return cmd.Wait()
}

func run(args []string) error {
	if len(args) == 0 {
		return errors.New("الاستخدام: burhan-http serve|request [خيارات] ملف.burhan")
	}
	mode := args[0]
	f := flag.NewFlagSet(mode, flag.ContinueOnError)
	engine := f.String("engine", "burhan_logic_engine", "مسار مشغّل برهان")
	addr := f.String("listen", "127.0.0.1:8080", "عنوان الخادم المحلي")
	base := f.String("origin", "http://127.0.0.1:8080", "أصل العميل")
	if err := f.Parse(args[1:]); err != nil {
		return err
	}
	if (mode != "serve" && mode != "request") || f.NArg() != 1 {
		return errors.New("استخدم serve أو request مع ملف برهان واحد")
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	setup, cancel := context.WithTimeout(ctx, 30*time.Second)
	defer cancel()
	pkg, cleanup, err := compile(setup, *engine, f.Arg(0))
	if err != nil {
		return err
	}
	defer cleanup()
	if mode == "request" {
		u, err := origin(*base)
		if err != nil {
			return err
		}
		call, cancel := context.WithTimeout(ctx, 2*timeout)
		defer cancel()
		return client(call, *engine, pkg, u, os.Stdout)
	}
	host, _, err := net.SplitHostPort(*addr)
	if err != nil || net.ParseIP(host) == nil || !net.ParseIP(host).IsLoopback() {
		return errors.New("هذا الإصدار يستمع على عنوان loopback صريح فقط")
	}
	listener, err := net.Listen("tcp", *addr)
	if err != nil {
		return err
	}
	server := &http.Server{Handler: reply(*engine, pkg, make(chan struct{}, 4)), ReadHeaderTimeout: 2 * time.Second, ReadTimeout: timeout, WriteTimeout: 2 * timeout, IdleTimeout: timeout, MaxHeaderBytes: 16 << 10}
	done := make(chan error, 1)
	go func() { done <- server.Serve(listener) }()
	log.Printf("HTTP listening on %s", listener.Addr())
	select {
	case err = <-done:
		return err
	case <-ctx.Done():
		quit, cancel := context.WithTimeout(context.Background(), 2*timeout)
		defer cancel()
		return server.Shutdown(quit)
	}
}

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
