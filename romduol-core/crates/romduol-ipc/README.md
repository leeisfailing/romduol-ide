# romduol-ipc

JSON-RPC 2.0 over a length-prefixed stdio transport.

## Protocol

Each message on the wire is framed as:

```
[4-byte big-endian length][JSON bytes]
```

Both directions use the same framing.

## JSON-RPC contract

Requests carry `{ id, method, params }`. Responses carry `{ id, result?, error? }`.

Standard error codes:
- `-32700` — Parse error
- `-32600` — Invalid Request
- `-32601` — Method not found
- `-32000..-32099` — Server error (implementation-defined)

## Usage

```rust
use romduol_ipc::{MethodRegistry, StdioTransport, run_loop};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let registry = MethodRegistry::new();
    registry.register("ping", Box::new(|req| {
        Box::pin(async move {
            Ok(jsonrpc_response!(req.id, json!({"pong": true})))
        })
    })).await;

    let mut transport = StdioTransport::new();
    run_loop(&mut transport, &registry).await?;
    Ok(())
}
```

## Architecture

- `IpcTransport` — trait for pluggable transports (stdio, TCP, etc.)
- `StdioTransport` — length-prefixed stdio implementation
- `MethodRegistry` — maps method names to async handlers
- `run_loop` — drives the event loop, exits on EOF or signal
