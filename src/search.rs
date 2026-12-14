//! Порт поискового индекса.
//!
//! Реестр ИИ обходится фильтрами по полям. Репозиторию исследовательских данных
//! нужен полнотекстовый поиск: по описаниям, аннотациям, вопросам анкет. В ядре
//! — контракт; реализацию подключает проект плагином-коннектором.
//!
//! **Реализаций пока нет — это задел, а не мёртвый код:** потребитель известен
//! (поиск Репозитория 2.0, его решение 0003 — коннектор к Meilisearch).
//! Контракт правился под ЕГО задачи, пока это бесплатно: с появлением первой
//! реализации каждая правка ломает чужой код.
//!
//! Индекс сознательно обобщён: документ — это идентификатор, вид, заголовок,
//! текст и атрибуты. Что индексировать, решает домен: каталог — карточки,
//! Репозиторий — исследования и вопросы анкет.
//!
//! **Права — тоже атрибут.** Видимость применяется В запросе, а не к готовой
//! выдаче: иначе постраничная навигация врёт — на странице «10 из 10» может
//! остаться два разрешённых. Домен кладёт в документ метки доступа (например
//! `acl: ["public", "role:moderator", "user:i.ivanov"]`), а метки спрашивающего
//! передаёт фильтром; засчитывается совпадение любой.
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
    /// Атрибуты для фильтрации, фасетов и сортировки.
    ///
    /// Значений у атрибута может быть НЕСКОЛЬКО: у исследования в боевой базе
    /// 1.0 в среднем 10.6 ключевых слов, плюс несколько городов, стран и
    /// тематик. С одним значением на ключ фильтр «по ключевому слову» не
    /// выражается вовсе.
    pub attrs: BTreeMap<String, Vec<String>>,
}

/// Запрос к индексу.
#[derive(Clone, Debug, Default)]
pub struct SearchQuery {
    /// Строка запроса. Пустая — просто выборка по фильтрам.
    pub text: String,
    /// Ограничение по виду документа.
    pub kind: Option<String>,
    /// Фильтры по атрибутам: внутри ключа — ИЛИ, между ключами — И.
    ///
    /// Этим же выражается доступ: метки спрашивающего идут одним ключом, и
    /// достаточно совпадения любой.
    pub filters: BTreeMap<String, Vec<String>>,
    /// Порядок выдачи. `None` — по релевантности.
    pub sort: Option<SearchSort>,
    pub limit: usize,
    pub offset: usize,
}

/// Сортировка по атрибуту (1.0 сортирует по дате публикации и просмотрам).
#[derive(Clone, Debug)]
pub struct SearchSort {
    pub field: String,
    /// По убыванию (свежие или популярные сначала).
    pub desc: bool,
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

/// Выдача: найденное и сколько всего.
///
/// Одним ответом, а не двумя вызовами: движки отдают общее число вместе с
/// результатами, а два запроса расходятся при параллельной индексации.
#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub total: usize,
}

/// Значение фасета и сколько документов ему соответствует.
#[derive(Clone, Debug)]
pub struct FacetValue {
    pub value: String,
    pub count: usize,
}

#[async_trait]
pub trait SearchIndex: Send + Sync {
    /// Добавить/обновить документы (upsert по паре вид+идентификатор).
    async fn index(&self, docs: Vec<SearchDoc>) -> ApiResult<()>;

    /// Убрать документ из индекса.
    async fn remove(&self, kind: &str, id: &str) -> ApiResult<()>;

    /// Убрать ВСЕ документы вида — переиндексация с нуля.
    ///
    /// Нужна после переноса данных и по требованию администратора: без неё
    /// удалённые в источнике документы остаются в индексе навсегда.
    async fn clear(&self, kind: &str) -> ApiResult<()>;

    /// Поиск: найденное и общее число (для постраничной навигации).
    async fn search(&self, q: &SearchQuery) -> ApiResult<SearchResults>;

    /// Счётчики по значениям указанных атрибутов при тех же условиях запроса —
    /// витрина показывает их у фильтров («тип данных: опрос (231)»).
    ///
    /// По умолчанию пусто: реализация может не уметь фасеты, и это не повод
    /// ломать домен — он покажет фильтры без чисел.
    async fn facets(
        &self,
        _q: &SearchQuery,
        _fields: &[String],
    ) -> ApiResult<BTreeMap<String, Vec<FacetValue>>> {
        Ok(BTreeMap::new())
    }
}

crate::port!(dyn SearchIndex, "SearchIndex");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::internal;
    use anyhow::Context;
    use std::sync::RwLock;

    /// Простейший индекс в памяти: он не про производительность, а про то,
    /// чтобы СЕМАНТИКА контракта была записана исполняемо — реализация
    /// коннектора должна вести себя так же.
    #[derive(Default)]
    struct MemIndex(RwLock<Vec<SearchDoc>>);

    #[async_trait]
    impl SearchIndex for MemIndex {
        async fn index(&self, docs: Vec<SearchDoc>) -> ApiResult<()> {
            let mut g = self.0.write().map_err(internal)?;
            for d in docs {
                g.retain(|x| !(x.kind == d.kind && x.id == d.id)); // upsert
                g.push(d);
            }
            Ok(())
        }

        async fn remove(&self, kind: &str, id: &str) -> ApiResult<()> {
            self.0
                .write()
                .map_err(internal)?
                .retain(|x| !(x.kind == kind && x.id == id));
            Ok(())
        }

        async fn clear(&self, kind: &str) -> ApiResult<()> {
            self.0.write().map_err(internal)?.retain(|x| x.kind != kind);
            Ok(())
        }

        async fn search(&self, q: &SearchQuery) -> ApiResult<SearchResults> {
            let g = self.0.read().map_err(internal)?;
            let mut hits: Vec<&SearchDoc> = g.iter().filter(|d| matches(d, q)).collect();
            if let Some(sort) = &q.sort {
                hits.sort_by(|a, b| {
                    let key =
                        |d: &SearchDoc| d.attrs.get(&sort.field).and_then(|v| v.first().cloned());
                    if sort.desc {
                        key(b).cmp(&key(a))
                    } else {
                        key(a).cmp(&key(b))
                    }
                });
            }
            let total = hits.len();
            Ok(SearchResults {
                hits: hits
                    .into_iter()
                    .skip(q.offset)
                    .take(if q.limit == 0 { total } else { q.limit })
                    .map(|d| SearchHit {
                        id: d.id.clone(),
                        kind: d.kind.clone(),
                        score: 1.0,
                        highlight: None,
                    })
                    .collect(),
                total,
            })
        }

        async fn facets(
            &self,
            q: &SearchQuery,
            fields: &[String],
        ) -> ApiResult<BTreeMap<String, Vec<FacetValue>>> {
            let g = self.0.read().map_err(internal)?;
            let mut out: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
            for d in g.iter().filter(|d| matches(d, q)) {
                for f in fields {
                    for v in d.attrs.get(f).into_iter().flatten() {
                        *out.entry(f.clone())
                            .or_default()
                            .entry(v.clone())
                            .or_insert(0) += 1;
                    }
                }
            }
            Ok(out
                .into_iter()
                .map(|(f, vals)| {
                    (
                        f,
                        vals.into_iter()
                            .map(|(value, count)| FacetValue { value, count })
                            .collect(),
                    )
                })
                .collect())
        }
    }

    /// Семантика фильтров: внутри ключа — ИЛИ, между ключами — И.
    fn matches(d: &SearchDoc, q: &SearchQuery) -> bool {
        if let Some(k) = &q.kind
            && &d.kind != k
        {
            return false;
        }
        if !q.text.is_empty()
            && !d.title.to_lowercase().contains(&q.text.to_lowercase())
            && !d.body.to_lowercase().contains(&q.text.to_lowercase())
        {
            return false;
        }
        q.filters.iter().all(|(key, allowed)| {
            d.attrs
                .get(key)
                .is_some_and(|have| have.iter().any(|v| allowed.contains(v)))
        })
    }

    fn doc(id: &str, title: &str, attrs: &[(&str, &[&str])]) -> SearchDoc {
        SearchDoc {
            id: id.into(),
            kind: "study".into(),
            title: title.into(),
            body: String::new(),
            attrs: attrs
                .iter()
                .map(|(k, vs)| (k.to_string(), vs.iter().map(|v| v.to_string()).collect()))
                .collect(),
        }
    }

    fn query(filters: &[(&str, &[&str])]) -> SearchQuery {
        SearchQuery {
            kind: Some("study".into()),
            filters: filters
                .iter()
                .map(|(k, vs)| (k.to_string(), vs.iter().map(|v| v.to_string()).collect()))
                .collect(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn multi_valued_attributes_and_filter_semantics() -> ApiResult<()> {
        let idx = MemIndex::default();
        idx.index(vec![
            doc(
                "1",
                "Перепись",
                &[
                    ("keyword", &["демография", "миграция"]),
                    ("acl", &["public"]),
                ],
            ),
            doc(
                "2",
                "Опрос студентов",
                &[("keyword", &["образование"]), ("acl", &["role:moderator"])],
            ),
        ])
        .await?;

        // У исследования НЕСКОЛЬКО ключевых слов — каждое ищется.
        let r = idx.search(&query(&[("keyword", &["миграция"])])).await?;
        assert_eq!(r.total, 1, "документ находится по второму ключевому слову");
        assert_eq!(r.hits[0].id, "1");

        // Внутри ключа — ИЛИ.
        let r = idx
            .search(&query(&[("keyword", &["миграция", "образование"])]))
            .await?;
        assert_eq!(r.total, 2, "любое из значений ключа подходит");

        // Между ключами — И: доступ отсекает в ЗАПРОСЕ, а не после выдачи.
        let r = idx
            .search(&query(&[
                ("keyword", &["миграция", "образование"]),
                ("acl", &["public"]),
            ]))
            .await?;
        assert_eq!(r.total, 1, "гость видит только публичное");
        assert_eq!(r.hits[0].id, "1");
        Ok(())
    }

    #[tokio::test]
    async fn facets_count_values_under_same_conditions() -> anyhow::Result<()> {
        let idx = MemIndex::default();
        idx.index(vec![
            doc("1", "А", &[("data_type", &["survey"])]),
            doc("2", "Б", &[("data_type", &["survey"])]),
            doc("3", "В", &[("data_type", &["register"])]),
        ])
        .await?;

        let f = idx.facets(&query(&[]), &["data_type".to_string()]).await?;
        let vals = &f["data_type"];
        assert_eq!(vals.len(), 2, "два разных значения атрибута");
        let survey = vals
            .iter()
            .find(|v| v.value == "survey")
            .context("нет значения фильтра «survey»")?;
        assert_eq!(survey.count, 2, "счётчик у значения фильтра");
        Ok(())
    }

    #[tokio::test]
    async fn clear_removes_whole_kind_for_reindex() -> ApiResult<()> {
        let idx = MemIndex::default();
        idx.index(vec![doc("1", "А", &[]), doc("2", "Б", &[])])
            .await?;
        idx.clear("study").await?;
        assert_eq!(
            idx.search(&query(&[])).await?.total,
            0,
            "переиндексация начинается с чистого вида"
        );
        Ok(())
    }
}
