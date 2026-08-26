//! Сессионная аутентификация: JWT в httpOnly-cookie `session`.
//!
//! Ядро отвечает за секрет подписи, кодирование/декодирование токена и экстрактор
//! текущего пользователя (`CurrentUser`) — этим пользуются и продукт, и плагины.
//! Способы ВХОДА (локальный логин, OIDC, TOTP) и справочник аккаунтов остаются в
//! продукте (`api::auth`) — они кладут личность в cookie через `encode_session`.
use std::convert::Infallible;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum_extra::extract::cookie::CookieJar;

use crate::domain::access::{AuthUser, Role};

/// Имя cookie нашей сессии.
pub const COOKIE: &str = "session";

/// Механизм сессии приложения: подпись и разбор cookie-токена.
///
/// Ядро описывает контракт (кто такой пользователь и как достать его из
/// запроса), но не формат токена: JWT — одна из реализаций, её приносит плагин
/// входа. Раньше подпись лежала прямо здесь, и `jsonwebtoken` компилировался в
/// любом проекте платформы, даже там, где сессии устроены иначе.
pub trait Session: Send + Sync {
    /// Подписать сессионный токен для личности. `uid` — стабильный идентификатор
    /// актора (см. [`AuthUser::uid`]); `sub` — логин.
    fn encode(&self, uid: &str, sub: &str, name: &str, role: Role) -> String;

    /// Разобрать токен в личность. `model` — модель ролей приложения: она
    /// попадает в личность, чтобы проверки прав не спрашивали её у процесса.
    fn decode(
        &self,
        token: &str,
        model: Option<std::sync::Arc<crate::authz::RoleModel>>,
    ) -> Option<AuthUser>;

    /// Секрет подписи — для продуктовых токенов на том же ключе (например,
    /// промежуточный pre-2FA токен плагина входа).
    fn signing_secret(&self) -> &str;

    /// Совпадает ли секрет с переданным (проверка «секрет не дефолтный» для
    /// экрана первичной настройки — само значение наружу не отдаём).
    fn is_dev_secret(&self, dev: &str) -> bool {
        self.signing_secret() == dev
    }
}

crate::port!(dyn Session, "Session");

/// Резолвер долгоживущих API-токенов (`mytask_*`). Плагин входа хранит токены
/// (SHA-256) и по предъявленному plaintext возвращает личность. Ядро не знает,
/// где они лежат — только контракт. Служба отсутствует в реестре → bearer-
/// аутентификация просто выключена (остаётся только cookie-сессия).
#[async_trait::async_trait]
pub trait ApiTokenResolver: Send + Sync {
    /// Разобрать plaintext-токен в личность. `model` — модель ролей приложения
    /// (попадает в личность). `None` — токен неизвестен/отозван/просрочен.
    async fn resolve(
        &self,
        plaintext: &str,
        model: Option<std::sync::Arc<crate::authz::RoleModel>>,
    ) -> Option<AuthUser>;
}

crate::port!(dyn ApiTokenResolver, "ApiTokenResolver");

/// Разбор Bearer-токена от внешнего провайдера входа (OIDC/Keycloak) в личность.
///
/// Зачем отдельный порт, а не расширение [`ApiTokenResolver`]. Это разные вещи
/// по своей природе: API-токен выпускаем мы и храним у себя, его можно отозвать
/// одной строкой в базе; токен OIDC выпускает чужой сервер, и проверяется он
/// подписью, сроком и издателем. Смешивать их в одном резолвере значит
/// однажды перепутать, кто кому доверяет.
#[async_trait::async_trait]
pub trait OidcTokenResolver: Send + Sync {
    /// Проверить токен и вернуть личность. `None` — подпись не сошлась, срок
    /// вышел, издатель чужой ЛИБО такого человека нет в наших учётках.
    ///
    /// Последнее — намеренно: провайдер может выдать токен кому угодно из
    /// своего каталога, а у нас работают девять человек. Незнакомец с
    /// технически валидным токеном должен остаться гостем.
    async fn resolve(
        &self,
        bearer: &str,
        model: Option<std::sync::Arc<crate::authz::RoleModel>>,
    ) -> Option<AuthUser>;
}

crate::port!(dyn OidcTokenResolver, "OidcTokenResolver");

/// Bearer-токен из заголовка `Authorization` (без префикса `Bearer `). None —
/// заголовка нет или он не Bearer.
fn bearer_token(headers: &axum::http::HeaderMap) -> Option<String> {
    let raw = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    raw.strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// Текущий пользователь из cookie-сессии или API-токена (`Authorization: Bearer
/// mytask_…`). Нет валидной сессии/токена → гость (читатель публичных сведений).
pub struct CurrentUser(pub AuthUser);

impl<S> FromRequestParts<S> for CurrentUser
where
    S: Send + Sync,
    crate::AppState: axum::extract::FromRef<S>,
{
    type Rejection = Infallible;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        use axum::extract::FromRef;

        // Модель ролей берём из реестра служб ЭТОГО приложения: раньше она
        // бралась из глобала, и права зависели от того, какой продукт стартовал
        // в процессе первым.
        let platform = crate::AppState::from_ref(state);
        let model = platform.get::<crate::authz::RoleModel>();
        let jar = CookieJar::from_headers(&parts.headers);
        // 1) Cookie-сессия (основной путь UI).
        let mut user = platform.get::<dyn Session>().and_then(|session| {
            jar.get(COOKIE)
                .and_then(|c| session.decode(c.value(), model.clone()))
        });
        // 2) Нет валидной сессии — пробуем API-токен `Authorization: Bearer
        //    mytask_…` (агенты/интеграции). Резолвер приносит плагин входа.
        if user.is_none()
            && let Some(tok) = bearer_token(&parts.headers)
            && tok.starts_with("mytask_")
            && let Some(resolver) = platform.get::<dyn ApiTokenResolver>()
        {
            user = resolver.resolve(&tok, model.clone()).await;
        }
        // 3) Токен не наш по виду — возможно, это Bearer от провайдера входа
        //    (ChatGPT и прочие клиенты OAuth ходят именно так). Проверяет его
        //    плагин входа: подпись по JWKS, издатель, срок, и обязательно —
        //    что такой человек у нас есть.
        if user.is_none()
            && let Some(tok) = bearer_token(&parts.headers)
            && !tok.starts_with("mytask_")
            && let Some(resolver) = platform.get::<dyn OidcTokenResolver>()
        {
            user = resolver.resolve(&tok, model.clone()).await;
        }
        Ok(CurrentUser(user.unwrap_or_else(|| AuthUser::guest(model))))
    }
}
