//! Порт поискового индекса (фаза 6, шаг 5).
//!
//! Реестр ИИ обходится фильтрами по полям. Репозиторию исследовательских данных
//! нужен полнотекстовый поиск (в версии 1.0 это Manticore): по описаниям,
//! аннотациям, вопросам анкет. В ядре — контракт; реализацию (Manticore,
//! полнотекст Postgres) подключает проект.
//!
//! **Реализаций пока нет — это задел, а не мёртвый код:** потребитель известен
//! (поиск Репозитория 2.0). Пока реализации нет, контракт менять дёшево; после
//! — дорого, поэтому пробелы под задачи Репозитория перечислены в плане
//! переписывания платформы (шаг 5).
//!
//! Индекс здесь СОЗНАТЕЛЬНО обобщён: документ — это идентификатор, вид, заголовок,
//! текст и плоские атрибуты для фильтрации. Что именно индексировать, решает
//! домен: каталог — карточки, репозиторий — исследования и анкеты.
use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::error::ApiResult;

/// Документ для индексации.
#[derive(Clone, Debug)]
pub struct SearchDoc {
    /// Идентификатор в рамках вида (обычно UUID объекта).
    pub id: String,
    /// Вид документа (`object`, `study`, `survey_question`, …) — им же фильтруют.
    pub kind: String,
    pub title: String,
    /// Текст для полнотекстового поиска.
    pub body: String,
    /// Плоские атрибуты для фильтрации (год, тип, подразделение).
    pub attrs: BTreeMap<String, String>,
}

/// Найденный документ.
#[derive(Clone, Debug)]
pub struct SearchHit {
    pub id: String,
    pub kind: String,
    pub score: f32,
    /// Фрагмент с подсветкой, если реализация умеет.
    pub highlight: Option<String>,
}

#[async_trait]
pub trait SearchIndex: Send + Sync {
    /// Добавить/обновить документы (upsert по паре вид+идентификатор).
    async fn index(&self, docs: Vec<SearchDoc>) -> ApiResult<()>;

    /// Убрать документ из индекса.
    async fn remove(&self, kind: &str, id: &str) -> ApiResult<()>;

    /// Поиск. `kind` — ограничение по виду, `attrs` — точные совпадения атрибутов.
    async fn query(
        &self,
        q: &str,
        kind: Option<&str>,
        attrs: &BTreeMap<String, String>,
        limit: usize,
        offset: usize,
    ) -> ApiResult<Vec<SearchHit>>;

    /// Сколько всего найдено (для постраничной навигации).
    async fn total(
        &self,
        q: &str,
        kind: Option<&str>,
        attrs: &BTreeMap<String, String>,
    ) -> ApiResult<usize>;
}

crate::port!(dyn SearchIndex, "SearchIndex");
