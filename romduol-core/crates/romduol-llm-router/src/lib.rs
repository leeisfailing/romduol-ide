//! LLM Router: routes requests to configured providers with fallback chains

mod anthropic;

use async_trait::async_trait;
use romduol_types::llm::*;
use std::collections::HashMap;
use tracing::debug;

pub struct LlmRouter {
    providers: HashMap<String, Box<dyn LLMProvider>>,
    factories: HashMap<String, Box<dyn ProviderFactory>>,
}

impl LlmRouter {
    pub fn new() -> Self {
        let mut router = Self {
            providers: HashMap::new(),
            factories: HashMap::new(),
        };
        // Register built-in provider factories
        router.register_factory(Box::new(anthropic::AnthropicFactory));
        router
    }

    pub fn register_provider(&mut self, provider: Box<dyn LLMProvider>) {
        let id = provider.id().to_string();
        self.providers.insert(id, provider);
    }

    pub fn register_factory(&mut self, factory: Box<dyn ProviderFactory>) {
        let id = factory.provider_type().to_string();
        self.factories.insert(id, factory);
    }

    pub fn get_provider(&self, id: &str) -> Option<&dyn LLMProvider> {
        self.providers.get(id).map(|p| p.as_ref())
    }

    pub fn get_factory(&self, id: &str) -> Option<&dyn ProviderFactory> {
        self.factories.get(id).map(|f| f.as_ref())
    }

    pub async fn chat_with_fallback(&self, request: RouterRequest) -> Result<ChatResponse, LLMError> {
        let chain = request.fallback_chain.as_ref()
            .map(|c| &c.primary[..])
            .or_else(|| self.providers.keys().next())
            .ok_or_else(|| LLMError::Unavailable("No providers available".into()))?;

        self.chat_primary(chain, request.request).await
    }

    async fn chat_primary(&self, provider_id: &str, request: ChatRequest) -> Result<ChatResponse, LLMError> {
        let provider = self.providers.get(provider_id)
            .ok_or_else(|| LLMError::ModelNotFound(format!("Provider {} not found", provider_id)))?;

        debug!(provider = provider_id, "Routing chat request");
        provider.chat(request).await
    }

    pub async fn list_providers(&self) -> Vec<ProviderInfo> {
        self.providers.values().map(|p| ProviderInfo {
            id: p.id().to_string(),
            name: p.name().to_string(),
            capabilities: p.capabilities(),
        }).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub capabilities: ProviderCapabilities,
}