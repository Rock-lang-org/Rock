# Building a Single-Threaded Web Server

Let's create a new project:

```sh
cd ~/projects
rock new hello_server
cd hello_server
```

## Listening for TCP Connections — The Functional Way

HTTP runs on top of TCP. Rock's `std::io::net` module provides `SocketAddrV4`, `TcpListener`, and `TcpStream`. Both `TcpListener` and `TcpStream` implement `Drop` (closing sockets automatically), and `TcpStream` implements `Read` and `Write`.

Let's build our HTTP/1.1 server as a series of small, composable functions connected with `|>`, `<&>`, `>>-`, and `<!>` — keeping every error path clean and flat instead of nesting `match` pyramids:

```rock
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

route_request: String -> String
route_request = request_line ->
    if request_line.starts_with "GET / HTTP/1.1"
    then format_response "200 OK", "Hello from Rock!\n"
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

log_error: &Str -> (IoError -> ())
log_error = label -> err !->
    %println label, ": ", err

handle_connection: TcpStream -> ()
handle_connection = mut stream !->
    read_request &mut stream
        >>- first_line
        <&> route_request
        >>- (response -> stream.write_str response.as_str!)
        <!> log_error "connection error"

serve_forever: TcpListener -> ()
serve_forever = listener !->
    "Listening on http://127.0.0.1:7878".println!
    loop
        listener.accept!
            <&> handle_connection
            <!> log_error "accept error"

main = !->
    TcpListener::bind (SocketAddrV4::localhost 7878)
        <&> serve_forever
        <!> log_error "Failed to bind 127.0.0.1:7878"
```

Look how readable every single stage is:

- `handle_connection` is a straight four-step pipeline: `read_request` → extract `first_line` with `>>-` (`.and_then`) → `route_request` with `<&>` (`.map`) → write the response with `>>-` (`.and_then`) → log any error with `<!>` (`.map_err`).
- `serve_forever` loops on `listener.accept! <&> handle_connection <!> ...`, moving each owned `TcpStream` into `handle_connection`, where `Drop` closes the socket automatically when the function finishes.
- `main` binds the address and chains straight into `serve_forever` — zero nested `match` blocks anywhere!

## Testing the Server

Start the server in one terminal:

```sh
rock run
```

In another terminal, test all three routes with `curl`:

```sh
curl -i http://127.0.0.1:7878/
curl -i http://127.0.0.1:7878/health
curl -i http://127.0.0.1:7878/missing
```

You should see `200 OK` with `Hello from Rock!`, `200 OK` with `ok`, and `404 Not Found`!

Right now, however, our server handles only one connection at a time. Next, let's make it **multithreaded**!
