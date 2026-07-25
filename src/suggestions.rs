//! Подсказки значений «из жизни» за швом (фаза 6).
//!
//! Справочники показывают не только заведённые записи, но и значения, реально
//! встречающиеся в карточках (подразделения, владельцы). Откуда их брать, знает
//! владелец объектов — каталог, — а не плагин справочников. Поэтому здесь
//! контракт, а источник регистрирует продукт при старте.
//!
//! Раньше справочники ходили в порт объектов напрямую: сцепку прятал общий
//! агрегат хранилища.
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

type Values = Pin<Box<dyn Future<Output = Vec<String>> + Send>>;

/// Источник подсказок: вид значений (`department`/`owner`) → встречающиеся значения.
pub type Provider = Box<dyn Fn(&str) -> Values + Send + Sync>;

static PROVIDER: OnceLock<Provider> = OnceLock::new();

/// Зарегистрировать источник подсказок (один раз при старте).
pub fn set_provider(f: Provider) {
    let _ = PROVIDER.set(f);
}

/// Значения указанного вида, встречающиеся в данных (пусто без источника).
pub async fn used_values(kind: &str) -> Vec<String> {
    match PROVIDER.get() {
        Some(f) => f(kind).await,
        None => Vec::new(),
    }
}
