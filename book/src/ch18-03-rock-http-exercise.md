# Going Further: Exercise with `rock_http`

Building an HTTP server directly on `TcpListener` teaches you how sockets, framing, ownership, and threads work under the hood. In a production service, however, you rarely want to hand-parse HTTP headers, query strings, status codes, or request size limits yourself.

As a short follow-up exercise, try rebuilding the exact same `/` and `/health` service using the **`rock_http`** package!

## Step 1: Add `rock_http` to `rock.toml`

Create a new project (`rock new http_exercise`) and add `rock_http` as either a local path dependency or a pinned GitHub dependency in `rock.toml`:

```toml
[crate]
name = "http_exercise"
version = "0.1.0"

[[bin]]

[dependencies]
# Either a local checkout:
rock_http = { path = "../rock_http" }

# Or a pinned GitHub commit:
# rock_http = { git = "https://github.com/Rock-lang-org/rock_http", rev = "<40-char-commit-hash>" }
```

## Step 2: Challenge Tasks

1. Replace the manual `format_response` and `first_line` string parsing with `rock_http`'s request and response types.
2. Add a `GET /echo` route that inspects a custom request header (for example, `X-Client-Name`) and returns a personalized `200 OK` greeting, or `400 Bad Request` if the header is missing.
3. Return `405 Method Not Allowed` when a client sends `POST /health` instead of `GET /health`.
4. Verify every route with `curl -i`!

## Congratulations!

You've made it through the entire Rock book — from your first `Hello, Rock!` program to ownership, generics, traits, functional pipelines, higher-kinded types, `unsafe`/FFI, and a multithreaded HTTP server!

Use the **Appendixes** whenever you want a quick lookup of syntax, operator precedences, CLI/editor tooling, prelude items, or current compiler limitations. Happy hacking in Rock!
