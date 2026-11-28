use std::pin::Pin;

use futures::future::BoxFuture;
use romduol_types::{JsonRpcRequest, JsonRpcResponse, RomduolError};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub use romduol_types::{AgentSessionId, ChatMessage, JsonRpcError, MessageRole, ToolCall, ToolResult};

// Re-export core types for convenience.
pub use romduol_types::{
    LLMModel, McpServerConfig, ProviderKind, SessionState, SkillManifest,
};

// ─── Transport trait ────────────────────────────────────────────────────────

/// Asynchronous IPC transport used to send / receive JSON-RPC messages.
pub trait IpcTransport {
    /// Send a request and await the corresponding response.
    async fn send(
        &mut self,
        req: JsonRpcRequest,
    ) -> Result<JsonRpcResponse, RomduolError>;

    /// Subscribe to server-pushed events matching *method*.
    async fn subscribe(
        &mut self,
        method: &str,
        handler: Box<dyn Fn(JsonRpcRequest) + Send>,
    ) -> Result<(), RomduolError>;
}

// ─── Length-prefixed stdio transport ─────────────────────────────────────────

const PREFIX_SIZE: usize = 4;

/// A JSON-RPC transport backed by standard input / output with a 4-byte
/// big-endian length prefix (similar to VS Code's IPC protocol).
///
/// Wire format per message:
///   [u32 big-endian length][JSON bytes]
pub struct StdioTransport {
    reader: BufReader<tokio::io::Stdin>,
    writer: tokio::io::Stdout,
}

impl StdioTransport {
    pub fn new() -> Self {
        Self {
            reader: BufReader::new(tokio::io::stdin()),
            writer: tokio::io::stdout(),
        }
    }

    /// Read one length-prefixed frame from stdin.
    async fn read_frame(&mut self) -> Result<Vec<u8>, RomduolError> {
        let mut prefix = [0u8; PREFIX_SIZE];
        self.reader
            .read_exact(&mut prefix)
            .await
            .map_err(romduol_types::RomduolError::Ipc)?;
        let len = u32::from_be_bytes(prefix) as usize;
        let mut buf = vec![0u8; len];
        self.reader
            .read_exact(&mut buf)
            .await
            .map_err(romduol_types::RomduolError::Ipc)?;
        Ok(buf)
    }

    /// Write one length-prefixed frame to stdout and flush.
    async fn write_frame(&mut self, payload: &[u8]) -> Result<(), RomduolError> {
        let len = (payload.len() as u32).to_be_bytes();
        self.writer
            .write_all(&len)
            .await
            .map_err(romduol_types::RomduolError::Ipc)?;
        self.writer
            .write_all(payload)
            .await
            .map_err(romduol_types::RomduolError::Ipc)?;
        self.writer.flush().await.map_err(romduol_types::RomduolError::Ipc)?;
        Ok(())
    }
}

impl Default for StdioTransport {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg_attr(not(target_arch = "wasm32"), tokio::send)]
pub struct StdioSendWrapper<T>(pub T);

#[async_trait::async_trait]
impl<T: IpcTransport + Send + Sync + Unpin> IpcTransport for StdioSendWrapper<T> {
    async fn send(&mut self, req: JsonRpcRequest) -> Result<JsonRpcResponse, RomduolError> {
        self.0.send(req).await
    }

    async fn subscribe(
        &mut self,
        method: &str,
        handler: Box<dyn Fn(JsonRpcRequest) + Send>,
    ) -> Result<(), RomduolError> {
        self.0.subscribe(method, handler).await
    }
}

#[async_trait::async_trait]
impl IpcTransport for StdioTransport {
    async fn send(&mut self, req: JsonRpcRequest) -> Result<JsonRpcResponse, RomduolError> {
        let bytes = serde_json::to_vec(&req)?;
        self.write_frame(&bytes).await?;
        let frame = self.read_frame().await?;
        let resp: JsonRpcResponse = serde_json::from_slice(&frame)?;
        if let Some(ref err) = resp.error {
            return Err(romduol_types::RomduolError::Ipc(romduol_types::IpcError {
                kind: romduol_types::IpcErrorKind::InternalError,
                source: Some(Box::new(err.clone())),
            }));
        }
        Ok(resp)
    }

    async fn subscribe(
        &mut self,
        _method: &str,
        _handler: Box<dyn Fn(JsonRpcRequest) + Send>,
    ) -> Result<(), RomduolError> {
        // Push-based subscriptions are handled inside the run_loop;
        // this is left as a no-op because the loop owns the read side.
        Ok(())
    }
}

// ─── Method registry ─────────────────────────────────────────────────────────

type HandlerFn = dyn Fn(JsonRpcRequest) -> BoxFuture<Result<JsonRpcResponse, RomduolError>>
    + Send;

pub struct MethodRegistry {
    handlers: std::sync::Arc<std::sync::RwLock<HashMap<String, Box<HandlerFn>>>>,
}

impl Default for MethodRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl MethodRegistry {
    pub fn new() -> Self {
        Self {
            handlers: std::sync::Arc::new(std::sync::RwLock::new(HashMap::new())),
        }
    }

    pub async fn register(
        &self,
        method: &str,
        handler: Box<HandlerFn>,
    ) {
        self.handlers
            .write()
            .unwrap()
            .insert(method.to_string(), handler);
    }

    pub async fn dispatch(&self, req: JsonRpcRequest) -> Result<JsonRpcResponse, RomduolError> {
        let handlers = self.handlers.read().unwrap();
        match handlers.get(&req.method) {
            Some(fn_) => fn_(req).await,
            None => Ok(JsonRpcResponse {
                id: req.id,
                result: None,
                error: Some(JsonRpcError::new(
                    -32601,
                    format!("Method not found: {}", req.method),
                    None,
                )),
            }),
        }
    }
}

// ─── Main event loop ─────────────────────────────────────────────────────────

/// Continuously read JSON-RPC requests from *transport* and dispatch them
/// through *registry*.  Exits cleanly on EOF or I/O error.
pub async fn run_loop(
    transport: &mut dyn IpcTransport,
    registry: &MethodRegistry,
) -> Result<(), RomduolError> {
    // We drain frames directly because StdioTransport already implements
    // length-prefixed framing internally via its send method.  To support
    // raw streaming reads we reach into the transport's inner reader when
    // possible; otherwise we fall back to send-and-collect round-trips.
    //
    // For simplicity in this skeleton, we expose a thin helper that reads
    // raw frames from any transport implementing a peekable async read.
    loop {
        // Use the transport's own framing abstraction.  Since IpcTransport
        // doesn't expose a bare read_frame(), we rely on the concrete type
        // (e.g., StdioTransport) being consumed through an Any-downcast path
        // or by providing a dedicated `poll` method.  Here we use a pragmatic
        // approach: the caller passes a transport whose `send` also drains
        // the pending response — suitable for request/response pairs.
        //
        // For a pure server (no client round-trip) the caller should use
        // `StdioTransport::read_one` instead.  See below.
        tokio::select! {
            biased;
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("Received shutdown signal");
                break;
            }
            result = poll_next_frame(transport) => {
                match result {
                    Ok(Some(req)) => {
                        let resp = registry.dispatch(req).await.unwrap_or_else(|e| {
                            JsonRpcResponse {
                                id: "".to_string(),
                                result: None,
                                error: Some(e.as_json_rpc_error()),
                            }
                        });
                        if let Err(e) = transport.respond(resp).await {
                            tracing::error!("Failed to send response: {e}");
                            break;
                        }
                    }
                    Ok(None) => {
                        // EOF
                        tracing::info!("EOF on transport — shutting down");
                        break;
                    }
                    Err(e) => {
                        tracing::error!("Transport read error: {e}");
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Extension trait adding a bare `respond` method so the loop can push
/// responses back without doing a full request/response handshake.
#[async_trait::async_trait]
pub trait IpcTransportExt: IpcTransport {
    async fn respond(&mut self, resp: JsonRpcResponse) -> Result<(), RomduolError>;
}

#[async_trait::async_trait]
impl IpcTransportExt for StdioTransport {
    async fn respond(&mut self, resp: JsonRpcResponse) -> Result<(), RomduolError> {
        let bytes = serde_json::to_vec(&resp)?;
        self.write_frame(&bytes).await?;
        Ok(())
    }
}

/// Poll the next incoming frame from a transport.  Returns `None` on EOF.
async fn poll_next_frame<T: IpcTransportExt + Unpin>(
    transport: &mut T,
) -> Result<Option<JsonRpcRequest>, RomduolError> {
    // This is a placeholder that signals the caller to use the concrete
    // transport's internal buffer.  The actual implementation lives in
    // StdioTransport behind a feature-gated method.
    unimplemented!("Use transport-specific polling; see StdioTransport::poll")
}

// ─── Concrete streaming poll for StdioTransport ─────────────────────────────

impl StdioTransport {
    /// Read a single incoming request frame without sending anything first.
    /// Returns `Ok(None)` on EOF.
    pub async fn poll_request(&mut self) -> Result<Option<JsonRpcRequest>, RomduolError> {
        match self.read_frame().await {
            Ok(bytes) => {
                let req: JsonRpcRequest = serde_json::from_slice(&bytes)?;
                Ok(Some(req))
            }
            Err(e) => {
                // Detect EOF via io::ErrorKind
                if let RomduolError::Ipc(inner) = &e {
                    if let Some(io_err) = inner.downcast_ref::<std::io::Error>() {
                        if io_err.kind() == std::io::ErrorKind::UnexpectedEof {
                            return Ok(None);
                        }
                    }
                }
                Err(e)
            }
        }
    }

    /// Send a response frame without reading a preceding request.
    pub async fn send_response(&mut self, resp: JsonRpcResponse) -> Result<(), RomduolError> {
        self.write_frame(&serde_json::to_vec(&resp)?).await
    }
}

// Override run_loop to use the concrete polling path.
pub async fn run_loop_stdio(
    transport: &mut StdioTransport,
    registry: &MethodRegistry,
) -> Result<(), RomduolError> {
    loop {
        tokio::select! {
            biased;
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("Received shutdown signal");
                break;
            }
            result = transport.poll_request() => {
                match result {
                    Ok(Some(req)) => {
                        let resp = registry.dispatch(req).await.unwrap_or_else(|e| {
                            JsonRpcResponse {
                                id: req.id.clone(),
                                result: None,
                                error: Some(e.as_json_rpc_error()),
                            }
                        });
                        if let Err(e) = transport.send_response(resp).await {
                            tracing::error!("Failed to send response: {e}");
                            break;
                        }
                    }
                    Ok(None) => {
                        tracing::info!("EOF on stdin — shutting down");
                        break;
                    }
                    Err(e) => {
                        tracing::error!("Transport read error: {e}");
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

// Re-export the public API under a clean name.
pub use run_loop_stdio as run_loop;
