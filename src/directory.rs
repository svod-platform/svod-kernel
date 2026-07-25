//! Справочник людей за швом (фаза 6).
//!
//! Плагинам нужно знать «есть ли такой пользователь» и «как его зовут» — например,
//! каталогу при выдаче персонального доступа. Откуда берутся люди, знает только
//! продукт: встроенные учётки, локальные пользователи из БД, директория MDM.
//! Поэтому здесь лишь МИНИМАЛЬНЫЙ контракт, а источник регистрирует хост при
//! старте ([`set_provider`]). Не зарегистрирован — справочник пуст.
//!
//! Провайдер асинхронный: источники ходят в БД. Раньше шов был синхронным, и
//! каталогу приходилось лезть в порт учёток напрямую — сцепка, которую прятал
//! общий агрегат хранилища.
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

/// Запись справочника: логин и отображаемое имя.
#[derive(Clone, Debug)]
pub struct DirectoryEntry {
    pub username: String,
    pub name: String,
    /// Адрес почты, если известен: нужен рассылке уведомлений и проверке SMTP.
    pub email: Option<String>,
    /// Роль (идентификатор из модели проекта): по ней адресуются уведомления.
    pub role: String,
}

type Entries = Pin<Box<dyn Future<Output = Vec<DirectoryEntry>> + Send>>;

/// Источник справочника, регистрируемый продуктом.
pub type Provider = Box<dyn Fn() -> Entries + Send + Sync>;

static PROVIDER: OnceLock<Provider> = OnceLock::new();

/// Зарегистрировать источник справочника (один раз при старте).
pub fn set_provider(f: Provider) {
    let _ = PROVIDER.set(f);
}

/// Все известные учётки (пусто, если источник не зарегистрирован).
pub async fn entries() -> Vec<DirectoryEntry> {
    match PROVIDER.get() {
        Some(f) => f().await,
        None => Vec::new(),
    }
}

/// Отображаемое имя по логину; если не найден — сам логин.
pub async fn name_of(username: &str) -> String {
    entries()
        .await
        .into_iter()
        .find(|u| u.username == username)
        .map(|u| u.name)
        .unwrap_or_else(|| username.to_string())
}

/// Есть ли такая учётка в справочнике.
pub async fn contains(username: &str) -> bool {
    entries().await.iter().any(|u| u.username == username)
}

/// Адрес почты по логину, если известен.
pub async fn email_of(username: &str) -> Option<String> {
    entries()
        .await
        .into_iter()
        .find(|u| u.username == username)
        .and_then(|u| u.email)
}
