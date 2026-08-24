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

/// Запись справочника: логин и отображаемое имя.
#[derive(Clone, Debug)]
pub struct DirectoryEntry {
    /// Стабильный идентификатор личности (см. [`crate::domain::access::AuthUser::uid`]):
    /// по нему плагины резолвят актора домена в логин/ФИО для отображения. Наружу
    /// (в HTTP-ответах учёток) не отдаётся.
    pub uid: String,
    pub username: String,
    pub name: String,
    /// Адрес почты, если известен: нужен рассылке уведомлений и проверке SMTP.
    pub email: Option<String>,
    /// Роль (идентификатор из модели проекта): по ней адресуются уведомления.
    pub role: String,
    /// Аватар (ключ/URL картинки в общем хранилище), если задан. По нему плагины
    /// показывают лицо актора рядом с именем. None — рисуются инициалы.
    pub avatar_url: Option<String>,
    /// Часовой пояс (IANA, напр. `Europe/Moscow`), если человек его задал.
    ///
    /// Нужен фоновым работам, у которых нет ни запроса, ни браузера: они
    /// считают КАЛЕНДАРНЫЕ сутки («срок завтра»), а календарь у каждого свой.
    /// None — считаем по умолчанию сервера.
    pub timezone: Option<String>,
}

/// Справочник людей: кто вообще известен установке.
///
/// Контракт ядра, источник — плагин (у нас учётки: встроенные аккаунты ∪
/// локальные пользователи ∪ директория MDM). Раньше провайдер лежал в
/// глобальном `OnceLock`: второе приложение в процессе молча перетирало
/// справочник первого, а `entries()` из любой точки кода отдавал чужие данные.
#[async_trait::async_trait]
pub trait Directory: Send + Sync {
    /// Все известные учётки.
    async fn entries(&self) -> Vec<DirectoryEntry>;

    /// Отображаемое имя по логину; если не найден — сам логин.
    async fn name_of(&self, username: &str) -> String {
        self.entries()
            .await
            .into_iter()
            .find(|u| u.username == username)
            .map(|u| u.name)
            .unwrap_or_else(|| username.to_string())
    }

    /// Есть ли такая учётка в справочнике.
    async fn contains(&self, username: &str) -> bool {
        self.entries().await.iter().any(|u| u.username == username)
    }

    /// Запись справочника по стабильному `uid` (актору домена), если известна.
    async fn entry_by_uid(&self, uid: &str) -> Option<DirectoryEntry> {
        if uid.is_empty() {
            return None;
        }
        self.entries().await.into_iter().find(|u| u.uid == uid)
    }

    /// Логин по стабильному `uid` (актору домена): для резолва uid→username при
    /// отображении. `None`, если такого актора нет в справочнике.
    async fn username_of_uid(&self, uid: &str) -> Option<String> {
        self.entry_by_uid(uid).await.map(|u| u.username)
    }

    /// Адрес почты по логину, если известен.
    async fn email_of(&self, username: &str) -> Option<String> {
        self.entries()
            .await
            .into_iter()
            .find(|u| u.username == username)
            .and_then(|u| u.email)
    }
}

/// Справочник приложения (пустой, если источник не зарегистрирован).
///
/// Удобство для мест, где справочник опционален: код не обязан знать, есть ли
/// в этой сборке плагин учёток.
pub async fn entries_of(p: &crate::AppState) -> Vec<DirectoryEntry> {
    match p.get::<dyn Directory>() {
        Some(d) => d.entries().await,
        None => Vec::new(),
    }
}

pub async fn name_of(p: &crate::AppState, username: &str) -> String {
    match p.get::<dyn Directory>() {
        Some(d) => d.name_of(username).await,
        None => username.to_string(),
    }
}

pub async fn contains(p: &crate::AppState, username: &str) -> bool {
    match p.get::<dyn Directory>() {
        Some(d) => d.contains(username).await,
        None => false,
    }
}

pub async fn email_of(p: &crate::AppState, username: &str) -> Option<String> {
    match p.get::<dyn Directory>() {
        Some(d) => d.email_of(username).await,
        None => None,
    }
}

/// Логин по стабильному `uid` (актору домена), если источник зарегистрирован.
pub async fn username_of_uid(p: &crate::AppState, uid: &str) -> Option<String> {
    match p.get::<dyn Directory>() {
        Some(d) => d.username_of_uid(uid).await,
        None => None,
    }
}

crate::port!(dyn Directory, "Directory");
