//! Event bus for live updates (SSE).
//!
//! SSE subscribers always read from the local broadcast channel. Event source:
//! - **single-instance** (no `REDIS_URL`): `publish` writes directly to the local broadcast
//!   channel;
//! - **multi-instance/autoscaling** (`REDIS_URL` is set): `publish` sends to Redis
//!   pub/sub, and a background subscriber in each pod forwards messages from Redis to the local
//!   broadcast channel. This delivers events from one pod to SSE clients on all pods.

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// One ID across all replicas, regardless of recipient count.
    #[serde(default = "Uuid::new_v4")]
    pub event_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<EventOrigin>,
    /// Event type: object.created, version.status, …
    pub kind: String,
    pub object_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<Uuid>,
    pub code: String,
    pub message: String,
    pub actor: String,
    pub occurred_at: String,
    /// Recipients of a personal notification, by role (for example, ["moderator","admin"]).
    #[serde(default)]
    pub audience_roles: Vec<String>,
    /// Recipients of a personal notification, by login (object owners).
    #[serde(default)]
    pub audience_users: Vec<String>,
    /// WHAT exactly happened inside the object: a forum message, a discussion entry. `object_id`
    /// points to the container (channel, task), which used to take the person to the end of the
    /// conversation to search for the relevant item. The anchor takes them directly to the place
    /// they were invited to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventOrigin {
    pub source: String,
    pub instance: Option<Uuid>,
    pub topic: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_uid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_group: Option<String>,
}

/// Object and version permissions are determined by the data owner, including on redelivery.
#[async_trait::async_trait]
pub trait LiveObjectAccess: Send + Sync {
    async fn visible(
        &self,
        user: &crate::domain::access::AuthUser,
        object: Uuid,
        version: Option<Uuid>,
    ) -> crate::error::ApiResult<bool>;
}
crate::port!(dyn LiveObjectAccess, "LiveObjectAccess");

/// Local control signal: subscribers must discard cursors from before a bridge interruption.
pub const LIVE_GAP: &str = "svod.live-gap";

impl Event {
    /// Builder for a live update without personal addressing.
    pub fn broadcast(
        kind: &str,
        object_id: Uuid,
        code: String,
        message: String,
        actor: String,
        occurred_at: String,
    ) -> Self {
        Event {
            event_id: Uuid::new_v4(),
            origin: None,
            kind: kind.into(),
            object_id,
            version_id: None,
            code,
            message,
            actor,
            occurred_at,
            audience_roles: vec![],
            audience_users: vec![],
            anchor: None,
        }
    }

    /// An event about an admin entity (user, settings, catalog) has no catalog object, so
    /// `object_id` = nil. Store `subject` in `code`: for `user.changed`, this is the affected
    /// user's LOGIN (the frontend rereads `/me` if the current user's role changed); for
    /// settings/catalog entries, it is the entity label. Distinguish them by `kind`.
    pub fn admin(kind: &str, subject: String, actor: String, occurred_at: String) -> Self {
        Event {
            event_id: Uuid::new_v4(),
            origin: None,
            kind: kind.into(),
            object_id: Uuid::nil(),
            version_id: None,
            code: subject,
            message: String::new(),
            actor,
            occurred_at,
            audience_roles: vec![],
            audience_users: vec![],
            anchor: None,
        }
    }
}

/// Application event bus: live updates (SSE) and notification materialization.
///
/// The core defines the contract, not the transport: local broadcast and Redis pub/sub are one
/// implementation (the `eventbus` plugin). It used to live here, causing the Redis client to be
/// compiled into every project on the platform, even those running only one instance with no Redis.
pub trait EventBus: Send + Sync {
    /// Private publications use the durable router and never go to SSE.
    fn router(&self) -> &dyn EventRouter;

    /// Publish an event (live updates).
    fn publish(&self, e: Event);

    /// Subscribe to the event stream.
    fn subscribe(&self) -> broadcast::Receiver<Event>;

    /// Register event materialization as personal notifications.
    ///
    /// `publish` is for live updates; personal notifications are addressed separately, and the
    /// notification plugin handles them.
    fn set_notifier(&self, f: Notifier);

    /// Materialize an event into notifications for its recipients.
    fn notify<'a>(&'a self, ev: &'a Event, actor_sub: &'a str) -> NotifyFuture<'a>;
}

crate::port!(dyn EventBus, "EventBus");

/// Publish an event to the application bus (if there is no bus, do nothing silently).
pub fn publish(p: &crate::AppState, e: Event) {
    if let Some(bus) = p.get::<dyn EventBus>() {
        bus.publish(e);
    }
}

/// Materialize notifications in the application.
pub async fn notify(p: &crate::AppState, ev: &Event, actor_sub: &str) {
    if let Some(bus) = p.get::<dyn EventBus>() {
        bus.notify(ev, actor_sub).await;
    }
}

pub type NotifyFuture<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>>;

/// Materialization handler: (event, initiator login) → work.
pub type Notifier = Box<dyn for<'a> Fn(&'a Event, &'a str) -> NotifyFuture<'a> + Send + Sync>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Publication {
    pub source: String,
    /// None identifies a static publisher; dynamic installations always have a UUID.
    pub instance: Option<Uuid>,
    pub topic: String,
    pub version: u32,
    pub payload: serde_json::Value,
    pub key: Option<String>,
    pub depth: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
pub struct EventTarget {
    pub id: String,
    pub instance: Option<Uuid>,
    pub handler: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, utoipa::ToSchema)]
pub struct EventDefinition {
    pub source: String,
    pub instance: Option<Uuid>,
    pub topic: String,
    pub version: u32,
    pub schema: serde_json::Value,
}

#[async_trait::async_trait]
pub trait EventModule: Send + Sync {
    fn name(&self) -> &'static str;

    fn definitions(&self, _state: &crate::AppState) -> Vec<EventDefinition> {
        Vec::new()
    }

    fn has_origin(&self, state: &crate::AppState, origin: &EventOrigin) -> bool {
        self.definitions(state)
            .iter()
            .any(|d| d.matches_origin(origin))
    }

    fn definition(&self, state: &crate::AppState, event: &Publication) -> Option<EventDefinition> {
        self.definitions(state)
            .into_iter()
            .find(|d| d.matches(event))
    }

    async fn targets(
        &self,
        state: &crate::AppState,
        event: &Publication,
    ) -> crate::error::ApiResult<Vec<EventTarget>>;

    /// A successful return acknowledges this target only. Retries reuse `id`.
    async fn deliver(
        &self,
        state: &crate::AppState,
        id: Uuid,
        event: &Publication,
        target: &EventTarget,
    ) -> anyhow::Result<()>;
}

#[async_trait::async_trait]
pub trait EventRouter: Send + Sync {
    fn declare(&self, definition: EventDefinition);
    fn register(&self, module: std::sync::Arc<dyn EventModule>);
    fn definitions(&self, state: &crate::AppState) -> Vec<EventDefinition>;
    fn has_origin(&self, state: &crate::AppState, origin: &EventOrigin) -> bool {
        self.definitions(state)
            .iter()
            .any(|d| d.matches_origin(origin))
    }
    async fn publish(
        &self,
        state: &crate::AppState,
        event: Publication,
    ) -> crate::error::ApiResult<(Uuid, bool)>;
}

impl EventDefinition {
    pub fn matches_origin(&self, origin: &EventOrigin) -> bool {
        self.source == origin.source
            && self.instance == origin.instance
            && self.topic == origin.topic
            && self.version == origin.version
    }

    pub fn matches(&self, event: &Publication) -> bool {
        self.source == event.source
            && self.instance == event.instance
            && self.topic == event.topic
            && self.version == event.version
    }
}

/// A static publisher owns its schema. Only the explicitly selected payload goes to subscribers.
pub struct SystemTopic {
    pub source: &'static str,
    pub topic: &'static str,
    pub version: u32,
}

impl SystemTopic {
    pub fn declare(&self, state: &crate::AppState, schema: impl FnOnce() -> serde_json::Value) {
        if let Some(bus) = state.get::<dyn EventBus>() {
            bus.router().declare(EventDefinition {
                source: self.source.into(),
                instance: None,
                topic: self.topic.into(),
                version: self.version,
                schema: schema(),
            });
        }
    }

    pub async fn emit(
        &self,
        state: &crate::AppState,
        key: Option<String>,
        payload: serde_json::Value,
    ) -> crate::error::ApiResult<Option<Uuid>> {
        let Some(bus) = state.get::<dyn EventBus>() else {
            return Ok(None);
        };
        let (id, _) = bus
            .router()
            .publish(
                state,
                Publication {
                    source: self.source.into(),
                    instance: None,
                    topic: self.topic.into(),
                    version: self.version,
                    key,
                    payload,
                    depth: 0,
                },
            )
            .await?;
        Ok(Some(id))
    }
}
