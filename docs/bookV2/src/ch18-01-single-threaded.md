# Building a Single-Threaded Web Server

Let's create a new project:

```sh
cd ~/projects
rock new hello_server
cd hello_server
```

## Listening for TCP Connections

HTTP runs on top of TCP. Rock's `std::io::net` module provides `SocketAddrV4`, `TcpListener`, and `TcpStream`. Both `TcpListener` and `TcpStream` implement `Drop` (closing sockets automatically), and `TcpStream` implements `Read` and `Write`.

Let's start by binding a listener on `127.0.0.1:7878`, accepting incoming connections in a `loop`, reading the HTTP request line, and sending back a valid HTTP/1.1 response:

```rock
> std::io::Read
> std::io::Write
> std::io::net::SocketAddrV4
> std::io::net::TcpListener
> std::io::net::TcpStream

format_response: &Str -> &Str -> String
format_response = status, body ->
    %format "HTTP/1.1 ", status, "\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ", body.len!, "\r\nConnection: close\r\n\r\n", body

route_request: &Str -> String
route_request = request_line ->
    if request_line.starts_with "GET / HTTP/1.1"
        format_response "200 OK", "Hello from Rock!\n"
    else if request_line.starts_with "GET /health HTTP/1.1"
        format_response "200 OK", "ok\n"
    else
        format_response "404 Not Found", "404: route not found\n"

handle_connection: TcpStream -> ()
handle_connection = mut stream !->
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
                    response = route_request first_line.as_str!
                    stream.write_str response.as_str!
                None =>
                    bad = format_response "400 Bad Request", "invalid UTF-8\n"
                    stream.write_str bad.as_str!
        Err err => %println "read error: ", err

main = !->
    addr = SocketAddrV4::localhost 7878
    listener = match TcpListener::bind addr
        Ok bound => bound
        Err err =>
            %println "Failed to bind 127.0.0.1:7878: ", err
            return

    "Listening on http://127.0.0.1:7878".println!

    loop
        match listener.accept!
            Ok stream => handle_connection stream
            Err err => %println "accept error: ", err
```

Look how clean ownership is here:

- `listener.accept!` hands over an owned `TcpStream`.
- `handle_connection` takes `stream` by value (`mut stream`), reads the request, writes the HTTP response, and when `handle_connection` returns, `stream` goes out of scope and `Drop` closes the TCP socket automatically!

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
