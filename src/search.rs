//! Full-text search contract. The indexing module determines which objects to include in the index.
//! A document contains an ID, kind, title, text, and attributes.
//!
//! **Permissions are attributes too.** Visibility is applied IN the query, not to the completed
//! results; otherwise pagination lies—for example, a page showing “10 of 10” might contain only two
//! permitted results. The domain adds access labels to the document (for example
//! `acl: ["public", "role:moderator", "user:i.ivanov"]`) and passes the requester's labels as a
//! filter; any match counts.
use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::error::ApiResult;

/// Document to index.
#[derive(Clone, Debug)]
pub struct SearchDoc {
    /// ID within the kind (usually the object UUID).
    pub id: String,
    /// Document kind for filtering, for example `resource`.
    pub kind: String,
    pub title: String,
    /// Text for full-text search.
    pub body: String,
    /// Attributes for filtering, facets, and sorting.
    ///
    /// An attribute can have multiple values, such as multiple resource labels.
    pub attrs: BTreeMap<String, Vec<String>>,
}

/// Query against the index.
#[derive(Clone, Debug, Default)]
pub struct SearchQuery {
    /// Query string. Empty means filter-only retrieval.
    pub text: String,
    /// Filter by document kind.
    pub kind: Option<String>,
    /// Attribute filters: OR within a key, AND across keys.
    ///
    /// Access is expressed the same way: the requester's labels go under one key, and any match is
    /// sufficient.
    pub filters: BTreeMap<String, Vec<String>>,
    /// Sort order. `None` means relevance.
    pub sort: Option<SearchSort>,
    pub limit: usize,
    pub offset: usize,
}

/// Sort by attribute.
#[derive(Clone, Debug)]
pub struct SearchSort {
    pub field: String,
    /// Descending order (newest or most popular first).
    pub desc: bool,
}

/// The retrieved document.
#[derive(Clone, Debug)]
pub struct SearchHit {
    pub id: String,
    pub kind: String,
    pub score: f32,
    /// The highlighted excerpt, if supported by the implementation.
    pub highlight: Option<String>,
}

/// Results: retrieved documents and total count.
///
/// Return both in one response, not two calls: engines provide the total count with the results,
/// and two requests can diverge during concurrent indexing.
#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub total: usize,
}

/// Facet value and the number of documents that match it.
#[derive(Clone, Debug)]
pub struct FacetValue {
    pub value: String,
    pub count: usize,
}

#[async_trait]
pub trait SearchIndex: Send + Sync {
    /// Add or update documents (upsert by the type and ID pair).
    async fn index(&self, docs: Vec<SearchDoc>) -> ApiResult<()>;

    /// Remove a document from the index.
    async fn remove(&self, kind: &str, id: &str) -> ApiResult<()>;

    /// Remove ALL documents of a type — reindex from scratch.
    ///
    /// Needed after data migration and at an administrator's request: otherwise, documents deleted
    /// from the source remain in the index forever.
    async fn clear(&self, kind: &str) -> ApiResult<()>;

    /// Search results: retrieved documents and total count (for pagination).
    async fn search(&self, q: &SearchQuery) -> ApiResult<SearchResults>;

    /// Count matches by attribute value under the same query conditions.
    ///
    /// Empty by default: an implementation may not support facets, and that is no reason to break
    /// the domain — it can show filters without counts.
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

    /// A simple in-memory index: this is not about performance, but about making the contract's
    /// SEMANTICS executable — a connector implementation must behave the same way.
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

    /// Filter semantics: OR within a key, AND across keys.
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
                "Census",
                &[
                    ("keyword", &["demographics", "migration"]),
                    ("acl", &["public"]),
                ],
            ),
            doc(
                "2",
                "Student survey",
                &[("keyword", &["education"]), ("acl", &["role:moderator"])],
            ),
        ])
        .await?;

        // Each keyword must match separately.
        let r = idx.search(&query(&[("keyword", &["migration"])])).await?;
        assert_eq!(r.total, 1, "document is found by the second keyword");
        assert_eq!(r.hits[0].id, "1");

        // OR within a key.
        let r = idx
            .search(&query(&[("keyword", &["migration", "education"])]))
            .await?;
        assert_eq!(r.total, 2, "any of the key's values is accepted");

        // AND across keys: access is filtered in the QUERY, not after results are returned.
        let r = idx
            .search(&query(&[
                ("keyword", &["migration", "education"]),
                ("acl", &["public"]),
            ]))
            .await?;
        assert_eq!(r.total, 1, "guest can only see public items");
        assert_eq!(r.hits[0].id, "1");
        Ok(())
    }

    #[tokio::test]
    async fn facets_count_values_under_same_conditions() -> anyhow::Result<()> {
        let idx = MemIndex::default();
        idx.index(vec![
            doc("1", "A", &[("data_type", &["survey"])]),
            doc("2", "B", &[("data_type", &["survey"])]),
            doc("3", "C", &[("data_type", &["register"])]),
        ])
        .await?;

        let f = idx.facets(&query(&[]), &["data_type".to_string()]).await?;
        let vals = &f["data_type"];
        assert_eq!(vals.len(), 2, "two different attribute values");
        let survey = vals
            .iter()
            .find(|v| v.value == "survey")
            .context("no value for filter “survey”")?;
        assert_eq!(survey.count, 2, "counter for filter value");
        Ok(())
    }

    #[tokio::test]
    async fn clear_removes_whole_kind_for_reindex() -> ApiResult<()> {
        let idx = MemIndex::default();
        idx.index(vec![doc("1", "A", &[]), doc("2", "B", &[])])
            .await?;
        idx.clear("study").await?;
        assert_eq!(
            idx.search(&query(&[])).await?.total,
            0,
            "reindexing starts from a clean state"
        );
        Ok(())
    }
}
