# Turning It into a Multithreaded Server

In our single-threaded server, if one client sends a slow request, every other client has to wait in line. Let's upgrade `hello_server` so that each incoming connection is handled concurrently on its own OS thread, tracking total requests safely with `Arc (Mutex U64)` — keeping the exact same clean functional pipeline style!

Update `src/main.rk`:

```rock
> std::concurrency::thread::spawn_detached
> std::io::IoError
> std::io::Read
> std::io::Write
> std::io::net::SocketAddrV4
> std::io::net::TcpListener
> std::io::net::TcpStream

format_response: &Str -> &Str -> String
format_response = status, body ->
    %format "HTTP/1.1 ", status, "\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ", body.len!, "\r\nConnection: close\r\n\r\n", body

first_line: String -> Result String, IoError
first_line = raw ->
    raw.split_once "\r\n"
        <&> (pair -> pair.0)
        !> IoError::InvalidData

route_request: U64 -> String -> String
route_request = request_id, request_line ~>
    if request_line.starts_with "GET / HTTP/1.1"
    then format_response "200 OK", (%format "Hello from Rock! (request #", request_id, ")\n").as_str!
    else if request_line.starts_with "GET /health HTTP/1.1"
    then format_response "200 OK", "ok\n"
    else format_response "404 Not Found", "404: route not found\n"

decode_request: &[U8] -> I64 -> Result String, IoError
decode_request = buffer, count ->
    if count <= 0
    then Err IoError::InvalidData
    else String::from_utf8 (&buffer[..count]) !> IoError::InvalidData

read_request: &mut TcpStream -> Result String, IoError
read_request = stream ->
    mut buffer: [U8; 1024] = [0; 1024]
    stream.read (&mut buffer)
        >>- (count -> decode_request &buffer[..], count)

next_request_id: &Arc (Mutex U64) -> U64
next_request_id = counter ->
    mut guard = (*(*counter)).lock!
    value = guard.get_mut!
    *value = *value + (1 as U64)
    *value

log_io_error: &Str -> (IoError -> ())
log_io_error = label -> err !->
    %println label, ": ", err

log_spawn_error = err !->
    %println "spawn error: ", err

handle_connection: TcpStream -> U64 -> ()
handle_connection = mut stream, request_id !->
    read_request &mut stream
        >>- first_line
        <&> route_request request_id
        >>- (response -> stream.write_str response.as_str!)
        <!> log_io_error "connection error"

dispatch_connection: &Arc (Mutex U64) -> TcpStream -> ()
dispatch_connection = request_count, stream !->
    counter = request_count.clone!
    worker = !->
        id = next_request_id &counter
        handle_connection stream, id
    spawn_detached worker
        <!> log_spawn_error

serve_concurrent: TcpListener -> ()
serve_concurrent = listener !->
    request_count = Arc::new (Mutex::new (0 as U64))
    "Multithreaded server listening on http://127.0.0.1:7878".println!
    loop
        listener.accept!
            <&> (stream !-> dispatch_connection &request_count, stream)
            <!> log_io_error "accept error"

main = !->
    TcpListener::bind (SocketAddrV4::localhost 7878)
        <&> serve_concurrent
        <!> log_io_error "Failed to bind 127.0.0.1:7878"
```

Notice how seamlessly functional composition, ownership, and concurrency work together:

1. `route_request` is curried (`~>`), so `<&> route_request request_id` plugs directly into the `handle_connection` pipeline without a wrapper lambda!
2. `dispatch_connection` clones `request_count`, moves both `stream` and `counter` into the named `worker`, and dispatches it with `spawn_detached worker <!> (...)`.
3. `next_request_id` locks the mutex, increments the counter, and immediately drops the `MutexGuard` before `handle_connection` even starts reading from the socket.

Run `rock run` and send several requests with `curl http://127.0.0.1:7878/` — you'll see the request counter increment on every call!
