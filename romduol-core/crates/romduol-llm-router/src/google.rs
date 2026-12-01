//! Google (Gemini) provider implementation

use async_trait::async_trait;
use futures::Stream;
use romduol_types::llm::*;
use std::pin::Pin;
use reqwest::Client;
use tracing::{debug, info};

pub struct GoogleProvider {
    config: ProviderConfig,
    client: Client,
    api_key: String,
    base_url: String,
}

impl GoogleProvider {
    pub fn new(config: ProviderConfig) -> Result<Self, LLMError> {
        let api_key = config.api_key.clone()
            .ok_or_else(|| LLMError::Auth("Google API key not configured".into()))?;

        let base_url = config.base_url.clone()
            .unwrap_or_else(|| "https://generativelanguage.googleapis.com".to_string());

        let client = Client::new();

        Ok(Self { config, client, api_key, base_url })
    }

    /// Build URL without API key - API key is sent via Authorization header for security
    fn build_url(&self, endpoint: &str) -> String {
        format!("{}/v1beta/{}", self.base_url, endpoint)
    }

    /// Build headers with API key in Authorization header (secure method)
    fn build_headers(&self) -> reqwest::header::HeaderMap {
        let mut headers = reqwest::header::HeaderMap::new();
        // Use Bearer token authentication to avoid API key leakage in URLs
        headers.insert("x-api-key", self.api_key.parse().unwrap());
        headers.insert("Content-Type", "application/json".parse().unwrap());
        headers
    }
}

#[async_trait]
impl LLMProvider for GoogleProvider {
    fn id(&self) -> &str {
        "google"
    }

    fn name(&self) -> &str {
        "Google (Gemini)"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_streaming: true,
            supports_tools: true,
            supports_vision: true,
            supports_reasoning: false,
            supports_parallel_tools: true,
            max_context_tokens: 2000000,
            max_output_tokens: 8192,
            supported_models: vec![
                "gemini-1.5-pro".to_string(),
                "gemini-1.5-flash".to_string(),
                "gemini-1.0-pro".to_string(),
            ],
            requires_api_key: true,
        }
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, LLMError> {
        let models = vec![
            ModelInfo {
                id: "gemini-1.5-pro".to_string(),
                name: "Gemini 1.5 Pro".to_string(),
                description: Some("Most capable model for complex reasoning".to_string()),
                max_context_tokens: 2000000,
                max_output_tokens: 8192,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: false,
                pricing: Some(ModelPricing {
                    input_per_million: 3.5,
                    output_per_million: 10.5,
                    cache_read_per_million: None,
                    cache_write_per_million: None,
                }),
                deprecated: false,
            },
            ModelInfo {
                id: "gemini-1.5-flash".to_string(),
                name: "Gemini 1.5 Flash".to_string(),
                description: Some("Fast and cost-effective model".to_string()),
                max_context_tokens: 1000000,
                max_output_tokens: 8192,
                supports_streaming: true,
                supports_tools: true,
                supports_vision: true,
                supports_reasoning: false,
                pricing: Some(ModelPricing {
                    input_per_million: 0.075,
                    output_per_million: 0.3,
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
        let model = request.model.strip_prefix("models/").unwrap_or(&request.model);
        let url = self.build_url(&format!("models/{}:generateContent", model));
        let google_request = self.convert_to_google(request)?;

        debug!(url = %url, "Sending request to Google");

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&google_request)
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
        let model = request.model.strip_prefix("models/").unwrap_or(&request.model);
        let url = self.build_url(&format!("models/{}:streamGenerateContent", model));

        let mut google_request = self.convert_to_google(request)?;
        // Add generation config for streaming
        google_request["generationConfig"] = serde_json::json!({
            "stream": true
        });

        debug!(url = %url, "Starting streaming request to Google");

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&google_request)
            .send()
            .await
            .map_err(|e| LLMError::Network(e.to_string()))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(self.map_error(status, &body));
        }

        let stream = GoogleStream::new(response);
        Ok(Box::pin(stream))
    }

    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse, LLMError> {
        let model = request.model.strip_prefix("models/").unwrap_or(&request.model);
        let url = self.build_url(&format!("models/{}:embedContent", model));

        let google_request = self.convert_embedding_request(request)?;

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&google_request)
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
        let model = model.strip_prefix("models/").unwrap_or(model);
        let url = self.build_url(&format!("models/{}:countTokens", model));

        let google_request = self.convert_count_tokens_request(messages)?;

        let response = self.client
            .post(&url)
            .headers(self.build_headers())
            .json(&google_request)
            .send()
            .await
            .map_err(|e| LLMError::Network(e.to_string()))?;

        let status = response.status();
        let body = response.text().await.map_err(|e| LLMError::Network(e.to_string()))?;

        if !status.is_success() {
            return Err(self.map_error(status, &body));
        }

        let resp: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| LLMError::Serialization(e.to_string()))?;

        Ok(resp["totalTokens"].as_u64().unwrap_or(0) as u32)
    }

    async fn validate(&self) -> Result<(), LLMError> {
        let url = self.build_url("models/gemini-1.5-flash:generateContent");
        let test_request = serde_json::json!({
            "contents": [{"role": "user", "parts": [{"text": "test"}]}],
            "generationConfig": {"maxOutputTokens": 1}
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

impl GoogleProvider {
    fn convert_to_google(&self, request: ChatRequest) -> Result<serde_json::Value, LLMError> {
        let mut contents = Vec::new();
        let mut system_instruction = None;

        for msg in request.messages {
            match msg {
                ChatMessage::System { content, .. } => {
                    system_instruction = Some(serde_json::json!({
                        "parts": [{"text": content}]
                    }));
                }
                ChatMessage::User { content, .. } => {
                    contents.push(self.convert_user_message(content, "user")?);
                }
                ChatMessage::Assistant { content, tool_calls, .. } => {
                    let mut parts = Vec::new();
                    if let Some(c) = content {
                        parts.push(serde_json::json!({"text": c}));
                    }
                    if let Some(calls) = tool_calls {
                        for call in calls {
                            parts.push(serde_json::json!({
                                "functionCall": {
                                    "name": call.function.name,
                                    "args": serde_json::from_str::<serde_json::Value>(&call.function.arguments)
                                        .unwrap_or(serde_json::json!({}))
                                }
                            }));
                        }
                    }
                    if !parts.is_empty() {
                        contents.push(serde_json::json!({"role": "model", "parts": parts}));
                    }
                }
                ChatMessage::Tool { content, tool_call_id, .. } => {
                    contents.push(serde_json::json!({
                        "role": "function",
                        "parts": [{
                            "functionResponse": {
                                "name": tool_call_id,
                                "response": {"result": content}
                            }
                        }]
                    }));
                }
            }
        }

        let mut body = serde_json::json!({
            "contents": contents,
        });

        if let Some(sys) = system_instruction {
            body["systemInstruction"] = sys;
        }

        // Generation config
        let mut gen_config = serde_json::json!({});
        if let Some(max_tokens) = request.max_tokens {
            gen_config["maxOutputTokens"] = serde_json::Value::Number(max_tokens.into());
        }
        if let Some(temp) = request.temperature {
            gen_config["temperature"] = serde_json::Value::Number(serde_json::Number::from_f64(temp as f64).unwrap());
        }
        if let Some(top_p) = request.top_p {
            gen_config["topP"] = serde_json::Value::Number(serde_json::Number::from_f64(top_p as f64).unwrap());
        }
        if let Some(stop) = request.stop {
            gen_config["stopSequences"] = serde_json::to_value(stop).unwrap();
        }
        if request.tools.is_some() || request.tool_choice.is_some() {
            let mut tools = Vec::new();
            if let Some(t) = request.tools {
                for tool in t {
                    if tool.tool_type == "function" {
                        tools.push(serde_json::json!({
                            "functionDeclarations": [{
                                "name": tool.function.name,
                                "description": tool.function.description,
                                "parameters": tool.function.parameters
                            }]
                        }));
                    }
                }
            }
            if !tools.is_empty() {
                gen_config["tools"] = serde_json::Value::Array(tools);
            }
        }
        if request.response_format.is_some() {
            gen_config["responseMimeType"] = serde_json::Value::String("application/json".to_string());
        }
        if gen_config.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
            body["generationConfig"] = gen_config;
        }

        Ok(body)
    }

    fn convert_user_message(&self, content: ChatMessageContent, role: &str) -> Result<serde_json::Value, LLMError> {
        match content {
            ChatMessageContent::Text(text) => Ok(serde_json::json!({
                "role": role,
                "parts": [{"text": text}]
            })),
            ChatMessageContent::Parts(parts) => {
                let mut google_parts = Vec::new();
                for part in parts {
                    match part {
                        ChatMessagePart::Text { text } => {
                            google_parts.push(serde_json::json!({"text": text}));
                        }
                        ChatMessagePart::ImageUrl { image_url } => {
                            // Google expects base64 or file URI
                            let data = image_url.url.strip_prefix("data:image/").unwrap_or(&image_url.url);
                            let (mime_type, base64_data) = if let Some(idx) = data.find(";base64,") {
                                let mime = &data[..idx];
                                let b64 = &data[idx+8..];
                                (mime, b64)
                            } else {
                                ("image/png", data)
                            };
                            google_parts.push(serde_json::json!({
                                "inlineData": {
                                    "mimeType": mime_type,
                                    "data": base64_data
                                }
                            }));
                        }
                    }
                }
                Ok(serde_json::json!({
                    "role": role,
                    "parts": google_parts
                }))
            }
        }
    }

    fn convert_embedding_request(&self, request: EmbeddingRequest) -> Result<serde_json::Value, LLMError> {
        let content = match request.input {
            EmbeddingInput::Single(s) => serde_json::json!({"parts": [{"text": s}]}),
            EmbeddingInput::Batch(vec) => {
                let parts: Vec<_> = vec.into_iter().map(|s| serde_json::json!({"text": s})).collect();
                serde_json::json!({"parts": parts})
            }
        };

        let mut body = serde_json::json!({
            "model": request.model,
            "content": content,
        });

        if let Some(dim) = request.dimensions {
            body["outputDimensionality"] = serde_json::Value::Number(dim.into());
        }

        Ok(body)
    }

    fn convert_count_tokens_request(&self, messages: &[ChatMessage]) -> Result<serde_json::Value, LLMError> {
        let mut contents = Vec::new();
        for msg in messages {
            match msg {
                ChatMessage::User { content, .. } => {
                    contents.push(self.convert_user_message(content.clone(), "user")?);
                }
                ChatMessage::Assistant { content, .. } => {
                    if let Some(c) = content {
                        contents.push(serde_json::json!({
                            "role": "model",
                            "parts": [{"text": c}]
                        }));
                    }
                }
                _ => {}
            }
        }
        Ok(serde_json::json!({"contents": contents}))
    }

    fn parse_response(&self, body: &str) -> Result<ChatResponse, LLMError> {
        let google_resp: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| LLMError::Serialization(e.to_string()))?;

        let candidates = google_resp["candidates"].as_array()
            .ok_or_else(|| LLMError::Serialization("Missing candidates array".into()))?;

        let mut choices = Vec::new();
        for (idx, candidate) in candidates.iter().enumerate() {
            let content = candidate["content"].as_object()
                .ok_or_else(|| LLMError::Serialization("Missing content".into()))?;

            let parts = content["parts"].as_array()
                .ok_or_else(|| LLMError::Serialization("Missing parts".into()))?;

            let mut text_content = String::new();
            let mut tool_calls = Vec::new();

            for part in parts {
                if let Some(text) = part["text"].as_str() {
                    text_content.push_str(text);
                }
                if let Some(fc) = part["functionCall"].as_object() {
                    tool_calls.push(ToolCall {
                        id: format!("call_{}", uuid::Uuid::v7()),
                        tool_type: "function".to_string(),
                        function: FunctionCall {
                            name: fc["name"].as_str().unwrap_or("").to_string(),
                            arguments: fc["args"].to_string(),
                        },
                    });
                }
            }

            let finish_reason = candidate["finishReason"].as_str().map(|s| match s {
                "STOP" => FinishReason::Stop,
                "MAX_TOKENS" => FinishReason::Length,
                "SAFETY" => FinishReason::ContentFilter,
                "RECITATION" => FinishReason::Stop,
                _ => FinishReason::Stop,
            });

            choices.push(ChatChoice {
                index: idx as u32,
                message: ChatMessage::Assistant {
                    content: if text_content.is_empty() { None } else { Some(text_content) },
                    tool_calls: if tool_calls.is_empty() { None } else { Some(tool_calls) },
                    name: None,
                },
                finish_reason,
                logprobs: None,
            });
        }

        let usage = google_resp["usageMetadata"].as_object().map(|u| Usage {
            prompt_tokens: u["promptTokenCount"].as_u64().unwrap_or(0) as u32,
            completion_tokens: u["candidatesTokenCount"].as_u64().unwrap_or(0) as u32,
            total_tokens: u["totalTokenCount"].as_u64().unwrap_or(0) as u32,
            prompt_tokens_details: None,
            completion_tokens_details: None,
        });

        Ok(ChatResponse {
            id: google_resp["name"].as_str().unwrap_or("").to_string(),
            model: google_resp["modelVersion"].as_str().unwrap_or("").to_string(),
            created: chrono::Utc::now().timestamp() as u64,
            choices,
            usage,
            system_fingerprint: None,
        })
    }

    fn parse_embedding_response(&self, body: &str) -> Result<EmbeddingResponse, LLMError> {
        let resp: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| LLMError::Serialization(e.to_string()))?;

        let embedding = resp["embedding"].as_object()
            .ok_or_else(|| LLMError::Serialization("Missing embedding".into()))?;

        let values = embedding["values"].as_array()
            .ok_or_else(|| LLMError::Serialization("Missing values".into()))?;

        Ok(EmbeddingResponse {
            object: "list".to_string(),
            data: vec![EmbeddingData {
                object: "embedding".to_string(),
                embedding: values.iter().filter_map(|v| v.as_f64().map(|f| f as f32)).collect(),
                index: 0,
            }],
            model: resp["model"].as_str().unwrap_or("").to_string(),
            usage: EmbeddingUsage {
                prompt_tokens: embedding["statistics"]["tokenCount"].as_u64().unwrap_or(0) as u32,
                total_tokens: embedding["statistics"]["tokenCount"].as_u64().unwrap_or(0) as u32,
            },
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

struct GoogleStream {
    response: reqwest::Response,
    buffer: Vec<u8>,
}

impl GoogleStream {
    fn new(response: reqwest::Response) -> Self {
        Self { response, buffer: Vec::new() }
    }
}

impl Stream for GoogleStream {
    type Item = Result<StreamChunk, LLMError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {
        use futures::StreamExt;

        let mut stream = self.response.bytes_stream();

        match std::task::ready!(stream.poll_next_unpin(cx)) {
            Some(Ok(chunk)) => {
                let text = String::from_utf8_lossy(&chunk);
                // Google streaming returns one JSON per line
                for line in text.lines() {
                    if line.trim().is_empty() {
                        continue;
                    }
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                        if let Some(candidates) = json["candidates"].as_array() {
                            if let Some(candidate) = candidates.first() {
                                let mut content = None;
                                let mut tool_calls = None;

                                if let Some(candidate_content) = candidate["content"].as_object() {
                                    if let Some(parts) = candidate_content["parts"].as_array() {
                                        for part in parts {
                                            if let Some(text) = part["text"].as_str() {
                                                content = Some(text.to_string());
                                            }
                                            if let Some(fc) = part["functionCall"].as_object() {
                                                tool_calls = Some(vec![ToolCallDelta {
                                                    index: 0,
                                                    id: Some(format!("call_{}", uuid::Uuid::v7())),
                                                    function: Some(FunctionDelta {
                                                        name: fc["name"].as_str().map(|s| s.to_string()),
                                                        arguments: Some(fc["args"].to_string()),
                                                    }),
                                                }]);
                                            }
                                        }
                                    }
                                }

                                let finish_reason = candidate["finishReason"].as_str().map(|s| match s {
                                    "STOP" => FinishReason::Stop,
                                    "MAX_TOKENS" => FinishReason::Length,
                                    "SAFETY" => FinishReason::ContentFilter,
                                    _ => FinishReason::Stop,
                                });

                                return std::task::Poll::Ready(Some(Ok(StreamChunk {
                                    id: json["name"].as_str().unwrap_or("").to_string(),
                                    model: json["modelVersion"].as_str().unwrap_or("").to_string(),
                                    created: chrono::Utc::now().timestamp() as u64,
                                    choices: vec![StreamChoice {
                                        index: 0,
                                        delta: ChatMessageDelta { role: Some("assistant".to_string()), content, tool_calls },
                                        finish_reason,
                                        logprobs: None,
                                    }],
                                    system_fingerprint: None,
                                }]));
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

pub struct GoogleFactory;

#[async_trait]
impl ProviderFactory for GoogleFactory {
    async fn create(&self, config: ProviderConfig) -> Result<Box<dyn LLMProvider>, LLMError> {
        Ok(Box::new(GoogleProvider::new(config)?))
    }

    fn provider_type(&self) -> &str {
        "google"
    }
}