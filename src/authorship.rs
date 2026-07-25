//! Переназначение авторства за швом (фаза 6).
//!
//! Админ переименовывает учётку — записи, где этот логин указан автором, должны
//! поехать за ним. Но ГДЕ лежат такие записи, знает не аутентификация, а тот
//! плагин, который владеет объектами (у реестра ИИ — каталог). Поэтому здесь
//! контракт, а реализацию регистрирует продукт при старте.
//!
//! Раньше плагин учёток дёргал порт каталога напрямую: сцепку прятал общий
//! агрегат хранилища.
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

type Count = Pin<Box<dyn Future<Output = usize> + Send>>;

/// Перенос авторства: (старый логин, новый логин) → сколько записей затронуто.
pub type Reassigner = Box<dyn Fn(String, String) -> Count + Send + Sync>;

static REASSIGNER: OnceLock<Reassigner> = OnceLock::new();

/// Зарегистрировать перенос авторства (один раз при старте).
pub fn set_reassigner(f: Reassigner) {
    let _ = REASSIGNER.set(f);
}

/// Перенести авторство. Без зарегистрированной реализации — ноль записей.
pub async fn reassign(from: &str, to: &str) -> usize {
    match REASSIGNER.get() {
        Some(f) => f(from.to_string(), to.to_string()).await,
        None => 0,
    }
}
