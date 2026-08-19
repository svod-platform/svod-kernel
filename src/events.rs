//! Шина событий для live-updates (SSE).
//!
//! SSE-подписчики всегда читают из локального broadcast. Источник событий:
//! - **single-instance** (без `REDIS_URL`): `publish` пишет прямо в локальный broadcast;
//! - **multi-instance/autoscaling** (`REDIS_URL` задан): `publish` шлёт в Redis
//!   pub/sub, а фоновый подписчик в каждом поде переносит сообщения из Redis в
//!   локальный broadcast. Так события одного пода доходят до SSE-клиентов всех подов.

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use uuid::Uuid;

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
    /// ЧТО именно произошло внутри объекта: сообщение форума, запись обсуждения.
    /// `object_id` указывает на контейнер (канал, задачу), и по нему человек
    /// попадал в конец переписки и искал нужное глазами. Якорь позволяет
    /// привести его ровно туда, куда звали.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Uuid>,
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
            anchor: None,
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
            anchor: None,
        }
    }
}

/// Шина событий приложения: живые обновления (SSE) и материализация
/// уведомлений.
///
/// Ядро описывает контракт, но не транспорт: локальный broadcast и Redis
/// pub/sub — одна из реализаций (плагин `eventbus`). Раньше она лежала здесь, и
/// redis-клиент компилировался в любом проекте платформы, даже там, где под
/// один и никакого Redis нет.
pub trait EventBus: Send + Sync {
    /// Опубликовать событие (живые обновления).
    fn publish(&self, e: Event);

    /// Подписаться на поток событий.
    fn subscribe(&self) -> broadcast::Receiver<Event>;

    /// Зарегистрировать материализацию события в персональные уведомления.
    ///
    /// `publish` — это live-updates; персональные уведомления адресуются
    /// отдельно, и знает про них плагин уведомлений.
    fn set_notifier(&self, f: Notifier);

    /// Материализовать событие в уведомления адресатам.
    fn notify<'a>(&'a self, ev: &'a Event, actor_sub: &'a str) -> NotifyFuture<'a>;
}

crate::port!(dyn EventBus, "EventBus");

/// Опубликовать событие в шине приложения (без шины — молча ничего).
pub fn publish(p: &crate::AppState, e: Event) {
    if let Some(bus) = p.get::<dyn EventBus>() {
        bus.publish(e);
    }
}

/// Материализовать уведомления в приложении.
pub async fn notify(p: &crate::AppState, ev: &Event, actor_sub: &str) {
    if let Some(bus) = p.get::<dyn EventBus>() {
        bus.notify(ev, actor_sub).await;
    }
}

pub type NotifyFuture<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>>;

/// Обработчик материализации: (событие, логин инициатора) → работа.
pub type Notifier = Box<dyn for<'a> Fn(&'a Event, &'a str) -> NotifyFuture<'a> + Send + Sync>;
