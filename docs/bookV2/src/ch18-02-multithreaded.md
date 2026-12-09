# Turning It into a Multithreaded Server

In our single-threaded server, if one client sends a slow request, every other client has to wait in line. Let's upgrade `hello_server` so that each incoming connection is handled concurrently on its own OS thread, and let's track the total number of requests served using an `Arc (Mutex U64)`!

Update `src/main.rk`:

```rock
> std::concurrency::thread::spawn_detached
> std::io::Read
> std::io::Write
> std::io::net::SocketAddrV4
> std::io::net::TcpListener
> std::io::net::TcpStream

format_response: &Str -> &Str -> String
format_response = status, body ->
    %format "HTTP/1.1 ", status, "\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ", body.len!, "\r\nConnection: close\r\n\r\n", body

route_request: &Str -> U64 -> String
route_request = request_line, request_id ->
    if request_line.starts_with "GET / HTTP/1.1"
        body = %format "Hello from Rock! (request #", request_id, ")\n"
        format_response "200 OK", body.as_str!
    else if request_line.starts_with "GET /health HTTP/1.1"
        format_response "200 OK", "ok\n"
    else
        format_response "404 Not Found", "404: route not found\n"

handle_connection: TcpStream -> U64 -> ()
handle_connection = mut stream, request_id !->
    mut buffer: [U8; 1024] = [0; 1024]
    match stream.read (&mut buffer)
        Ok count =>
            if count <= 0
                return
            match String::from_utf8 (&buffer[..count])
                Some raw =>
                    first_line = match raw.split_once "\r\n"
                        Some (line, _) => line
                        None => raw.clone!
                    response = route_request first_line.as_str!, request_id
                    stream.write_str response.as_str!
                None =>
                    bad = format_response "400 Bad Request", "invalid UTF-8\n"
                    stream.write_str bad.as_str!
        Err err => %println "read error: ", err

next_request_id: &Arc (Mutex U64) -> U64
next_request_id = counter ->
    mut guard = (*(*counter)).lock!
    value = guard.get_mut!
    *value = *value + (1 as U64)
    *value

main = !->
    addr = SocketAddrV4::localhost 7878
    listener = match TcpListener::bind addr
        Ok bound => bound
        Err err =>
            %println "Failed to bind 127.0.0.1:7878: ", err
            return

    request_count = Arc::new (Mutex::new (0 as U64))
    "Multithreaded server listening on http://127.0.0.1:7878".println!

    loop
        match listener.accept!
            Ok stream =>
                counter = request_count.clone!
                match spawn_detached (->
                    id = next_request_id &counter
                    handle_connection stream, id
                    return)
                    Ok _ => ()
                    Err err => %println "spawn error: ", err
            Err err => %println "accept error: ", err
```

Notice how seamlessly Rock's ownership and concurrency rules fit together:

1. `stream` (an owned `TcpStream`) and `counter` (an owned clone of `Arc (Mutex U64)`) are both `Owned` and `Send`, so the closure moves them safely into the worker thread.
2. `next_request_id` locks the mutex, increments the counter, and immediately drops the `MutexGuard` before `handle_connection` even starts reading from the socket.
3. When each worker finishes `handle_connection`, `stream` and `counter` are dropped automatically.

Run `rock run` and send several requests with `curl http://127.0.0.1:7878/` — you'll see the request counter increment on every call!
