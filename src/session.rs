//! Сессионную личность устанавливает SessionLayer после проверки серверной сессии.
//!
//! Ядро задаёт контракты сессии и экстрактор текущего пользователя (`CurrentUser`).
//! Способ входа и проверку сессии реализует auth-плагин.
use std::convert::Infallible;

use axum::extract::FromRequestParts;
use axum::http::{HeaderName, request::Parts};

use crate::domain::access::AuthUser;

/// Имя cookie нашей сессии.
pub const COOKIE: &str = "session";

/// Ключ приложения для подписания промежуточных токенов.
pub trait Session: Send + Sync {
    /// Секрет подписи для продуктовых токенов (например,
    /// промежуточный pre-2FA токен плагина входа).
    fn signing_secret(&self) -> &str;

    /// Совпадает ли секрет с переданным (проверка «секрет не дефолтный» для
    /// экрана первичной настройки — само значение наружу не отдаём).
    fn is_dev_secret(&self, dev: &str) -> bool {
        self.signing_secret() == dev
    }
}

crate::port!(dyn Session, "Session");

/// Личность из проверенной сессии передаётся через [`SessionUser`].
pub trait SessionLayer: Send + Sync {
    fn wrap(&self, app: axum::Router, state: &crate::AppState) -> axum::Router;

    /// Имена cookie и заголовка для запросов из оболочки хоста.
    fn csrf_transport(&self) -> Option<(&str, &str)> {
        None
    }

    /// Дополнительные заголовки запроса, разрешаемые CORS.
    fn request_headers(&self) -> Vec<HeaderName> {
        Vec::new()
    }
}

crate::port!(dyn SessionLayer, "SessionLayer");

/// Хост регистрирует этот маркер, если подключает [`SessionLayer`] к роутеру.
pub struct SessionLayerHost;

crate::port!(SessionLayerHost, "SessionLayerHost");

/// Личность из проверенной сессии, которую middleware кладёт в extensions запроса.
#[derive(Clone)]
pub struct SessionUser(pub AuthUser);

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
pub fn bearer_token(headers: &axum::http::HeaderMap) -> Option<&str> {
    let raw = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    raw.strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(str::trim)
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

        let platform = crate::AppState::from_ref(state);
        // 1) Сессия (основной путь UI).
        if let Some(user) = parts.extensions.get::<SessionUser>() {
            return Ok(CurrentUser(user.0.clone()));
        }

        let model = platform.get::<crate::authz::RoleModel>();
        let mut user = None;
        // 2) Нет валидной сессии — пробуем API-токен `Authorization: Bearer
        //    mytask_…` (агенты/интеграции). Резолвер приносит плагин входа.
        if user.is_none()
            && let Some(tok) = bearer_token(&parts.headers)
            && tok.starts_with("mytask_")
            && let Some(resolver) = platform.get::<dyn ApiTokenResolver>()
        {
            user = resolver.resolve(tok, model.clone()).await;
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
            user = resolver.resolve(tok, model.clone()).await;
        }
        Ok(CurrentUser(user.unwrap_or_else(|| AuthUser::guest(model))))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::http::{HeaderValue, Request, header};

    use super::*;
    use crate::{AppState, authz::RoleModel, domain::access::Role, platform::Platform};

    fn auth_user(uid: &str, model: Option<Arc<RoleModel>>) -> AuthUser {
        AuthUser {
            uid: uid.into(),
            sub: uid.into(),
            name: uid.into(),
            role: Role::new("reader"),
            model,
        }
    }

    struct Tokens;

    #[async_trait::async_trait]
    impl ApiTokenResolver for Tokens {
        async fn resolve(&self, token: &str, model: Option<Arc<RoleModel>>) -> Option<AuthUser> {
            (token == "mytask_valid").then(|| auth_user("api", model))
        }
    }

    #[async_trait::async_trait]
    impl OidcTokenResolver for Tokens {
        async fn resolve(&self, token: &str, model: Option<Arc<RoleModel>>) -> Option<AuthUser> {
            (token == "external").then(|| auth_user("oidc", model))
        }
    }

    fn state() -> AppState {
        let mut platform = Platform::new();
        platform.provide::<dyn ApiTokenResolver>(Arc::new(Tokens));
        platform.provide::<dyn OidcTokenResolver>(Arc::new(Tokens));
        Arc::new(platform)
    }

    async fn extract(state: &AppState, managed: bool, bearer: Option<&'static str>) -> AuthUser {
        let (mut parts, ()) = Request::new(()).into_parts();
        parts
            .headers
            .insert(header::COOKIE, HeaderValue::from_static("session=legacy"));
        if managed {
            parts
                .extensions
                .insert(SessionUser(auth_user("managed", None)));
        }
        if let Some(bearer) = bearer {
            parts
                .headers
                .insert(header::AUTHORIZATION, HeaderValue::from_static(bearer));
        }

        match CurrentUser::from_request_parts(&mut parts, state).await {
            Ok(CurrentUser(user)) => user,
            Err(never) => match never {},
        }
    }

    #[tokio::test]
    async fn managed_session_takes_precedence_over_bearer() {
        let state = state();
        let user = extract(&state, true, Some("Bearer mytask_valid")).await;
        assert_eq!(user.uid(), "managed");
    }

    #[tokio::test]
    async fn missing_managed_session_skips_legacy_cookie() {
        let state = state();
        let guest = extract(&state, false, None).await;
        assert!(guest.is_guest());
        assert_eq!(guest.uid(), "");

        let api = extract(&state, false, Some("Bearer mytask_valid")).await;
        assert_eq!(api.uid(), "api");

        let oidc = extract(&state, false, Some("Bearer external")).await;
        assert_eq!(oidc.uid(), "oidc");
    }
}
