//! LLM Router: routes requests to configured providers with fallback chains

mod anthropic;
mod google;
mod openai;

use async_trait::async_trait;
use dashmap::DashMap;
use lru::LruCache;
use rand;
use romduol_types::llm::*;
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::RwLock as TokioRwLock;
use tracing::{debug, info, warn};

pub struct LlmRouter {
    providers: DashMap<String, Box<dyn LLMProvider>>,
    factories: DashMap<String, Box<dyn ProviderFactory>>,
    // Load balancing state - single atomic counter for round-robin
    round_robin_index: AtomicUsize,
    // Latency history with bounded storage (100 entries per provider)
    latency_history: DashMap<String, BoundedLatencyHistory>,
    // Rate limiting state with optimized cleanup
    rate_limiters: DashMap<String, RateLimiter>,
    // Token cache with proper LRU eviction
    token_cache: Arc<TokioRwLock<TokenCache>>,
}

impl LlmRouter {
    pub fn new() -> Self {
        let mut router = Self {
            providers: DashMap::new(),
            factories: DashMap::new(),
            round_robin_index: AtomicUsize::new(0),
            latency_history: DashMap::new(),
            rate_limiters: DashMap::new(),
            token_cache: Arc::new(TokioRwLock::new(TokenCache::new(1000))),
        };
        // Register built-in provider factories
        router.register_factory(Box::new(anthropic::AnthropicFactory));
        router.register_factory(Box::new(openai::OpenAIFactory));
        router.register_factory(Box::new(google::GoogleFactory));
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

    pub fn get_provider(&self, id: &str) -> Option<Arc<dyn LLMProvider>> {
        self.providers.get(id).map(|p| Arc::clone(&p))
    }

    pub fn get_factory(&self, id: &str) -> Option<Arc<dyn ProviderFactory>> {
        self.factories.get(id).map(|f| Arc::clone(&f))
    }

    /// Create a provider from config and register it
    pub async fn create_and_register_provider(&mut self, config: ProviderConfig) -> Result<(), LLMError> {
        let factory = self.get_factory(&config.provider_type)
            .ok_or_else(|| LLMError::Unavailable(format!("Unknown provider type: {}", config.provider_type)))?;

        let provider = factory.create(config.clone()).await?;
        let provider_id = config.id.clone();
        self.register_provider(provider);

        // Initialize rate limiter for this provider
        if let Some(rate_limit) = config.rate_limit {
            let limiter = RateLimiter::new(rate_limit.requests_per_minute, rate_limit.tokens_per_minute);
            self.rate_limiters.insert(provider_id.clone(), limiter);
        }

        info!(provider_id = %config.id, "Provider registered");
        Ok(())
    }

    pub async fn chat_with_fallback(&self, request: RouterRequest) -> Result<ChatResponse, LLMError> {
        let chain: Vec<String> = if let Some(fallback_chain) = request.fallback_chain {
            let mut chain = vec![fallback_chain.primary];
            chain.extend(fallback_chain.fallbacks);
            chain
        } else {
            self.providers.iter().map(|p| p.id().to_string()).collect()
        };

        if chain.is_empty() {
            return Err(LLMError::Unavailable("No providers available".into()));
        }

        self.chat_with_chain(&chain, request.request).await
    }

    async fn chat_with_chain(&self, chain: &[String], request: ChatRequest) -> Result<ChatResponse, LLMError> {
        let mut last_error = LLMError::Unavailable("No providers in chain".into());

        for provider_id in chain {
            // Check rate limit
            if !self.check_rate_limit(provider_id).await {
                warn!(provider = %provider_id, "Rate limit exceeded, trying next in chain");
                last_error = LLMError::RateLimit(format!("Provider {} rate limited", provider_id));
                continue;
            }

            // Get provider with load balancing
            let selected = self.select_provider(provider_id).await;
            let provider = self.get_provider(&selected)
                .ok_or_else(|| LLMError::ModelNotFound(format!("Provider {} not found", selected)))?;

            debug!(provider = %selected, "Routing chat request");

            // Execute with retry
            match self.execute_with_retry(&*provider, request.clone(), provider_id).await {
                Ok(response) => {
                    self.record_latency(provider_id, response.latency()).await;
                    return Ok(response);
                }
                Err(e) => {
                    warn!(provider = %provider_id, error = %e, "Request failed, trying next in chain");
                    last_error = e;
                }
            }
        }

        Err(last_error)
    }

    async fn execute_with_retry(&self, provider: &dyn LLMProvider, request: ChatRequest, provider_id: &str) -> Result<ChatResponse, LLMError> {
        let config = provider.config();
        let max_retries = config.retry.max_retries.unwrap_or(3);
        let base_delay = config.retry.base_delay_ms.unwrap_or(1000);
        let max_delay = config.retry.max_delay_ms.unwrap_or(30000);

        let mut last_error = LLMError::Unavailable("Not attempted".into());

        for attempt in 0..=max_retries {
            if attempt > 0 {
                let delay = std::cmp::min(
                    base_delay * (2_u64.pow(attempt - 1)),
                    max_delay
                );
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }

            match provider.chat(request.clone()).await {
                Ok(response) => return Ok(response),
                Err(e) => {
                    last_error = e;
                    // Don't retry on auth errors or invalid requests
                    if matches!(last_error, LLMError::Auth(_) | LLMError::InvalidRequest(_)) {
                        break;
                    }
                }
            }
        }

        Err(last_error)
    }

    async fn select_provider(&self, preferred: &str) -> String {
        // Check if there are multiple providers with the same model capability
        let providers: Vec<String> = self.providers.iter().map(|p| p.key().clone()).collect();

        // If only one provider, use it
        if providers.len() <= 1 {
            return providers.first().cloned().unwrap_or_else(|| preferred.to_string());
        }

        // Check if preferred provider exists and is healthy
        if self.providers.contains_key(preferred) {
            // Use load balancing strategy based on config
            if let Some(provider) = self.providers.get(preferred) {
                match provider.config().load_balance_strategy {
                    LoadBalanceStrategy::RoundRobin => self.select_round_robin(&providers).await,
                    LoadBalanceStrategy::LeastLatency => self.select_least_latency(&providers).await,
                    LoadBalanceStrategy::Random => {
                        let idx = rand::random::<usize>() % providers.len();
                        providers[idx].clone()
                    }
                    LoadBalanceStrategy::None => preferred.to_string(),
                }
            } else {
                preferred.to_string()
            }
        } else {
            preferred.to_string()
        }
    }

    async fn select_round_robin(&self, providers: &[String]) -> String {
        let idx = self.round_robin_index.fetch_add(1, Ordering::Relaxed) % providers.len();
        providers[idx].clone()
    }

    async fn select_least_latency(&self, providers: &[String]) -> String {
        let mut best_provider = providers[0].clone();
        let mut best_latency = Duration::MAX;

        for provider in providers {
            if let Some(history) = self.latency_history.get(provider) {
                if let Some(avg) = history.average() {
                    if avg < best_latency {
                        best_latency = avg;
                        best_provider = provider.clone();
                    }
                }
            }
        }

        best_provider
    }

    async fn check_rate_limit(&self, provider_id: &str) -> bool {
        if let Some(mut limiter) = self.rate_limiters.get_mut(provider_id) {
            limiter.allow()
        } else {
            true // No rate limiter configured
        }
    }

    async fn record_latency(&self, provider_id: &str, latency: Duration) {
        self.latency_history
            .entry(provider_id.to_string())
            .or_insert_with(BoundedLatencyHistory::new)
            .push(latency);
    }

    /// Count tokens with caching
    pub async fn count_tokens_cached(&self, provider_id: &str, messages: &[ChatMessage], model: &str) -> Result<u32, LLMError> {
        let cache_key = format!("{}:{}", provider_id, model);
        let messages_hash = self.hash_messages(messages);

        // Check cache
        {
            let cache = self.token_cache.read().await;
            if let Some(cached) = cache.get(&cache_key, &messages_hash) {
                debug!(provider = %provider_id, "Token count cache hit");
                return Ok(cached);
            }
        }

        // Not in cache, call provider
        let provider = self.get_provider(provider_id)
            .ok_or_else(|| LLMError::ModelNotFound(format!("Provider {} not found", provider_id)))?;

        let count = provider.count_tokens(messages, model).await?;

        // Store in cache
        {
            let mut cache = self.token_cache.write().await;
            cache.insert(cache_key, messages_hash, count);
        }

        Ok(count)
    }

    fn hash_messages(&self, messages: &[ChatMessage]) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        for msg in messages {
            match msg {
                ChatMessage::System { content, .. } => content.hash(&mut hasher),
                ChatMessage::User { content, .. } => content.hash(&mut hasher),
                ChatMessage::Assistant { content, .. } => content.hash(&mut hasher),
                ChatMessage::Tool { content, .. } => content.hash(&mut hasher),
            }
        }
        hasher.finish()
    }

    pub async fn list_providers(&self) -> Vec<ProviderInfo> {
        self.providers.iter().map(|p| ProviderInfo {
            id: p.key().clone(),
            name: p.name().to_string(),
            capabilities: p.capabilities(),
        }).collect()
    }

    pub async fn get_provider_status(&self, provider_id: &str) -> Result<ProviderStatus, LLMError> {
        let provider = self.get_provider(provider_id)
            .ok_or_else(|| LLMError::ModelNotFound(format!("Provider {} not found", provider_id)))?;

        let avg_latency = self.latency_history.get(provider_id).and_then(|h| h.average());

        let rate_limiter_status = self.rate_limiters.get(provider_id).map(|l| RateLimiterStatus {
            requests_remaining: l.requests_remaining(),
            tokens_remaining: l.tokens_remaining(),
            reset_at: l.reset_at(),
        });

        Ok(ProviderStatus {
            id: provider_id.to_string(),
            name: provider.name().to_string(),
            healthy: true, // TODO: Add health check
            avg_latency_ms: avg_latency.map(|d| d.as_millis() as u64),
            rate_limiter: rate_limiter_status,
            models: provider.list_models().await.unwrap_or_default(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub capabilities: ProviderCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub healthy: bool,
    pub avg_latency_ms: Option<u64>,
    pub rate_limiter: Option<RateLimiterStatus>,
    pub models: Vec<ModelInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimiterStatus {
    pub requests_remaining: u32,
    pub tokens_remaining: u32,
    pub reset_at: chrono::DateTime<chrono::Utc>,
}

// Bounded latency history - keeps only last 100 entries using ring buffer
struct BoundedLatencyHistory {
    buffer: [Option<Duration>; 100],
    head: usize,
    count: usize,
}

impl BoundedLatencyHistory {
    fn new() -> Self {
        Self {
            buffer: [None; 100],
            head: 0,
            count: 0,
        }
    }

    fn push(&mut self, latency: Duration) {
        self.buffer[self.head] = Some(latency);
        self.head = (self.head + 1) % 100;
        if self.count < 100 {
            self.count += 1;
        }
    }

    fn average(&self) -> Option<Duration> {
        if self.count == 0 {
            return None;
        }
        let sum: Duration = self.buffer[..self.count].iter()
            .filter_map(|&d| d)
            .sum();
        Some(sum / self.count as u32)
    }
}

// Rate Limiter Implementation - optimized with ring buffers and lazy cleanup
struct RateLimiter {
    requests_per_minute: u32,
    tokens_per_minute: u32,
    // Ring buffers for time windows - fixed size, no allocations after init
    request_window: [Option<Instant>; 1000], // Max 1000 req/min
    token_window: [Option<(Instant, u32)>; 1000], // Max 1000 token entries/min
    request_head: usize,
    request_count: usize,
    token_head: usize,
    token_count: usize,
    last_cleanup: Instant,
}

impl RateLimiter {
    fn new(requests_per_minute: u32, tokens_per_minute: u32) -> Self {
        // Clamp max sizes to array capacity
        let max_requests = requests_per_minute.min(1000) as usize;
        let max_tokens = (tokens_per_minute / 100).max(1).min(1000) as usize; // Rough estimate

        Self {
            requests_per_minute,
            tokens_per_minute,
            request_window: [None; 1000],
            token_window: [None; 1000],
            request_head: 0,
            request_count: 0,
            token_head: 0,
            token_count: 0,
            last_cleanup: Instant::now(),
        }
    }

    fn allow(&mut self) -> bool {
        let now = Instant::now();

        // Periodic cleanup every 10 seconds instead of on every call
        if now.duration_since(self.last_cleanup) > Duration::from_secs(10) {
            self.cleanup(now);
            self.last_cleanup = now;
        }

        // Quick check without full cleanup - count valid entries
        let minute_ago = now - Duration::from_secs(60);
        let valid_requests = self.request_window.iter()
            .take(self.request_count)
            .filter(|&&opt| opt.map_or(false, |t| t > minute_ago))
            .count();

        if valid_requests >= self.requests_per_minute as usize {
            return false;
        }

        // Add new request
        self.request_window[self.request_head] = Some(now);
        self.request_head = (self.request_head + 1) % 1000;
        if self.request_count < 1000 {
            self.request_count += 1;
        }

        true
    }

    fn cleanup(&mut self, now: Instant) {
        let minute_ago = now - Duration::from_secs(60);

        // Compact request window
        let mut write_idx = 0;
        for read_idx in 0..self.request_count {
            if let Some(t) = self.request_window[read_idx] {
                if t > minute_ago {
                    self.request_window[write_idx] = Some(t);
                    write_idx += 1;
                }
            }
        }
        // Clear remaining
        for i in write_idx..self.request_count {
            self.request_window[i] = None;
        }
        self.request_count = write_idx;
        self.request_head = write_idx % 1000;

        // Compact token window
        let mut write_idx = 0;
        for read_idx in 0..self.token_count {
            if let Some((t, _)) = self.token_window[read_idx] {
                if t > minute_ago {
                    self.token_window[write_idx] = self.token_window[read_idx];
                    write_idx += 1;
                }
            }
        }
        for i in write_idx..self.token_count {
            self.token_window[i] = None;
        }
        self.token_count = write_idx;
        self.token_head = write_idx % 1000;
    }

    fn requests_remaining(&self) -> u32 {
        let now = Instant::now();
        let minute_ago = now - Duration::from_secs(60);
        let valid_requests = self.request_window.iter()
            .take(self.request_count)
            .filter(|&&opt| opt.map_or(false, |t| t > minute_ago))
            .count();
        self.requests_per_minute.saturating_sub(valid_requests as u32)
    }

    fn tokens_remaining(&self) -> u32 {
        let now = Instant::now();
        let minute_ago = now - Duration::from_secs(60);
        let used: u32 = self.token_window.iter()
            .take(self.token_count)
            .filter_map(|opt| opt.filter(|(t, _)| *t > minute_ago))
            .map(|(_, t)| t)
            .sum();
        self.tokens_per_minute.saturating_sub(used)
    }

    fn reset_at(&self) -> chrono::DateTime<chrono::Utc> {
        chrono::Utc::now() + chrono::Duration::seconds(60)
    }
}

// Token Cache with proper LRU eviction
struct TokenCache {
    cache: LruCache<String, CacheEntry>,
}

#[derive(Debug, Clone)]
struct CacheEntry {
    messages_hash: u64,
    count: u32,
    created_at: Instant,
}

impl TokenCache {
    fn new(max_size: usize) -> Self {
        let capacity = NonZeroUsize::new(max_size).unwrap_or(NonZeroUsize::new(1000).unwrap());
        Self {
            cache: LruCache::new(capacity),
        }
    }

    fn get(&self, key: &str, messages_hash: &u64) -> Option<u32> {
        self.cache.peek(key).and_then(|entry| {
            if entry.messages_hash == *messages_hash && entry.created_at.elapsed() < Duration::from_secs(3600) {
                Some(entry.count)
            } else {
                None
            }
        })
    }

    fn insert(&mut self, key: String, messages_hash: u64, count: u32) {
        self.cache.put(key, CacheEntry {
            messages_hash,
            count,
            created_at: Instant::now(),
        });
    }
}

impl Default for LlmRouter {
    fn default() -> Self {
        Self::new()
    }
}