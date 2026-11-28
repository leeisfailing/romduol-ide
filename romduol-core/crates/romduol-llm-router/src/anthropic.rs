//! Anthropic (Claude) provider implementation

use crate::{LlmRouter, ProviderFactory};
use async_trait::async_trait;
use futures::Stream;
use romduol_types::llm::*;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::Mutex;
use reqwest::Client;
use tracing::{debug, info};

pub struct AnthropicProvider {
    config: ProviderConfig,
    client: Client,
    api_key: String,
    base_url: String,
}

impl AnthropicProvider {
    pub fn new(config: ProviderConfig) -> Result<Self, LLMError> {
        let api_key = config.api_key.clone()
            .ok_or_else(|| LLMError::Auth("Anthropic API key not configured".into()))?;

        let base_url = config.base_url.clone()
            .unwrap_or_else(|| "https://api.anthropic.com".to_string());

        let client = Client::new();

        Ok(Self { config, client, api_key, base_url })
    }

    fn build_headers(&self) -> reqwest::header::HeaderMap {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("x-api-key", self.api_key.parse().unwrap());
        headers.insert("anthropic-version", "2023-06-01".parse().unwrap());
        headers.insert("content-type", "application/json".parse().unwrap());
        headers
    }
}

#[async_trait]
impl LLMProvider for AnthropicProvider {
    fn id(&self) -> &str {
        "anthropic"
    }

    fn name(&self) -> &str {
        "Anthropic (Claude)"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_streaming: true,
            supports_tools: true,
            supports_vision: true,
            supports_reasoning: true,
            supports_parallel_tools: true,
            max_context_tokens: 200000,
            max_output_tokens: 8192,
            supported_models: vec![
                "claude-3-5-sonnet-20241022".to_string(),
                "claude-3-5-haiku-20241022".to_string(),
                "claude-3-opus-20240229".to_string(),
            ],
            requires_api_key: true,
        }
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, LLMError> {
        let models = vec![
            ModelInfo {
                id: "claude-3-5-sonnet-20241022".to_string(),
                name: "Claude 3.5 Sonnet".to_string(),
                description: Some("Most capable model for complex tasks".to_string()),
                max_context_tokens: 200000,
                max_output_tokens: 8192,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: true,
                pricing: Some(ModelPricing {
                    input_per_million: 3.0,
                    output_per_million: 15.0,
                    cache_read_per_million: Some(0.3),
                    cache_write_per_million: Some(3.75),
                }),
                deprecated: false,
            },
            ModelInfo {
                id: "claude-3-5-haiku-20241022".to_string(),
                name: "Claude 3.5 Haiku".to_string(),
                description: Some("Fast and efficient model".to_string()),
                max_context_tokens: 200000,
                max_output_tokens: 8192,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: false,
                pricing: Some(ModelPricing {
                    input_per_million: 0.8,
                    output_per_million: 4.0,
                    cache_read_per_million: Some(0.08),
                    cache_write_per_million: Some(1.0),
                }),
                deprecated: false,
            },
            ModelInfo {
                id: "claude-3-opus-20240229".to_string(),
                name: "Claude 3 Opus".to_string(),
                description: Some("Previous generation flagship model".to_string()),
                max_context_tokens: 200000,
                max_output_tokens: 4096,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: true,
                pricing: Some(ModelPricing {
                    input_per_million: 15.0,
                    output_per_million: 75.0,
                    cache_read_per_million: None,
                    cache_write_per_million: None,
                }),
                deprecated: false,
            },
        ];
        Ok(models)
    }

    async fn get_model(&self, model_id: &str) -> Result<ModelInfo, LLMError> {
        for model in self.list_models().await? {
            if model.id == model_id {
                return Ok(model);
            }
        }
        Err(LLMError::ModelNotFound(model_id.to_string()))
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, LLMError> {
        let url = format!("{}/v1/messages", self.base_url);

        let anthropic_request = self.convert_to_anthropic(request)?;

        debug!(url = %url, "Sending request to Anthropic");

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&anthropic_request)
            .send()
            .await
            .map_err(|e| LLMError::Network(e.to_string()))?;

        let status = response.status();
        let body = response.text().await.map_err(|e| LLMError::Network(e.to_string()))?;

        if !status.is_success() {
            return Err(self.map_error(status, &body));
        }

        self.parse_response(&body)
    }

    async fn chat_stream(
        &self,
        request: ChatRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk, LLMError>> + Send + Unpin>>, LLMError> {
        let url = format!("{}/v1/messages", self.base_url);

        let mut anthropic_request = self.convert_to_anthropic(request)?;
        anthropic_request["stream"] = serde_json::Value::Bool(true);

        debug!(url = %url, "Starting streaming request to Anthropic");

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&anthropic_request)
            .send()
            .await
            .map_err(|e| LLMError::Network(e.to_string()))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(self.map_error(status, &body));
        }

        let stream = AnthropicStream::new(response);
        Ok(Box::pin(stream))
    }

    async fn embed(&self, _request: EmbeddingRequest) -> Result<EmbeddingResponse, LLMError> {
        Err(LLMError::Unavailable("Anthropic does not support embeddings".into()))
    }

    async fn count_tokens(&self, messages: &[ChatMessage], model: &str) -> Result<u32, LLMError> {
        // Rough estimation: ~4 chars per token
        let total_chars: usize = messages.iter()
            .map(|m| match &m.content {
                ChatMessageContent::Text(t) => t.len(),
                ChatMessageContent::Parts(parts) => parts.iter()
                    .map(|p| match p {
                        ChatMessagePart::Text { text } => text.len(),
                        ChatMessagePart::ImageUrl { .. } => 1000, // Rough estimate
                    }).sum(),
            })
            .sum();

        Ok((total_chars / 4) as u32)
    }

    async fn validate(&self) -> Result<(), LLMError> {
        let url = format!("{}/v1/messages", self.base_url);
        let test_request = serde_json::json!({
            "model": "claude-3-5-haiku-20241022",
            "max_tokens": 1,
            "messages": [{"role": "user", "content": "test"}]
        });

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&test_request)
            .send()
            .await
            .map_err(|e| LLMError::Network(e.to_string()))?;

        if response.status().is_success() {
            Ok(())
        } else {
            Err(LLMError::Auth("Invalid API key".into()))
        }
    }

    fn config(&self) -> &ProviderConfig {
        &self.config
    }

    fn set_config(&mut self, config: ProviderConfig) {
        if let Some(key) = &config.api_key {
            self.api_key = key.clone();
        }
        if let Some(url) = &config.base_url {
            self.base_url = url.clone();
        }
        self.config = config;
    }
}

impl AnthropicProvider {
    fn convert_to_anthropic(&self, request: ChatRequest) -> Result<serde_json::Value, LLMError> {
        let mut messages = Vec::new();
        let mut system_prompt = None;

        for msg in request.messages {
            match msg {
                ChatMessage::System { content, .. } => {
                    system_prompt = Some(content);
                }
                ChatMessage::User { content, .. } => {
                    messages.push(self.convert_user_message(content)?);
                }
                ChatMessage::Assistant { content, tool_calls, .. } => {
                    let mut msg_val = serde_json::json!({"role": "assistant"});
                    if let Some(c) = content {
                        msg_val["content"] = serde_json::Value::String(c);
                    }
                    if let Some(calls) = tool_calls {
                        msg_val["content"] = serde_json::to_value(calls).map_err(|e| LLMError::Serialization(e.to_string()))?;
                    }
                    messages.push(msg_val);
                }
                ChatMessage::Tool { content, tool_call_id, .. } => {
                    messages.push(serde_json::json!({
                        "role": "user",
                        "content": [
                            {
                                "type": "tool_result",
                                "tool_use_id": tool_call_id,
                                "content": content
                            }
                        ]
                    }));
                }
            }
        }

        let mut body = serde_json::json!({
            "model": request.model,
            "messages": messages,
            "max_tokens": request.max_tokens.unwrap_or(4096),
            "stream": request.stream,
        });

        if let Some(temp) = request.temperature {
            body["temperature"] = serde_json::Value::Number(serde_json::Number::from_f64(temp as f64).unwrap());
        }
        if let Some(top_p) = request.top_p {
            body["top_p"] = serde_json::Value::Number(serde_json::Number::from_f64(top_p as f64).unwrap());
        }
        if let Some(stop) = request.stop {
            body["stop_sequences"] = serde_json::to_value(stop).unwrap();
        }
        if let Some(system) = system_prompt {
            body["system"] = serde_json::Value::String(system);
        }
        if let Some(tools) = request.tools {
            body["tools"] = serde_json::to_value(tools).map_err(|e| LLMError::Serialization(e.to_string()))?;
        }
        if let Some(tool_choice) = request.tool_choice {
            body["tool_choice"] = self.convert_tool_choice(tool_choice)?;
        }

        Ok(body)
    }

    fn convert_user_message(&self, content: ChatMessageContent) -> Result<serde_json::Value, LLMError> {
        match content {
            ChatMessageContent::Text(text) => Ok(serde_json::json!({
                "role": "user",
                "content": text
            })),
            ChatMessageContent::Parts(parts) => {
                let mut anthropic_parts = Vec::new();
                for part in parts {
                    match part {
                        ChatMessagePart::Text { text } => {
                            anthropic_parts.push(serde_json::json!({"type": "text", "text": text}));
                        }
                        ChatMessagePart::ImageUrl { image_url } => {
                            anthropic_parts.push(serde_json::json!({
                                "type": "image",
                                "source": {
                                    "type": "base64",
                                    "media_type": "image/png",
                                    "data": image_url.url.strip_prefix("data:image/png;base64,").unwrap_or(&image_url.url)
                                }
                            }));
                        }
                    }
                }
                Ok(serde_json::json!({
                    "role": "user",
                    "content": anthropic_parts
                }))
            }
        }
    }

    fn convert_tool_choice(&self, choice: ToolChoice) -> Result<serde_json::Value, LLMError> {
        Ok(match choice {
            ToolChoice::None => serde_json::json!({"type": "none"}),
            ToolChoice::Auto => serde_json::json!({"type": "auto"}),
            ToolChoice::Required => serde_json::json!({"type": "any"}),
            ToolChoice::Specific { function } => serde_json::json!({
                "type": "tool",
                "name": function.name
            }),
        })
    }

    fn parse_response(&self, body: &str) -> Result<ChatResponse, LLMError> {
        let anthropic_resp: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| LLMError::Serialization(e.to_string()))?;

        let content = anthropic_resp["content"].as_array().ok_or_else(|| LLMError::Serialization("Missing content array".into()))?;

        let mut choices = Vec::new();
        for (idx, block) in content.iter().enumerate() {
            let block_type = block["type"].as_str().unwrap_or("");

            match block_type {
                "text" => {
                    choices.push(ChatChoice {
                        index: idx as u32,
                        message: ChatMessage::Assistant {
                            content: Some(block["text"].as_str().unwrap_or("").to_string()),
                            tool_calls: None,
                            name: None,
                        },
                        finish_reason: Some(FinishReason::Stop),
                        logprobs: None,
                    });
                }
                "tool_use" => {
                    let tool_call = ToolCall {
                        id: block["id"].as_str().unwrap_or("").to_string(),
                        tool_type: "function".to_string(),
                        function: FunctionCall {
                            name: block["name"].as_str().unwrap_or("").to_string(),
                            arguments: block["input"].to_string(),
                        },
                    };
                    choices.push(ChatChoice {
                        index: idx as u32,
                        message: ChatMessage::Assistant {
                            content: None,
                            tool_calls: Some(vec![tool_call]),
                            name: None,
                        },
                        finish_reason: Some(FinishReason::ToolCalls),
                        logprobs: None,
                    });
                }
                _ => {}
            }
        }

        let usage = anthropic_resp["usage"].as_object().map(|u| Usage {
            prompt_tokens: u["input_tokens"].as_u64().unwrap_or(0) as u32,
            completion_tokens: u["output_tokens"].as_u64().unwrap_or(0) as u32,
            total_tokens: (u["input_tokens"].as_u64().unwrap_or(0) + u["output_tokens"].as_u64().unwrap_or(0)) as u32,
            prompt_tokens_details: None,
            completion_tokens_details: None,
        });

        Ok(ChatResponse {
            id: anthropic_resp["id"].as_str().unwrap_or("").to_string(),
            model: anthropic_resp["model"].as_str().unwrap_or("").to_string(),
            created: chrono::Utc::now().timestamp() as u64,
            choices,
            usage,
            system_fingerprint: None,
        })
    }

    fn map_error(&self, status: reqwest::StatusCode, body: &str) -> LLMError {
        match status.as_u16() {
            401 => LLMError::Auth("Invalid API key".into()),
            429 => LLMError::RateLimit(body.to_string()),
            400 => LLMError::InvalidRequest(body.to_string()),
            404 => LLMError::ModelNotFound("Model not found".into()),
            _ => LLMError::Unknown(format!("HTTP {}: {}", status, body)),
        }
    }
}

struct AnthropicStream {
    response: reqwest::Response,
    buffer: Vec<u8>,
}

impl AnthropicStream {
    fn new(response: reqwest::Response) -> Self {
        Self { response, buffer: Vec::new() }
    }
}

impl Stream for AnthropicStream {
    type Item = Result<StreamChunk, LLMError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {
        use futures::StreamExt;

        let mut stream = self.response.bytes_stream();

        match std::task::ready!(stream.poll_next_unpin(cx)) {
            Some(Ok(chunk)) => {
                let text = String::from_utf8_lossy(&chunk);
                // Parse SSE format
                for line in text.lines() {
                    if line.starts_with("data: ") {
                        let data = &line[6..];
                        if data == "[DONE]" {
                            return std::task::Poll::Ready(Some(Ok(StreamChunk {
                                id: "".to_string(),
                                model: "".to_string(),
                                created: 0,
                                choices: vec![StreamChoice {
                                    index: 0,
                                    delta: ChatMessageDelta { role: None, content: None, tool_calls: None },
                                    finish_reason: Some(FinishReason::Stop),
                                    logprobs: None,
                                }],
                                system_fingerprint: None,
                            }]));
                        }
                        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                            // Parse Anthropic stream chunk
                            if let Some(delta) = json["delta"].as_object() {
                                let mut content = None;
                                let mut tool_calls = None;

                                if let Some(text) = delta["text"].as_str() {
                                    content = Some(text.to_string());
                                }
                                if let Some(tc) = delta["tool_use"].as_object() {
                                    tool_calls = Some(vec![ToolCallDelta {
                                        index: 0,
                                        id: tc["id"].as_str().map(|s| s.to_string()),
                                        function: Some(FunctionDelta {
                                            name: tc["name"].as_str().map(|s| s.to_string()),
                                            arguments: tc["input"].as_str().map(|s| s.to_string()),
                                        }),
                                    }]);
                                }

                                return std::task::Poll::Ready(Some(Ok(StreamChunk {
                                    id: json["message"]["id"].as_str().unwrap_or("").to_string(),
                                    model: json["message"]["model"].as_str().unwrap_or("").to_string(),
                                    created: json["message"]["created_at"].as_u64().unwrap_or(0),
                                    choices: vec![StreamChoice {
                                        index: 0,
                                        delta: ChatMessageDelta { role: Some("assistant".to_string()), content, tool_calls },
                                        finish_reason: None,
                                        logprobs: None,
                                    }],
                                    system_fingerprint: None,
                                }]));
                            }
                        }
                    }
                }
                // Continue polling
                self.poll_next(cx)
            }
            Some(Err(e)) => std::task::Poll::Ready(Some(Err(LLMError::Stream(e.to_string())))),
            None => std::task::Poll::Ready(None),
        }
    }
}

pub struct AnthropicFactory;

#[async_trait]
impl ProviderFactory for AnthropicFactory {
    async fn create(&self, config: ProviderConfig) -> Result<Box<dyn LLMProvider>, LLMError> {
        Ok(Box::new(AnthropicProvider::new(config)?))
    }

    fn provider_type(&self) -> &str {
        "anthropic"
    }
}