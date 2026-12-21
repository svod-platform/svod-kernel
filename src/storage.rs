//! Ручка хранилища: то, что хост передаёт плагину, чтобы тот принёс СВОИ
//! реализации портов.
//!
//! **Что здесь исправляется.** Раньше в оболочке продукта жил один тип
//! `PgRepo`, реализующий все тринадцать портов восьми разных плагинов, и
//! трейт-агрегат `FullStore`, перечисляющий их списком. Это значит: чтобы
//! добавить плагин со своими таблицами, надо было править ЧУЖОЙ файл в хосте —
//! ровно та связность, ради устранения которой затевалась платформа. Продукт,
//! которому не нужен MDM, всё равно тащил его строки и запросы.
//!
//! Теперь хост открывает хранилище и раздаёт ручку, а таблицы, строки, запросы
//! и регистрацию портов держит у себя тот плагин, чьи это данные.
//!
//! Ядро НЕ знает, какие таблицы существуют: `Storage` — это доступ к базе, а не
//! её схема.
use diesel_async::AsyncPgConnection;
use diesel_async::pooled_connection::deadpool::Pool;

use crate::error::AppError;

/// Пул соединений Postgres (общий на все плагины: одна база — один пул).
pub type PgPool = Pool<AsyncPgConnection>;

/// Кто подключает хранилища и применяет их миграции.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageMode {
    /// Хост предоставляет общий PostgreSQL или память для разработки.
    HostManaged,
    /// Каждый плагин подключает свои хранилища и готовит их в своём формате.
    PluginManaged,
}

/// Где живут данные этого запуска.
///
/// Выбор делает хост по конфигурации; плагин лишь отвечает, чем закрыть свои
/// порты в каждом случае.
#[derive(Clone)]
pub enum Storage {
    /// Боевое хранилище. Миграции продукта уже применены хостом.
    Postgres(PgPool),
    /// In-memory (демо и тесты, один процесс). `seed_demo` — наполнить ли
    /// демо-данными: что считать демо-данными, знает сам плагин.
    Memory { seed_demo: bool },
}

crate::port!(Storage, "HostStorage");

impl Storage {
    /// Пул, если хранилище реляционное.
    pub fn pool(&self) -> Option<&PgPool> {
        match self {
            Storage::Postgres(p) => Some(p),
            Storage::Memory { .. } => None,
        }
    }

    /// Нужно ли наполнять пустое хранилище демо-данными.
    pub fn seed_demo(&self) -> bool {
        matches!(self, Storage::Memory { seed_demo: true })
    }
}

/// Ошибка инфраструктуры → ошибка приложения. Нужна всем реализациям портов,
/// поэтому живёт рядом с ручкой, а не копируется в каждый плагин.
pub fn internal<E: std::fmt::Display>(e: E) -> AppError {
    AppError::Internal(e.to_string())
}

/// Перечисление → текстовая колонка и обратно (`serde_plain`: голое значение
/// без кавычек, как оно лежит в базе — `draft`, а не `"draft"`).
pub fn enc<T: serde::Serialize>(v: &T) -> String {
    match try_enc(v) {
        Ok(text) => text,
        Err(error) => panic!("enum serialize: {error}"),
    }
}

pub fn try_enc<T: serde::Serialize>(v: &T) -> crate::error::ApiResult<String> {
    serde_plain::to_string(v).map_err(internal)
}

pub fn dec<T: serde::de::DeserializeOwned>(s: &str) -> crate::error::ApiResult<T> {
    serde_plain::from_str(s).map_err(|e| AppError::Internal(format!("decode «{s}»: {e}")))
}

/// Переводы карточки → JSONB-значение и обратно. Тип `Translations` — общий
/// (ядро), поэтому и его укладка в колонку общая: иначе каждый плагин с
/// двуязычными полями переписывал бы одно и то же.
pub fn trans_to_json(t: &crate::domain::models::Translations) -> serde_json::Value {
    serde_json::to_value(t).unwrap_or_else(|_| serde_json::json!({}))
}

pub fn json_to_trans(v: &serde_json::Value) -> crate::domain::models::Translations {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
