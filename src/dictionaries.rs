//! Приём значений справочников из внешних источников.
//!
//! Источник передаёт значения через этот порт и не зависит от реализации хранилища.
use async_trait::async_trait;

use crate::error::ApiResult;

#[async_trait]
pub trait Dictionaries: Send + Sync {
    /// Известен ли установке такой вид справочника.
    ///
    /// Неизвестный вид — не ошибка приёмника: состав справочников решает тот,
    /// кто их держит, а внешняя система может прислать что угодно.
    fn knows_kind(&self, kind: &str) -> bool;

    /// В какой вид справочника проецируется тип сообщения внешней системы.
    ///
    /// `None` — сопоставление не объявлено, и приёмник решает сам (обычно —
    /// по встроенным правилам). Сопоставление принадлежит установке, а не коду
    /// приёмника: состав справочников у каждого продукта свой.
    fn kind_for_source_type(&self, _source_type: &str) -> Option<String> {
        None
    }

    /// Принять или обновить запись внешнего источника.
    ///
    /// `external_id` — идентификатор записи в системе-источнике: по нему
    /// значение опознаётся при переименовании.
    async fn upsert_external(
        &self,
        kind: &str,
        value: &str,
        label: &str,
        label_en: Option<String>,
        external_id: Option<String>,
        active: bool,
    ) -> ApiResult<()>;

    /// Удалить ВНЕШНЮЮ запись по идентификатору источника либо по значению.
    /// Локальные записи не трогает. `true` — если что-то удалено.
    async fn delete_external(
        &self,
        kind: &str,
        external_id: Option<&str>,
        value: Option<&str>,
    ) -> ApiResult<bool>;
}

crate::port!(dyn Dictionaries, "Dictionaries");
