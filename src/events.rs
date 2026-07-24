//! Шина событий для live-updates (SSE).
//!
//! SSE-подписчики всегда читают из локального broadcast. Источник событий:
//! - **single-instance** (без `REDIS_URL`): `publish` пишет прямо в локальный broadcast;
//! - **multi-instance/autoscaling** (`REDIS_URL` задан): `publish` шлёт в Redis
//!   pub/sub, а фоновый подписчик в каждом поде переносит сообщения из Redis в
//!   локальный broadcast. Так события одного пода доходят до SSE-клиентов всех подов.
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use uuid::Uuid;

const CHANNEL: &str = "registry_events";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// Тип события: object.created, version.status, …
    pub kind: String,
    pub object_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<Uuid>,
    pub code: String,
    pub message: String,
    pub actor: String,
    pub occurred_at: String,
    /// Кому персональное уведомление — по ролям (например, ["moderator","admin"]).
    #[serde(default)]
    pub audience_roles: Vec<String>,
    /// Кому персональное уведомление — по логинам (владельцы объекта).
    #[serde(default)]
    pub audience_users: Vec<String>,
}

impl Event {
    /// Конструктор для live-обновления без персональной адресации.
    pub fn broadcast(
        kind: &str,
        object_id: Uuid,
        code: String,
        message: String,
        actor: String,
        occurred_at: String,
    ) -> Self {
        Event {
            kind: kind.into(),
            object_id,
            version_id: None,
            code,
            message,
            actor,
            occurred_at,
            audience_roles: vec![],
            audience_users: vec![],
        }
    }

    /// Событие про админскую сущность (пользователь, настройки, справочник) —
    /// объекта каталога у него нет, поэтому `object_id` = nil. `subject` кладём
    /// в `code`: для `user.changed` это ЛОГИН затронутого пользователя (фронт по
    /// нему перечитывает `/me`, если сменили роль текущему), для настроек/
    /// справочников — метка сущности. Различается по `kind`.
    pub fn admin(kind: &str, subject: String, actor: String, occurred_at: String) -> Self {
        Event {
            kind: kind.into(),
            object_id: Uuid::nil(),
            version_id: None,
            code: subject,
            message: String::new(),
            actor,
            occurred_at,
            audience_roles: vec![],
            audience_users: vec![],
        }
    }
}

static LOCAL: OnceLock<broadcast::Sender<Event>> = OnceLock::new();
/// Публикующее соединение Redis (если включён multi-instance режим).
static REDIS_PUB: OnceLock<Option<redis::aio::MultiplexedConnection>> = OnceLock::new();

/// Инициализация шины. При `redis_url` — подключает Redis pub/sub и запускает
/// фоновый перенос Redis → локальный broadcast.
pub async fn init(redis_url: Option<&str>) {
    let (tx, _rx) = broadcast::channel(256);
    let _ = LOCAL.set(tx);

    let conn = match redis_url {
        Some(url) => match connect_redis(url).await {
            Ok(c) => {
                tracing::info!("event bus: Redis pub/sub (multi-instance)");
                Some(c)
            }
            Err(e) => {
                tracing::error!("Redis unavailable ({e}); event bus in single-instance mode");
                None
            }
        },
        None => {
            tracing::info!("event bus: in-process (single-instance)");
            None
        }
    };
    let _ = REDIS_PUB.set(conn);
}

async fn connect_redis(url: &str) -> redis::RedisResult<redis::aio::MultiplexedConnection> {
    let client = redis::Client::open(url)?;
    let pub_conn = client.get_multiplexed_async_connection().await?;
    // Фоновый подписчик: Redis → локальный broadcast.
    let sub_client = client.clone();
    tokio::spawn(async move {
        loop {
            match bridge(&sub_client).await {
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!("Redis subscriber dropped ({e}), reconnecting in 2s");
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
        }
    });
    Ok(pub_conn)
}

async fn bridge(client: &redis::Client) -> redis::RedisResult<()> {
    let mut pubsub = client.get_async_pubsub().await?;
    pubsub.subscribe(CHANNEL).await?;
    let mut stream = pubsub.on_message();
    while let Some(msg) = stream.next().await {
        if let Ok(payload) = msg.get_payload::<String>()
            && let Ok(ev) = serde_json::from_str::<Event>(&payload)
            && let Some(tx) = LOCAL.get()
        {
            let _ = tx.send(ev);
        }
    }
    Ok(())
}

/// Публикация события. Вызывается из синхронного контекста обработчиков.
pub fn publish(e: Event) {
    match REDIS_PUB.get() {
        Some(Some(conn)) => {
            // multi-instance: в Redis (фоновая задача), оттуда вернётся в каждый под
            let mut c = conn.clone();
            tokio::spawn(async move {
                if let Ok(payload) = serde_json::to_string(&e) {
                    let _: redis::RedisResult<()> = redis::cmd("PUBLISH")
                        .arg(CHANNEL)
                        .arg(payload)
                        .query_async(&mut c)
                        .await;
                }
            });
        }
        _ => {
            // single-instance: прямо в локальный broadcast
            if let Some(tx) = LOCAL.get() {
                let _ = tx.send(e);
            }
        }
    }
}

pub fn subscribe() -> broadcast::Receiver<Event> {
    LOCAL
        .get()
        .expect("шина событий не инициализирована")
        .subscribe()
}

// ── Материализация уведомлений за швом (фаза 4, шаг 6) ───────────────────────
//
// `publish` — это live-updates (SSE). Отдельно от неё событие превращается в
// ПЕРСОНАЛЬНЫЕ уведомления (in-app + email): раскрытие адресатов завязано на
// справочник учёток, настройки и почту — всё продуктовое. Поэтому каталог зовёт
// [`notify`], а конкретную реализацию продукт регистрирует при старте
// ([`set_notifier`]). Не зарегистрирован — вызовно-оп.

type NotifyFuture<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>>;

/// Обработчик материализации: (состояние, событие, логин инициатора) → работа.
pub type Notifier =
    Box<dyn for<'a> Fn(&'a crate::AppState, &'a Event, &'a str) -> NotifyFuture<'a> + Send + Sync>;

static NOTIFIER: OnceLock<Notifier> = OnceLock::new();

/// Зарегистрировать материализацию уведомлений (один раз при старте).
pub fn set_notifier(f: Notifier) {
    let _ = NOTIFIER.set(f);
}

/// Материализовать событие в уведомления адресатам (no-op без регистрации).
pub async fn notify(state: &crate::AppState, ev: &Event, actor_sub: &str) {
    if let Some(f) = NOTIFIER.get() {
        f(state, ev, actor_sub).await;
    }
}
