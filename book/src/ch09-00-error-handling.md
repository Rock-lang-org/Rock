# Error Handling

Errors are a fact of life in real software: a file might not exist, user input might not be a number, or a network connection might time out. Many languages hide failures behind exceptions that unwind the call stack invisibly. Rock takes a more explicit approach: **recoverable errors are ordinary values** represented by the `Result T, E` enum.

Because failure is right there in the return type, the compiler ensures you never forget to handle an error path — and Rock's `?` operator keeps error propagation concise and readable.
