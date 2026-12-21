//! Порт очереди работ: сделать позже и повторить, если не вышло.
//!
//! Зачем. Сейчас отложенная работа делается через `tokio::spawn` + `warn!` при
//! ошибке. Это «выстрелил и забыл»: письмо не ушло — строчка в журнале, которую
//! никто не читает, а человек не получил напоминание. Перезапуск процесса
//! теряет всё, что было в полёте.
//!
//! Очередь отличается от шины ровно этим. Шина ([`crate::events`]) сообщает
//! факт многим слушателям и ничего не гарантирует конкретному. Очередь отдаёт
//! ОДНО задание ОДНОМУ исполнителю и следит, чтобы оно было выполнено: не
//! вышло — повторит, не вышло N раз — отложит и покажет.
//!
//! Разделение важно, потому что соблазн накрыть их одним интерфейсом велик, а
//! общего у них — только «передать байты». Всё остальное расходится: у шины
//! подписчики и история, у очереди попытки и единственный исполнитель.
//!
//! Как пользуются. Плагин при старте объявляет обработчик своего вида работ, а
//! в месте, где раньше стоял `spawn`, ставит [`enqueue`]. Плагин очереди
//! подключён — работа переживёт перезапуск и получит повторы; не подключён —
//! выполнится тут же, как и раньше. Знать об этом вызывающему не нужно.
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use diesel_async::AsyncPgConnection;

use crate::error::ApiResult;

/// Что делать с заданием. Возвращает ошибку — значит будет повтор.
pub type JobHandler =
    Arc<dyn Fn(Vec<u8>) -> Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>> + Send + Sync>;

#[async_trait]
pub trait JobQueue: Send + Sync {
    /// Поставить задание в очередь. Возврат `Ok` означает «принято к
    /// исполнению», а не «выполнено».
    async fn enqueue(&self, kind: &str, payload: Vec<u8>) -> ApiResult<()>;

    /// Insert a job using the caller's PostgreSQL transaction without committing it.
    async fn enqueue_in_transaction(
        &self,
        conn: &mut AsyncPgConnection,
        kind: &str,
        payload: Vec<u8>,
    ) -> ApiResult<()>;

    /// Wake a worker after the caller has committed transactional jobs.
    fn wake_after_commit(&self);

    /// Объявить, кто исполняет этот вид работ. Зовётся при старте.
    ///
    /// Без обработчика задания копятся: очередь их примет, но выполнить будет
    /// некому. Это заметно в журнале — молча они не пропадают.
    fn register(&self, kind: &'static str, handler: JobHandler);
}

crate::port!(dyn JobQueue, "JobQueue");

/// Поставить в очередь, а если очереди нет — выполнить прямо сейчас.
///
/// Запасной путь именно такой, а не «тихо потерять»: продукт без плагина
/// очереди должен работать как раньше, а не хуже.
pub async fn enqueue<F, Fut>(platform: &crate::AppState, kind: &str, payload: Vec<u8>, inline: F)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
{
    if let Some(q) = platform.get::<dyn JobQueue>() {
        match q.enqueue(kind, payload).await {
            Ok(()) => return,
            // Очередь есть, но принять не смогла (упала база). Делаем сами —
            // это лучше, чем потерять работу из-за посредника.
            Err(e) => tracing::warn!("очередь не приняла {kind}: {e}; выполняю сразу"),
        }
    }
    if let Err(e) = inline().await {
        tracing::warn!("{kind}: {e}");
    }
}
