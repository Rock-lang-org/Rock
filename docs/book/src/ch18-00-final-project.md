# Final Project: Building a Multithreaded Web Server

It's been a long journey, and we've reached our final project! To tie together everything we've learned — ownership, structs, enums, error handling, collections, I/O, networking, smart pointers, and concurrency — we will build a **multithreaded HTTP/1.1 web server from scratch** using only Rock's standard library (`std::io::net` and `std::concurrency`).

Our plan:

1. **Build a single-threaded HTTP server** on raw TCP sockets (`TcpListener` and `TcpStream`), parsing request lines and routing responses.
2. **Upgrade it to a multithreaded server** that handles incoming connections concurrently and tracks total requests safely with `Arc (Mutex U64)`.
3. **Going Further (`rock_http` exercise)**: see how you can swap the hand-rolled HTTP parsing for the `rock_http` package dependency.
