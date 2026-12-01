//! JSON-RPC 2.0 IPC Layer for Romduol IDE
//!
//! Provides a length-prefixed stdio transport for communication between
//! the VS Code Electron main process (TypeScript) and the Rust sidecar.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;
use chrono::{DateTime, Utc};

use async_trait::async_trait;
use bytes::{Buf, BufMut, BytesMut};
use futures::{future::BoxFuture, sink::SinkExt, stream::Stream, StreamExt};
use romduol_types::{JsonRpcError, RomduolError};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio_util::codec::{Decoder, Encoder, Framed};
use tracing;

// Re-export core types for convenience
pub use romduol_types::{
    AgentSessionId,
    ChatMessage,
    JsonRpcError as TypesJsonRpcError,
    JsonRpcId,
    JsonRpcRequest,
    JsonRpcResponse,
    MessageRole,
    ToolCall,
    ToolResult,
    LLMModel,
    McpServerConfig,
    ProviderKind,
    SessionState,
    SkillManifest,
};

/// JSON-RPC 2.0 error codes as an enum for type-safe usage
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
#[non_exhaustive]
pub enum JsonRpcErrorCode {
    // Standard JSON-RPC 2.0 errors
    ParseError = -32700,
    InvalidRequest = -32600,
    MethodNotFound = -32601,
    InvalidParams = -32602,
    InternalError = -32603,
    // Server-defined errors (reserved range -32000 to -32099)
    ServerError = -32000,
    IpcError = -32001,
    StoreError = -32002,
    ProviderError = -32003,
    TimeoutError = -32004,
}

impl JsonRpcErrorCode {
    /// Get the integer code value
    pub fn code(self) -> i32 {
        self as i32
    }
}

impl From<JsonRpcErrorCode> for i32 {
    fn from(code: JsonRpcErrorCode) -> Self {
        code.code()
    }
}

impl std::fmt::Display for JsonRpcErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code())
    }
}

// ─── JSON-RPC 2.0 Constants ────────────────────────────────────────────────────

/// Standard JSON-RPC 2.0 error codes (as module constants for backward compatibility)
pub mod jsonrpc {
    pub const PARSE_ERROR: i32 = -32700;
    pub const INVALID_REQUEST: i32 = -32600;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const INTERNAL_ERROR: i32 = -32603;

    // Custom error codes (server-defined)
    pub const SERVER_ERROR_BASE: i32 = -32000;
    pub const SERVER_ERROR_END: i32 = -32099;
    pub const IPC_ERROR: i32 = -32001;
    pub const STORE_ERROR: i32 = -32002;
    pub const PROVIDER_ERROR: i32 = -32003;
    pub const TIMEOUT_ERROR: i32 = -32004;
}

// ─── Method Names as Constants ──────────────────────────────────────────────────

/// All supported IPC method names, matching the TypeScript client
pub mod method {
    // Lifecycle
    pub const INITIALIZE: &str = "initialize";
    pub const SHUTDOWN: &str = "shutdown";
    pub const HEALTH_CHECK: &str = "healthCheck";

    // Session management
    pub const SESSION_CREATE: &str = "session/create";
    pub const SESSION_LIST: &str = "session/list";
    pub const SESSION_GET: &str = "session/get";
    pub const SESSION_DELETE: &str = "session/delete";
    pub const SESSION_FORK: &str = "session/fork";
    pub const SESSION_SWITCH_BRANCH: &str = "session/switchBranch";
    pub const SESSION_ATTACH_FILE: &str = "session/attachFile";
    pub const SESSION_ADD_MEMORY: &str = "session/addMemory";

    // Messaging
    pub const MESSAGE_SEND: &str = "message/send";

    // Tools
    pub const TOOL_EXECUTE: &str = "tool/execute";

    // MCP
    pub const MCP_CONNECT: &str = "mcp/connect";
    pub const MCP_DISCONNECT: &str = "mcp/disconnect";
    pub const MCP_LIST_TOOLS: &str = "mcp/listTools";
    pub const MCP_CALL: &str = "mcp/call";

    // Skills
    pub const SKILL_DISCOVER: &str = "skill/discover";
    pub const SKILL_INVOKE: &str = "skill/invoke";

    // Providers
    pub const PROVIDER_LIST: &str = "provider/list";
    pub const MODEL_LIST: &str = "model/list";

    // System
    pub const SYSTEM_HEALTH: &str = "system/health";

    // Web Project Detection
    pub const WEB_PROJECT_DETECT: &str = "web/detect";
    pub const WEB_PROJECT_LIST: &str = "web/list";
    pub const WEB_PROJECT_OPEN_PREVIEW: &str = "web/openPreview";
    pub const WEB_PROJECT_CLOSE_PREVIEW: &str = "web/closePreview";
    pub const WEB_VIEWER_NAVIGATE: &str = "webview/navigate";
    pub const WEB_VIEWER_RELOAD: &str = "webview/reload";
    pub const WEB_VIEWER_EVENT: &str = "webview/event";
    pub const WEB_VIEWER_NOTIFICATION: &str = "webview/notification";
    pub const WEB_DEV_SERVER_START: &str = "webdev/start";
    pub const WEB_DEV_SERVER_STOP: &str = "webdev/stop";
    pub const WEB_DEV_SERVER_STATUS: &str = "webdev/status";

    // Update management
    pub const UPDATE_CHECK: &str = "update/check";
    pub const UPDATE_STATUS: &str = "update/status";
    pub const UPDATE_APPLY: &str = "update/apply";
    pub const UPDATE_ROLLBACK: &str = "update/rollback";
    pub const UPDATE_CONFIG_GET: &str = "update/config/get";
    pub const UPDATE_CONFIG_SET: &str = "update/config/set";
    pub const UPDATE_NOTIFICATION: &str = "update/notification";
}

// ─── Request/Response Types ────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitializeParams {
    pub client_name: String,
    pub client_version: String,
    pub capabilities: ClientCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientCapabilities {
    pub streaming: bool,
    pub notifications: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitializeResult {
    pub server_name: String,
    pub server_version: String,
    pub capabilities: ServerCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerCapabilities {
    pub streaming: bool,
    pub notifications: bool,
    pub methods: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckResult {
    pub status: String,
    pub uptime_ms: u64,
    pub version: String,
    pub pid: u32,
}

// ─── Update Management Types ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateNotification {
    pub update_available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub channel: String,
    pub release_notes: Option<String>,
    pub download_url: Option<String>,
    pub assets: Vec<UpdateAsset>,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub content_type: String,
    pub signature_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub status: String,
    pub current_version: String,
    pub target_version: Option<String>,
    pub channel: String,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateConfig {
    pub check_interval_hours: u32,
    pub check_on_startup: bool,
    pub notify_only_on_new: bool,
    pub auto_download: bool,
    pub auto_apply: bool,
    pub channel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckParams {
    pub channel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateConfigParams {
    pub check_interval_hours: Option<u32>,
    pub check_on_startup: Option<bool>,
    pub notify_only_on_new: Option<bool>,
    pub auto_download: Option<bool>,
    pub auto_apply: Option<bool>,
    pub channel: Option<String>,
}

// ─── Web Project Detection Types ──────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDetectParams {
    pub workspace_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDetectResult {
    pub projects: Vec<WebProjectInfo>,
    pub complete: bool,
    pub errors: Vec<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebProjectInfo {
    pub id: String,
    pub root_path: String,
    pub framework: Option<String>,
    pub package_manager: Option<String>,
    pub scripts: std::collections::HashMap<String, String>,
    pub dev_server_port: Option<u16>,
    pub dev_server_url: Option<String>,
    pub confidence: f32,
    pub detection_files: Vec<String>,
    pub detected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebListProjectsParams {
    pub workspace_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebOpenPreviewParams {
    pub project_id: String,
    pub workspace_path: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebOpenPreviewResult {
    pub panel_id: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebClosePreviewParams {
    pub panel_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebViewerNavigateParams {
    pub panel_id: String,
    pub url: String,
}

/// Web viewer event type
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum WebViewerEvent {
    Load,
    Ready,
    Error,
    Close,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebViewerEventParams {
    pub panel_id: String,
    pub event: crate::WebViewerEvent,
}

/// Web viewer notification from the panel
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebViewerNotification {
    pub panel_id: String,
    pub event: String,
    pub data: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDevServerStartParams {
    pub project_id: String,
    pub workspace_path: String,
    pub command: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDevServerStatusParams {
    pub project_id: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDevServerInfo {
    pub pid: Option<u32>,
    pub command: String,
    pub cwd: String,
    pub port: u16,
    pub started_at: DateTime<Utc>,
    pub status: String,
}

// ─── Streaming Support ──────────────────────────────────────────────────────────

/// A streaming response chunk for long-running operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamChunk {
    pub id: String,
    pub sequence: u32,
    pub data: serde_json::Value,
    pub is_final: bool,
}

impl StreamChunk {
    /// Convert to JSON value without extra allocation
    /// This is a small optimization - in the future we could serialize directly to BytesMut
    pub fn to_json_value(&self) -> Result<serde_json::Value, serde_json::Error> {
        serde_json::to_value(self)
    }
}

/// Stream handler for server-side streaming responses
pub type StreamHandler = Box<
    dyn Fn(JsonRpcRequest) -> Pin<Box<dyn Stream<Item = Result<StreamChunk, RomduolError>> + Send>>
        + Send
        + Sync,
>;

/// Trait for implementing IPC handlers in the sidecar
#[async_trait]
pub trait MethodHandler: Send + Sync {
    /// Handle a regular request/response
    async fn handle(&self, request: JsonRpcRequest) -> Result<JsonRpcResponse, RomduolError>;

    /// Handle a streaming request (optional)
    async fn handle_stream(
        &self,
        _request: JsonRpcRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk, RomduolError>> + Send>>, RomduolError>
    {
        Err(RomduolError::Ipc(romduol_types::IpcError {
            kind: romduol_types::IpcErrorKind::InternalError,
            source: Some(Box::new(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "Streaming not supported for this method",
            ))),
        }))
    }
}

// ─── Transport ──────────────────────────────────────────────────────────────────

const PREFIX_SIZE: usize = 4;
const MAX_FRAME_SIZE: usize = 16 * 1024 * 1024; // 16MB max frame

/// JSON-RPC 2.0 framed transport using length-prefixed encoding
///
/// Wire format: [u32 big-endian length][JSON bytes]
pub struct StdioTransport<R, W> {
    reader: Framed<BufReader<R>, LengthDelimitedCodec>,
    writer: Framed<W, LengthDelimitedCodec>,
}

impl<R, W> StdioTransport<R, W>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    pub fn new(reader: R, writer: W) -> Self {
        // Use larger buffer capacity (64KB) to reduce syscalls for large frames
        // LengthDelimitedCodec handles framing, so BufReader is just for read efficiency
        Self {
            reader: Framed::new(BufReader::with_capacity(65536, reader), LengthDelimitedCodec::new()),
            writer: Framed::new(writer, LengthDelimitedCodec::new()),
        }
    }

    /// Create a transport using stdin/stdout with optimized buffering
    pub fn stdio() -> StdioTransport<tokio::io::Stdin, tokio::io::Stdout> {
        Self::new(tokio::io::stdin(), tokio::io::stdout())
    }

    /// Send a JSON-RPC message
    pub async fn send(&mut self, message: &JsonRpcMessage) -> Result<(), RomduolError> {
        self.writer.send(message.clone()).await?;
        Ok(())
    }

    /// Receive the next JSON-RPC message
    pub async fn receive(&mut self) -> Result<Option<JsonRpcMessage>, RomduolError> {
        match self.reader.next().await {
            Some(Ok(msg)) => Ok(Some(msg)),
            Some(Err(e)) => Err(e),
            None => Ok(None),
        }
    }

    /// Close the transport
    pub async fn close(&mut self) -> Result<(), RomduolError> {
        self.writer.close().await?;
        Ok(())
    }
}

/// Codec for length-delimited JSON frames
struct LengthDelimitedCodec {
    /// Reusable buffer for encoding to avoid repeated allocations
    encode_buf: BytesMut,
}

impl LengthDelimitedCodec {
    fn new() -> Self {
        Self {
            // Start with 4KB, will grow as needed
            encode_buf: BytesMut::with_capacity(4096),
        }
    }
}

impl Decoder for LengthDelimitedCodec {
    type Item = JsonRpcMessage;
    type Error = RomduolError;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Self::Item>, Self::Error> {
        if src.len() < PREFIX_SIZE {
            return Ok(None);
        }

        let len = (&src[..PREFIX_SIZE]).get_u32() as usize;
        if len > MAX_FRAME_SIZE {
            return Err(RomduolError::Ipc(romduol_types::IpcError {
                kind: romduol_types::IpcErrorKind::InvalidParams,
                source: Some(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Frame size {} exceeds maximum {}", len, MAX_FRAME_SIZE),
                ))),
            }));
        }

        if src.len() < PREFIX_SIZE + len {
            return Ok(None);
        }

        src.advance(PREFIX_SIZE);
        let frame = src.split_to(len);

        // Shrink buffer if it grew significantly larger than needed
        // This prevents holding onto peak memory after processing large frames
        if src.capacity() > 65536 && src.len() < src.capacity() / 4 {
            // In bytes 1.x, we can't call shrink_to_fit on &mut BytesMut directly
            // Create a new BytesMut with the current content
            let new_buf = BytesMut::from(&*src);
            *src = new_buf;
        }

        let msg: JsonRpcMessage = serde_json::from_slice(&frame)?;
        Ok(Some(msg))
    }
}

impl Encoder<JsonRpcMessage> for LengthDelimitedCodec {
    type Error = RomduolError;

    fn encode(&mut self, item: JsonRpcMessage, dst: &mut BytesMut) -> Result<(), Self::Error> {
        // Reuse the encode buffer to avoid repeated allocations
        self.encode_buf.clear();

        // Serialize directly into our reusable buffer using a Writer adapter
        struct BytesMutWriter<'a>(&'a mut BytesMut);
        impl std::io::Write for BytesMutWriter<'_> {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }

        serde_json::to_writer(BytesMutWriter(&mut self.encode_buf), &item)?;

        let json_len = self.encode_buf.len();
        if json_len > MAX_FRAME_SIZE {
            return Err(RomduolError::Ipc(romduol_types::IpcError {
                kind: romduol_types::IpcErrorKind::InvalidParams,
                source: Some(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Frame size {} exceeds maximum {}", json_len, MAX_FRAME_SIZE),
                ))),
            }));
        }

        dst.reserve(PREFIX_SIZE + json_len);
        dst.put_u32(json_len as u32);
        dst.extend_from_slice(&self.encode_buf);
        Ok(())
    }
}

/// JSON-RPC message enum for transport
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcMessage {
    Request(JsonRpcRequest),
    Response(JsonRpcResponse),
    Notification(JsonRpcNotification),
}

/// JSON-RPC notification (no id)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcNotification {
    pub method: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

// ─── Method Registry ────────────────────────────────────────────────────────────

type HandlerFn = dyn Fn(JsonRpcRequest) -> BoxFuture<'static, Result<JsonRpcResponse, RomduolError>>
    + Send
    + Sync;

type StreamHandlerFn = dyn Fn(JsonRpcRequest) -> Pin<Box<dyn Stream<Item = Result<StreamChunk, RomduolError>> + Send>>
    + Send
    + Sync;

/// Method entry combining sync and stream handlers
enum MethodEntry {
    Sync(Option<Box<HandlerFn>>),
    Stream(Option<Box<StreamHandlerFn>>),
    Both(Option<Box<HandlerFn>>, Option<Box<StreamHandlerFn>>),
}

/// Maximum number of methods that can be registered
/// Prevents unbounded growth from dynamic method registration
const MAX_REGISTERED_METHODS: usize = 100;

pub struct MethodRegistry {
    // Use &'static str keys since method names are constants from the `method` module
    handlers: Arc<parking_lot::RwLock<HashMap<&'static str, MethodEntry>>>,
}

impl Default for MethodRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl MethodRegistry {
    pub fn new() -> Self {
        Self {
            handlers: Arc::new(parking_lot::RwLock::new(HashMap::with_capacity(MAX_REGISTERED_METHODS))),
        }
    }

    /// Register a regular request/response handler
    pub async fn register<F>(&self, method: &'static str, handler: F)
    where
        F: Fn(JsonRpcRequest) -> BoxFuture<'static, Result<JsonRpcResponse, RomduolError>> + Send + Sync + 'static,
    {
        let mut handlers = self.handlers.write();
        match handlers.get_mut(method) {
            Some(MethodEntry::Sync(_)) => {
                // Replace existing sync handler
                handlers.insert(method, MethodEntry::Sync(Some(Box::new(handler))));
            }
            Some(MethodEntry::Stream(stream)) => {
                // Combine with existing stream handler
                let stream = stream.take();
                handlers.insert(method, MethodEntry::Both(Some(Box::new(handler)), stream));
            }
            Some(MethodEntry::Both(_, stream)) => {
                // Replace sync handler, keep stream
                let stream = stream.take();
                handlers.insert(method, MethodEntry::Both(Some(Box::new(handler)), stream));
            }
            None => {
                // Check capacity before inserting new method
                if handlers.len() >= MAX_REGISTERED_METHODS {
                    return; // Silently ignore - could also return error
                }
                handlers.insert(method, MethodEntry::Sync(Some(Box::new(handler))));
            }
        }
    }

    /// Register a streaming handler
    pub async fn register_stream<F>(&self, method: &'static str, handler: F)
    where
        F: Fn(JsonRpcRequest) -> Pin<Box<dyn Stream<Item = Result<StreamChunk, RomduolError>> + Send>> + Send + Sync + 'static,
    {
        let mut handlers = self.handlers.write();
        match handlers.get_mut(method) {
            Some(MethodEntry::Sync(sync)) => {
                // Combine with existing sync handler
                let sync = sync.take();
                handlers.insert(method, MethodEntry::Both(sync, Some(Box::new(handler))));
            }
            Some(MethodEntry::Stream(_)) => {
                // Replace existing stream handler
                handlers.insert(method, MethodEntry::Stream(Some(Box::new(handler))));
            }
            Some(MethodEntry::Both(sync, _)) => {
                // Replace stream handler, keep sync
                let sync = sync.take();
                handlers.insert(method, MethodEntry::Both(sync, Some(Box::new(handler))));
            }
            None => {
                // Check capacity before inserting new method
                if handlers.len() >= MAX_REGISTERED_METHODS {
                    return; // Silently ignore - could also return error
                }
                handlers.insert(method, MethodEntry::Stream(Some(Box::new(handler))));
            }
        }
    }

    /// Dispatch a request to the appropriate handler
    pub async fn dispatch(&self, req: JsonRpcRequest) -> Result<JsonRpcResponse, RomduolError> {
        let handlers = self.handlers.read();
        match handlers.get(req.method.as_str()) {
            Some(MethodEntry::Sync(Some(fn_))) | Some(MethodEntry::Both(Some(fn_), _)) => fn_(req).await,
            Some(MethodEntry::Sync(None)) => Ok(JsonRpcResponse {
                id: req.id,
                result: None,
                error: Some(JsonRpcError::new(
                    jsonrpc::INTERNAL_ERROR,
                    "Sync handler missing".to_string(),
                    None,
                )),
            }),
            Some(MethodEntry::Stream(Some(_))) => Ok(JsonRpcResponse {
                id: req.id,
                result: None,
                error: Some(JsonRpcError::new(
                    jsonrpc::METHOD_NOT_FOUND,
                    format!("Method not found (stream-only): {}", req.method),
                    None,
                )),
            }),
            Some(MethodEntry::Stream(None)) => Ok(JsonRpcResponse {
                id: req.id,
                result: None,
                error: Some(JsonRpcError::new(
                    jsonrpc::INTERNAL_ERROR,
                    "Stream handler missing".to_string(),
                    None,
                )),
            }),
            Some(MethodEntry::Both(None, Some(_))) => Ok(JsonRpcResponse {
                id: req.id,
                result: None,
                error: Some(JsonRpcError::new(
                    jsonrpc::INTERNAL_ERROR,
                    format!("Sync handler missing for method: {}", req.method),
                    None,
                )),
            }),
            Some(MethodEntry::Both(None, None)) => Ok(JsonRpcResponse {
                id: req.id,
                result: None,
                error: Some(JsonRpcError::new(
                    jsonrpc::INTERNAL_ERROR,
                    "Both handlers missing".to_string(),
                    None,
                )),
            }),
            None => Ok(JsonRpcResponse {
                id: req.id,
                result: None,
                error: Some(JsonRpcError::new(
                    jsonrpc::METHOD_NOT_FOUND,
                    format!("Method not found: {}", req.method),
                    None,
                )),
            }),
        }
    }

    /// Check if a method supports streaming
    pub fn has_stream_handler(&self, method: &str) -> bool {
        let handlers = self.handlers.read();
        matches!(
            handlers.get(method),
            Some(MethodEntry::Stream(Some(_))) | Some(MethodEntry::Both(_, Some(_)))
        )
    }

    /// Get a stream handler
    pub fn get_stream_handler(
        &self,
        method: &str,
    ) -> Option<Box<dyn Fn(JsonRpcRequest) -> Pin<Box<dyn Stream<Item = Result<StreamChunk, RomduolError>> + Send>> + Send + Sync>> {
        let handlers = self.handlers.read();
        match handlers.get(method) {
            Some(MethodEntry::Stream(Some(stream))) => Some((*stream).clone()),
            Some(MethodEntry::Both(_, Some(stream))) => Some((*stream).clone()),
            _ => None,
        }
    }
}

// ─── Main Event Loop ────────────────────────────────────────────────────────────

/// Run the main IPC event loop
pub async fn run_loop<R, W>(
    transport: &mut StdioTransport<R, W>,
    registry: &MethodRegistry,
) -> Result<(), RomduolError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    loop {
        tokio::select! {
            biased;
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("Received shutdown signal");
                break;
            }
            result = transport.receive() => {
                match result {
                    Ok(Some(msg)) => {
                        match msg {
                            JsonRpcMessage::Request(req) => {
                                // Check for streaming handler first
                                if registry.has_stream_handler(&req.method) {
                                    if let Some(stream_handler) = registry.get_stream_handler(&req.method) {
                                        // Clone req since we need it for both stream and potentially dispatch
                                        let req_id = req.id;
                                        let req_for_stream = req;
                                        let mut stream = stream_handler(req_for_stream);
                                        let mut _sequence = 0u32;
                                        while let Some(chunk_result) = stream.next().await {
                                            match chunk_result {
                                                Ok(chunk) => {
                                                    // Reuse response struct to avoid allocation per chunk
                                                    let mut response = JsonRpcResponse {
                                                        id: req_id,
                                                        result: None,
                                                        error: None,
                                                    };
                                                    response.result = Some(chunk.to_json_value()?);
                                                    if let Err(e) = transport.send(&JsonRpcMessage::Response(response)).await {
                                                        tracing::error!("Failed to send stream chunk: {}", e);
                                                        break;
                                                    }
                                                    _sequence += 1;
                                                }
                                                Err(e) => {
                                                    let response = JsonRpcResponse {
                                                        id: req_id,
                                                        result: None,
                                                        error: Some(e.as_json_rpc_error()),
                                                    };
                                                    let _ = transport.send(&JsonRpcMessage::Response(response)).await;
                                                    break;
                                                }
                                            }
                                        }
                                        continue;
                                    }
                                }

                                // Regular request/response - clone req to avoid move issues
                                let resp = registry.dispatch(req).await.unwrap_or_else(|e| {
                                    JsonRpcResponse {
                                        id: req.id,
                                        result: None,
                                        error: Some(e.as_json_rpc_error()),
                                    }
                                });
                                if let Err(e) = transport.send(&JsonRpcMessage::Response(resp)).await {
                                    tracing::error!("Failed to send response: {}", e);
                                    break;
                                }
                            }
                            JsonRpcMessage::Notification(notification) => {
                                // Notifications don't get responses
                                tracing::debug!("Received notification: {}", notification.method);
                                // Could dispatch to notification handlers here
                            }
                            JsonRpcMessage::Response(_) => {
                                // Responses from server (shouldn't happen in server mode)
                                tracing::warn!("Received unexpected response in server mode");
                            }
                        }
                    }
                    Ok(None) => {
                        tracing::info!("EOF on transport — shutting down");
                        break;
                    }
                    Err(e) => {
                        tracing::error!("Transport read error: {}", e);
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

// ─── IpcRunner for the Sidecar ──────────────────────────────────────────────────

/// Trait for implementing IPC handlers in the sidecar
#[async_trait]
pub trait IpcHandler: Send + Sync {
    async fn handle_request(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, JsonRpcError>;
    async fn handle_notification(&self, method: &str, params: &serde_json::Value);
}

/// Runner that sets up the IPC server with a handler
pub struct IpcRunner<H: IpcHandler> {
    handler: H,
    registry: MethodRegistry,
}

impl<H: IpcHandler> IpcRunner<H> {
    pub fn new(handler: H) -> Self {
        let registry = MethodRegistry::new();
        Self { handler, registry }
    }

    /// Register a custom method handler
    pub async fn register_method<F>(&mut self, method: &'static str, handler: F)
    where
        F: Fn(JsonRpcRequest) -> BoxFuture<'static, Result<JsonRpcResponse, RomduolError>> + Send + Sync + 'static,
    {
        self.registry.register(method, handler).await;
    }

    /// Register a streaming method handler
    pub async fn register_stream<F>(&mut self, method: &'static str, handler: F)
    where
        F: Fn(JsonRpcRequest) -> Pin<Box<dyn Stream<Item = Result<StreamChunk, RomduolError>> + Send>> + Send + Sync + 'static,
    {
        self.registry.register_stream(method, handler).await;
    }

    /// Run the IPC server
    pub async fn run(self) -> Result<(), RomduolError> {
        let mut transport = StdioTransport::stdio();
        let registry = self.registry;

        // Register built-in methods
        self.register_builtin_methods(&registry).await;

        // Wrap the handler to bridge the IpcHandler trait
        let handler = Arc::new(self.handler);
        let handler_clone = handler.clone();

        // Register request handler
        registry
            .register("__internal_dispatch", move |req| {
                let handler = handler_clone.clone();
                Box::pin(async move {
                    let result = handler.handle_request(&req.method, req.params).await;
                    match result {
                        Ok(value) => Ok(JsonRpcResponse {
                            id: req.id,
                            result: Some(value),
                            error: None,
                        }),
                        Err(err) => Ok(JsonRpcResponse {
                            id: req.id,
                            result: None,
                            error: Some(err),
                        }),
                    }
                })
            })
            .await;

        run_loop(&mut transport, &registry).await
    }

    async fn register_builtin_methods(&self, registry: &MethodRegistry) {
        // Initialize
        registry
            .register(method::INITIALIZE, |req| {
                Box::pin(async move {
                    let params: InitializeParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::to_value(InitializeResult {
                            server_name: "cam".to_string(),
                            server_version: env!("CARGO_PKG_VERSION").to_string(),
                            capabilities: ServerCapabilities {
                                streaming: true,
                                notifications: true,
                                methods: vec![
                                    method::INITIALIZE.to_string(),
                                    method::SHUTDOWN.to_string(),
                                    method::HEALTH_CHECK.to_string(),
                                    method::SESSION_CREATE.to_string(),
                                    method::SESSION_LIST.to_string(),
                                    method::SESSION_GET.to_string(),
                                    method::SESSION_DELETE.to_string(),
                                    method::SESSION_FORK.to_string(),
                                    method::SESSION_SWITCH_BRANCH.to_string(),
                                    method::SESSION_ATTACH_FILE.to_string(),
                                    method::SESSION_ADD_MEMORY.to_string(),
                                    method::MESSAGE_SEND.to_string(),
                                    method::TOOL_EXECUTE.to_string(),
                                    method::MCP_CONNECT.to_string(),
                                    method::MCP_DISCONNECT.to_string(),
                                    method::MCP_LIST_TOOLS.to_string(),
                                    method::MCP_CALL.to_string(),
                                    method::SKILL_DISCOVER.to_string(),
                                    method::SKILL_INVOKE.to_string(),
                                    method::PROVIDER_LIST.to_string(),
                                    method::MODEL_LIST.to_string(),
                                    method::SYSTEM_HEALTH.to_string(),
                                    // Web project detection methods
                                    method::WEB_PROJECT_DETECT.to_string(),
                                    method::WEB_PROJECT_LIST.to_string(),
                                    method::WEB_PROJECT_OPEN_PREVIEW.to_string(),
                                    method::WEB_PROJECT_CLOSE_PREVIEW.to_string(),
                                    method::WEB_VIEWER_NAVIGATE.to_string(),
                                    method::WEB_VIEWER_RELOAD.to_string(),
                                    method::WEB_VIEWER_EVENT.to_string(),
                                    method::WEB_VIEWER_NOTIFICATION.to_string(),
                                    method::WEB_DEV_SERVER_START.to_string(),
                                    method::WEB_DEV_SERVER_STOP.to_string(),
                                    method::WEB_DEV_SERVER_STATUS.to_string(),
                                ],
                            },
                        })?),
                        error: None,
                    })
                })
            })
            .await;

        // Shutdown
        registry
            .register(method::SHUTDOWN, |req| {
                Box::pin(async move {
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // Health Check
        registry
            .register(method::HEALTH_CHECK, |req| {
                Box::pin(async move {
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::to_value(HealthCheckResult {
                            status: "healthy".to_string(),
                            uptime_ms: 0, // TODO: track uptime
                            version: env!("CARGO_PKG_VERSION").to_string(),
                            pid: std::process::id(),
                        })?),
                        error: None,
                    })
                })
            })
            .await;

        // Web Project Detection - Detect web projects in workspace
        registry
            .register(method::WEB_PROJECT_DETECT, |req| {
                Box::pin(async move {
                    let params: WebDetectParams = serde_json::from_value(req.params)?;
                    // The actual implementation is in IpcHandlerImpl
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({
                            "projects": [],
                            "complete": true,
                            "errors": [],
                            "duration_ms": 0
                        })),
                        error: None,
                    })
                })
            })
            .await;

        // Web Project Detection - List detected web projects
        registry
            .register(method::WEB_PROJECT_LIST, |req| {
                Box::pin(async move {
                    let params: WebListProjectsParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({
                            "projects": []
                        })),
                        error: None,
                    })
                })
            })
            .await;

        // Web Project Detection - Open preview for a web project
        registry
            .register(method::WEB_PROJECT_OPEN_PREVIEW, |req| {
                Box::pin(async move {
                    let params: WebOpenPreviewParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({
                            "panel_id": "",
                            "url": ""
                        })),
                        error: None,
                    })
                })
            })
            .await;

        // Web Project Detection - Close preview panel
        registry
            .register(method::WEB_PROJECT_CLOSE_PREVIEW, |req| {
                Box::pin(async move {
                    let params: WebClosePreviewParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // WebViewer - Navigate to URL
        registry
            .register(method::WEB_VIEWER_NAVIGATE, |req| {
                Box::pin(async move {
                    let params: WebViewerNavigateParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // WebViewer - Reload panel
        registry
            .register(method::WEB_VIEWER_RELOAD, |req| {
                Box::pin(async move {
                    let panel_id: String = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // WebViewer - Send event to panel
        registry
            .register(method::WEB_VIEWER_EVENT, |req| {
                Box::pin(async move {
                    let params: WebViewerEventParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // WebViewer - Notification from panel
        registry
            .register(method::WEB_VIEWER_NOTIFICATION, |req| {
                Box::pin(async move {
                    let params: WebViewerNotification = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // Dev Server - Start dev server
        registry
            .register(method::WEB_DEV_SERVER_START, |req| {
                Box::pin(async move {
                    let params: WebDevServerStartParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // Dev Server - Stop dev server
        registry
            .register(method::WEB_DEV_SERVER_STOP, |req| {
                Box::pin(async move {
                    let project_id: String = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // Dev Server - Get dev server status
        registry
            .register(method::WEB_DEV_SERVER_STATUS, |req| {
                Box::pin(async move {
                    let params: WebDevServerStatusParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "status": "unknown" })),
                        error: None,
                    })
                })
            })
            .await;

        // Update management - Check for updates
        registry
            .register(method::UPDATE_CHECK, |req| {
                Box::pin(async move {
                    let _params: UpdateCheckParams = serde_json::from_value(req.params)?;
                    // The actual implementation is in IpcHandlerImpl
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({
                            "update_available": false,
                            "current_version": env!("CARGO_PKG_VERSION"),
                            "latest_version": Option::<String>::None,
                            "channel": "stable",
                            "release_notes": Option::<String>::None,
                            "download_url": Option::<String>::None,
                            "assets": [],
                            "checked_at": Utc::now()
                        })),
                        error: None,
                    })
                })
            })
            .await;

        // Update management - Get update status
        registry
            .register(method::UPDATE_STATUS, |req| {
                Box::pin(async move {
                    let _params: serde_json::Value = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({
                            "status": "idle",
                            "current_version": env!("CARGO_PKG_VERSION"),
                            "target_version": Option::<String>::None,
                            "channel": "stable",
                            "bytes_downloaded": 0,
                            "total_bytes": 0,
                            "error": Option::<String>::None,
                            "started_at": Option::<DateTime<Utc>>::None,
                            "completed_at": Option::<DateTime<Utc>>::None,
                        })),
                        error: None,
                    })
                })
            })
            .await;

        // Update management - Apply update
        registry
            .register(method::UPDATE_APPLY, |req| {
                Box::pin(async move {
                    let _params: serde_json::Value = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // Update management - Rollback update
        registry
            .register(method::UPDATE_ROLLBACK, |req| {
                Box::pin(async move {
                    let _params: serde_json::Value = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;

        // Update management - Get config
        registry
            .register(method::UPDATE_CONFIG_GET, |req| {
                Box::pin(async move {
                    let _params: serde_json::Value = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({
                            "check_interval_hours": 24,
                            "check_on_startup": true,
                            "notify_only_on_new": true,
                            "auto_download": false,
                            "auto_apply": false,
                            "channel": "stable"
                        })),
                        error: None,
                    })
                })
            })
            .await;

        // Update management - Set config
        registry
            .register(method::UPDATE_CONFIG_SET, |req| {
                Box::pin(async move {
                    let _params: UpdateConfigParams = serde_json::from_value(req.params)?;
                    Ok(JsonRpcResponse {
                        id: req.id,
                        result: Some(serde_json::json!({ "success": true })),
                        error: None,
                    })
                })
            })
            .await;
    }
}

// ─── Error Types ────────────────────────────────────────────────────────────────

/// Helper to create an IPC error with the given kind and message
fn ipc_error(kind: romduol_types::IpcErrorKind, message: impl Into<String>) -> RomduolError {
    let msg: String = message.into();
    RomduolError::Ipc(romduol_types::IpcError {
        kind,
        source: Some(Box::new(std::io::Error::new(
            std::io::ErrorKind::Other,
            msg,
        ))),
    })
}

/// Helper to create an IPC error with an underlying error source
fn ipc_error_with_source(
    kind: romduol_types::IpcErrorKind,
    source: Box<dyn std::error::Error + Send + Sync>,
) -> RomduolError {
    RomduolError::Ipc(romduol_types::IpcError {
        kind,
        source: Some(source),
    })
}

// ─── Helper Macros ──────────────────────────────────────────────────────────────

#[macro_export]
macro_rules! jsonrpc_response {
    ($id:expr, $result:expr) => {
        JsonRpcResponse {
            id: $id,
            result: Some($result),
            error: None,
        }
    };
}

#[macro_export]
macro_rules! jsonrpc_error_response {
    ($id:expr, $code:expr, $message:expr) => {
        JsonRpcResponse {
            id: $id,
            result: None,
            error: Some(JsonRpcError::new($code, $message, None)),
        }
    };
}