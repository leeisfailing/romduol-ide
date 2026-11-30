//! OpenAI provider implementation

use async_trait::async_trait;
use futures::Stream;
use romduol_types::llm::*;
use std::pin::Pin;
use reqwest::Client;
use tracing::{debug, info};

pub struct OpenAIProvider {
    config: ProviderConfig,
    client: Client,
    api_key: String,
    base_url: String,
}

impl OpenAIProvider {
    pub fn new(config: ProviderConfig) -> Result<Self, LLMError> {
        let api_key = config.api_key.clone()
            .ok_or_else(|| LLMError::Auth("OpenAI API key not configured".into()))?;

        let base_url = config.base_url.clone()
            .unwrap_or_else(|| "https://api.openai.com".to_string());

        let client = Client::new();

        Ok(Self { config, client, api_key, base_url })
    }

    fn build_headers(&self) -> reqwest::header::HeaderMap {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("Authorization", format!("Bearer {}", self.api_key).parse().unwrap());
        headers.insert("Content-Type", "application/json".parse().unwrap());
        headers
    }
}

#[async_trait]
impl LLMProvider for OpenAIProvider {
    fn id(&self) -> &str {
        "openai"
    }

    fn name(&self) -> &str {
        "OpenAI"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_streaming: true,
            supports_tools: true,
            supports_vision: true,
            supports_reasoning: true,
            supports_parallel_tools: true,
            max_context_tokens: 128000,
            max_output_tokens: 16384,
            supported_models: vec![
                "gpt-4o".to_string(),
                "gpt-4o-mini".to_string(),
                "gpt-4-turbo".to_string(),
                "gpt-4".to_string(),
                "gpt-3.5-turbo".to_string(),
            ],
            requires_api_key: true,
        }
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, LLMError> {
        let models = vec![
            ModelInfo {
                id: "gpt-4o".to_string(),
                name: "GPT-4o".to_string(),
                description: Some("Most capable multimodal model".to_string()),
                max_context_tokens: 128000,
                max_output_tokens: 16384,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: true,
                pricing: Some(ModelPricing {
                    input_per_million: 5.0,
                    output_per_million: 15.0,
                    cache_read_per_million: Some(2.5),
                    cache_write_per_million: Some(12.5),
                }),
                deprecated: false,
            },
            ModelInfo {
                id: "gpt-4o-mini".to_string(),
                name: "GPT-4o mini".to_string(),
                description: Some("Fast and affordable small model".to_string()),
                max_context_tokens: 128000,
                max_output_tokens: 16384,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: false,
                pricing: Some(ModelPricing {
                    input_per_million: 0.15,
                    output_per_million: 0.6,
                    cache_read_per_million: Some(0.075),
                    cache_write_per_million: Some(0.3),
                }),
                deprecated: false,
            },
            ModelInfo {
                id: "gpt-4-turbo".to_string(),
                name: "GPT-4 Turbo".to_string(),
                description: Some("Previous generation high-performance model".to_string()),
                max_context_tokens: 128000,
                max_output_tokens: 4096,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: true,
                pricing: Some(ModelPricing {
                    input_per_million: 10.0,
                    output_per_million: 30.0,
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
        let url = format!("{}/v1/chat/completions", self.base_url);
        let openai_request = self.convert_to_openai(request)?;

        debug!(url = %url, "Sending request to OpenAI");

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&openai_request)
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
        let url = format!("{}/v1/chat/completions", self.base_url);

        let mut openai_request = self.convert_to_openai(request)?;
        openai_request["stream"] = serde_json::Value::Bool(true);

        debug!(url = %url, "Starting streaming request to OpenAI");

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&openai_request)
            .send()
            .await
            .map_err(|e| LLMError::Network(e.to_string()))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(self.map_error(status, &body));
        }

        let stream = OpenAIStream::new(response);
        Ok(Box::pin(stream))
    }

    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse, LLMError> {
        let url = format!("{}/v1/embeddings", self.base_url);

        let openai_request = self.convert_embedding_request(request)?;

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&openai_request)
            .send()
            .await
            .map_err(|e| LLMError::Network(e.to_string()))?;

        let status = response.status();
        let body = response.text().await.map_err(|e| LLMError::Network(e.to_string()))?;

        if !status.is_success() {
            return Err(self.map_error(status, &body));
        }

        self.parse_embedding_response(&body)
    }

    async fn count_tokens(&self, messages: &[ChatMessage], model: &str) -> Result<u32, LLMError> {
        // Rough estimation: ~4 chars per token for OpenAI
        let total_chars: usize = messages.iter()
            .map(|m| match &m.content {
                ChatMessageContent::Text(t) => t.len(),
                ChatMessageContent::Parts(parts) => parts.iter()
                    .map(|p| match p {
                        ChatMessagePart::Text { text } => text.len(),
                        ChatMessagePart::ImageUrl { .. } => 1000,
                    }).sum(),
            })
            .sum();

        Ok((total_chars / 4) as u32)
    }

    async fn validate(&self) -> Result<(), LLMError> {
        let url = format!("{}/v1/models", self.base_url);

        let response = self.client
            .get(&url)
            .headers(self.build_headers())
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

impl OpenAIProvider {
    fn convert_to_openai(&self, request: ChatRequest) -> Result<serde_json::Value, LLMError> {
        let mut messages = Vec::new();

        for msg in request.messages {
            match msg {
                ChatMessage::System { content, name } => {
                    let mut msg_val = serde_json::json!({"role": "system", "content": content});
                    if let Some(n) = name {
                        msg_val["name"] = serde_json::Value::String(n);
                    }
                    messages.push(msg_val);
                }
                ChatMessage::User { content, name } => {
                    messages.push(self.convert_user_message(content, name)?);
                }
                ChatMessage::Assistant { content, tool_calls, name } => {
                    let mut msg_val = serde_json::json!({"role": "assistant"});
                    if let Some(c) = content {
                        msg_val["content"] = serde_json::Value::String(c);
                    }
                    if let Some(calls) = tool_calls {
                        msg_val["tool_calls"] = serde_json::to_value(calls).map_err(|e| LLMError::Serialization(e.to_string()))?;
                    }
                    if let Some(n) = name {
                        msg_val["name"] = serde_json::Value::String(n);
                    }
                    messages.push(msg_val);
                }
                ChatMessage::Tool { content, tool_call_id, name } => {
                    let mut msg_val = serde_json::json!({
                        "role": "tool",
                        "content": content,
                        "tool_call_id": tool_call_id
                    });
                    if let Some(n) = name {
                        msg_val["name"] = serde_json::Value::String(n);
                    }
                    messages.push(msg_val);
                }
            }
        }

        let mut body = serde_json::json!({
            "model": request.model,
            "messages": messages,
            "stream": request.stream,
        });

        if let Some(max_tokens) = request.max_tokens {
            body["max_tokens"] = serde_json::Value::Number(max_tokens.into());
        }
        if let Some(temp) = request.temperature {
            body["temperature"] = serde_json::Value::Number(serde_json::Number::from_f64(temp as f64).unwrap());
        }
        if let Some(top_p) = request.top_p {
            body["top_p"] = serde_json::Value::Number(serde_json::Number::from_f64(top_p as f64).unwrap());
        }
        if let Some(freq_pen) = request.frequency_penalty {
            body["frequency_penalty"] = serde_json::Value::Number(serde_json::Number::from_f64(freq_pen as f64).unwrap());
        }
        if let Some(pres_pen) = request.presence_penalty {
            body["presence_penalty"] = serde_json::Value::Number(serde_json::Number::from_f64(pres_pen as f64).unwrap());
        }
        if let Some(stop) = request.stop {
            body["stop"] = serde_json::to_value(stop).unwrap();
        }
        if let Some(tools) = request.tools {
            body["tools"] = serde_json::to_value(tools).map_err(|e| LLMError::Serialization(e.to_string()))?;
        }
        if let Some(tool_choice) = request.tool_choice {
            body["tool_choice"] = self.convert_tool_choice(tool_choice)?;
        }
        if let Some(response_format) = request.response_format {
            body["response_format"] = self.convert_response_format(response_format)?;
        }

        Ok(body)
    }

    fn convert_user_message(&self, content: ChatMessageContent, name: Option<String>) -> Result<serde_json::Value, LLMError> {
        match content {
            ChatMessageContent::Text(text) => {
                let mut msg = serde_json::json!({"role": "user", "content": text});
                if let Some(n) = name {
                    msg["name"] = serde_json::Value::String(n);
                }
                Ok(msg)
            }
            ChatMessageContent::Parts(parts) => {
                let mut openai_parts = Vec::new();
                for part in parts {
                    match part {
                        ChatMessagePart::Text { text } => {
                            openai_parts.push(serde_json::json!({"type": "text", "text": text}));
                        }
                        ChatMessagePart::ImageUrl { image_url } => {
                            openai_parts.push(serde_json::json!({
                                "type": "image_url",
                                "image_url": {
                                    "url": image_url.url,
                                    "detail": image_url.detail.unwrap_or("auto".to_string())
                                }
                            }));
                        }
                    }
                }
                let mut msg = serde_json::json!({"role": "user", "content": openai_parts});
                if let Some(n) = name {
                    msg["name"] = serde_json::Value::String(n);
                }
                Ok(msg)
            }
        }
    }

    fn convert_tool_choice(&self, choice: ToolChoice) -> Result<serde_json::Value, LLMError> {
        Ok(match choice {
            ToolChoice::None => serde_json::json!("none"),
            ToolChoice::Auto => serde_json::json!("auto"),
            ToolChoice::Required => serde_json::json!("required"),
            ToolChoice::Specific { function } => serde_json::json!({
                "type": "function",
                "function": { "name": function.name }
            }),
        })
    }

    fn convert_response_format(&self, format: ResponseFormat) -> Result<serde_json::Value, LLMError> {
        Ok(match format {
            ResponseFormat::Text => serde_json::json!({"type": "text"}),
            ResponseFormat::JsonObject => serde_json::json!({"type": "json_object"}),
            ResponseFormat::JsonSchema { json_schema } => serde_json::json!({
                "type": "json_schema",
                "json_schema": {
                    "name": json_schema.name,
                    "schema": json_schema.schema,
                    "strict": json_schema.strict.unwrap_or(false)
                }
            }),
        })
    }

    fn convert_embedding_request(&self, request: EmbeddingRequest) -> Result<serde_json::Value, LLMError> {
        let input = match request.input {
            EmbeddingInput::Single(s) => serde_json::Value::String(s),
            EmbeddingInput::Batch(vec) => serde_json::to_value(vec).unwrap(),
        };

        let mut body = serde_json::json!({
            "model": request.model,
            "input": input,
        });

        if let Some(fmt) = request.encoding_format {
            body["encoding_format"] = serde_json::Value::String(fmt);
        }
        if let Some(dim) = request.dimensions {
            body["dimensions"] = serde_json::Value::Number(dim.into());
        }
        if let Some(user) = request.user {
            body["user"] = serde_json::Value::String(user);
        }

        Ok(body)
    }

    fn parse_response(&self, body: &str) -> Result<ChatResponse, LLMError> {
        let openai_resp: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| LLMError::Serialization(e.to_string()))?;

        let choices = openai_resp["choices"].as_array()
            .ok_or_else(|| LLMError::Serialization("Missing choices array".into()))?;

        let mut result_choices = Vec::new();
        for (idx, choice) in choices.iter().enumerate() {
            let message = choice["message"].as_object().ok_or_else(|| LLMError::Serialization("Missing message".into()))?;

            let content = message["content"].as_str().map(|s| s.to_string());
            let tool_calls = message["tool_calls"].as_array().map(|arr| {
                arr.iter().map(|tc| ToolCall {
                    id: tc["id"].as_str().unwrap_or("").to_string(),
                    tool_type: tc["type"].as_str().unwrap_or("function").to_string(),
                    function: FunctionCall {
                        name: tc["function"]["name"].as_str().unwrap_or("").to_string(),
                        arguments: tc["function"]["arguments"].as_str().unwrap_or("").to_string(),
                    },
                }).collect()
            });

            let finish_reason = choice["finish_reason"].as_str().map(|s| match s {
                "stop" => FinishReason::Stop,
                "length" => FinishReason::Length,
                "tool_calls" => FinishReason::ToolCalls,
                "content_filter" => FinishReason::ContentFilter,
                _ => FinishReason::Stop,
            });

            result_choices.push(ChatChoice {
                index: idx as u32,
                message: ChatMessage::Assistant {
                    content,
                    tool_calls,
                    name: None,
                },
                finish_reason,
                logprobs: None,
            });
        }

        let usage = openai_resp["usage"].as_object().map(|u| Usage {
            prompt_tokens: u["prompt_tokens"].as_u64().unwrap_or(0) as u32,
            completion_tokens: u["completion_tokens"].as_u64().unwrap_or(0) as u32,
            total_tokens: u["total_tokens"].as_u64().unwrap_or(0) as u32,
            prompt_tokens_details: u["prompt_tokens_details"].as_object().map(|d| PromptTokensDetails {
                cached_tokens: d["cached_tokens"].as_u64().map(|v| v as u32),
                audio_tokens: None,
            }),
            completion_tokens_details: u["completion_tokens_details"].as_object().map(|d| CompletionTokensDetails {
                reasoning_tokens: d["reasoning_tokens"].as_u64().map(|v| v as u32),
                audio_tokens: None,
            }),
        });

        Ok(ChatResponse {
            id: openai_resp["id"].as_str().unwrap_or("").to_string(),
            model: openai_resp["model"].as_str().unwrap_or("").to_string(),
            created: openai_resp["created"].as_u64().unwrap_or(chrono::Utc::now().timestamp() as u64),
            choices: result_choices,
            usage,
            system_fingerprint: openai_resp["system_fingerprint"].as_str().map(|s| s.to_string()),
        })
    }

    fn parse_embedding_response(&self, body: &str) -> Result<EmbeddingResponse, LLMError> {
        let resp: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| LLMError::Serialization(e.to_string()))?;

        let data = resp["data"].as_array()
            .ok_or_else(|| LLMError::Serialization("Missing data array".into()))?;

        let mut embeddings = Vec::new();
        for (idx, item) in data.iter().enumerate() {
            let embedding = item["embedding"].as_array()
                .ok_or_else(|| LLMError::Serialization("Missing embedding".into()))?;

            embeddings.push(EmbeddingData {
                object: "embedding".to_string(),
                embedding: embedding.iter().filter_map(|v| v.as_f64().map(|f| f as f32)).collect(),
                index: idx as u32,
            });
        }

        let usage = resp["usage"].as_object().map(|u| EmbeddingUsage {
            prompt_tokens: u["prompt_tokens"].as_u64().unwrap_or(0) as u32,
            total_tokens: u["total_tokens"].as_u64().unwrap_or(0) as u32,
        }).unwrap_or(EmbeddingUsage { prompt_tokens: 0, total_tokens: 0 });

        Ok(EmbeddingResponse {
            object: "list".to_string(),
            data: embeddings,
            model: resp["model"].as_str().unwrap_or("").to_string(),
            usage,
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

struct OpenAIStream {
    response: reqwest::Response,
    buffer: Vec<u8>,
}

impl OpenAIStream {
    fn new(response: reqwest::Response) -> Self {
        Self { response, buffer: Vec::new() }
    }
}

impl Stream for OpenAIStream {
    type Item = Result<StreamChunk, LLMError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {
        use futures::StreamExt;

        let mut stream = self.response.bytes_stream();

        match std::task::ready!(stream.poll_next_unpin(cx)) {
            Some(Ok(chunk)) => {
                let text = String::from_utf8_lossy(&chunk);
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
                            if let Some(choices) = json["choices"].as_array() {
                                if let Some(choice) = choices.first() {
                                    let mut content = None;
                                    let mut tool_calls = None;

                                    if let Some(delta) = choice["delta"].as_object() {
                                        if let Some(text) = delta["content"].as_str() {
                                            content = Some(text.to_string());
                                        }
                                        if let Some(tcs) = delta["tool_calls"].as_array() {
                                            if let Some(tc) = tcs.first() {
                                                tool_calls = Some(vec![ToolCallDelta {
                                                    index: tc["index"].as_u64().unwrap_or(0) as u32,
                                                    id: tc["id"].as_str().map(|s| s.to_string()),
                                                    function: tc["function"].as_object().map(|f| FunctionDelta {
                                                        name: f["name"].as_str().map(|s| s.to_string()),
                                                        arguments: f["arguments"].as_str().map(|s| s.to_string()),
                                                    }),
                                                }]);
                                            }
                                        }
                                    }

                                    let finish_reason = choice["finish_reason"].as_str().map(|s| match s {
                                        "stop" => FinishReason::Stop,
                                        "length" => FinishReason::Length,
                                        "tool_calls" => FinishReason::ToolCalls,
                                        "content_filter" => FinishReason::ContentFilter,
                                        _ => FinishReason::Stop,
                                    });

                                    return std::task::Poll::Ready(Some(Ok(StreamChunk {
                                        id: json["id"].as_str().unwrap_or("").to_string(),
                                        model: json["model"].as_str().unwrap_or("").to_string(),
                                        created: json["created"].as_u64().unwrap_or(0),
                                        choices: vec![StreamChoice {
                                            index: 0,
                                            delta: ChatMessageDelta { role: Some("assistant".to_string()), content, tool_calls },
                                            finish_reason,
                                            logprobs: None,
                                        }],
                                        system_fingerprint: json["system_fingerprint"].as_str().map(|s| s.to_string()),
                                    }]));
                                }
                            }
                        }
                    }
                }
                self.poll_next(cx)
            }
            Some(Err(e)) => std::task::Poll::Ready(Some(Err(LLMError::Stream(e.to_string())))),
            None => std::task::Poll::Ready(None),
        }
    }
}

pub struct OpenAIFactory;

#[async_trait]
impl ProviderFactory for OpenAIFactory {
    async fn create(&self, config: ProviderConfig) -> Result<Box<dyn LLMProvider>, LLMError> {
        Ok(Box::new(OpenAIProvider::new(config)?))
    }

    fn provider_type(&self) -> &str {
        "openai"
    }
}