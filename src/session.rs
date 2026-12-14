//! Сессионная аутентификация: управляемая сессия или JWT в httpOnly-cookie `session`.
//!
//! Ядро задаёт контракты сессии и экстрактор текущего пользователя (`CurrentUser`).
//! Способ входа и проверку сессии реализует auth-плагин.
use std::{borrow::Cow, convert::Infallible};

use axum::extract::FromRequestParts;
use axum::http::{HeaderMap, HeaderName, request::Parts};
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

/// Необязательный слой управляемых сессий. Его наличие отключает разбор JWT-cookie
/// в экстракторе: личность из проверенной сессии передаётся через [`SessionUser`].
pub trait SessionLayer: Send + Sync {
    fn wrap(&self, app: axum::Router, state: &crate::AppState) -> axum::Router;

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

/// Личность только из сессии, без проверки Bearer. В управляемом режиме
/// отсутствие [`SessionUser`] никогда не приводит к разбору legacy cookie.
pub fn session_user<'a>(
    state: &crate::AppState,
    headers: &HeaderMap,
    managed: Option<&'a SessionUser>,
) -> Option<Cow<'a, AuthUser>> {
    if state.get::<dyn SessionLayer>().is_some() {
        return managed.map(|user| Cow::Borrowed(&user.0));
    }

    let session = state.get::<dyn Session>()?;
    let jar = CookieJar::from_headers(headers);
    let cookie = jar.get(COOKIE)?;
    session
        .decode(cookie.value(), state.get::<crate::authz::RoleModel>())
        .map(Cow::Owned)
}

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
        if let Some(user) = session_user(
            &platform,
            &parts.headers,
            parts.extensions.get::<SessionUser>(),
        ) {
            return Ok(CurrentUser(user.into_owned()));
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
    use crate::{AppState, authz::RoleModel, platform::Platform};

    struct LegacySession;

    fn auth_user(uid: &str, model: Option<Arc<RoleModel>>) -> AuthUser {
        AuthUser {
            uid: uid.into(),
            sub: uid.into(),
            name: uid.into(),
            role: Role::new("reader"),
            model,
        }
    }

    impl Session for LegacySession {
        fn encode(&self, _: &str, _: &str, _: &str, _: Role) -> String {
            "legacy".into()
        }

        fn decode(&self, token: &str, model: Option<Arc<RoleModel>>) -> Option<AuthUser> {
            (token == "legacy").then(|| auth_user("legacy", model))
        }

        fn signing_secret(&self) -> &str {
            "test"
        }
    }

    struct ManagedLayer;

    impl SessionLayer for ManagedLayer {
        fn wrap(&self, app: axum::Router, _: &AppState) -> axum::Router {
            app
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

    fn state(managed: bool) -> AppState {
        let mut platform = Platform::new();
        platform.provide::<dyn Session>(Arc::new(LegacySession));
        platform.provide::<dyn ApiTokenResolver>(Arc::new(Tokens));
        platform.provide::<dyn OidcTokenResolver>(Arc::new(Tokens));
        if managed {
            platform.provide::<dyn SessionLayer>(Arc::new(ManagedLayer));
        }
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
    async fn legacy_cookie_takes_precedence_without_session_layer() {
        let state = state(false);
        let user = extract(&state, true, Some("Bearer mytask_valid")).await;
        assert_eq!(user.uid(), "legacy");
    }

    #[tokio::test]
    async fn managed_session_takes_precedence_over_bearer() {
        let state = state(true);
        let user = extract(&state, true, Some("Bearer mytask_valid")).await;
        assert_eq!(user.uid(), "managed");
    }

    #[tokio::test]
    async fn missing_managed_session_skips_legacy_cookie() {
        let state = state(true);
        let guest = extract(&state, false, None).await;
        assert!(guest.is_guest());
        assert_eq!(guest.uid(), "");

        let api = extract(&state, false, Some("Bearer mytask_valid")).await;
        assert_eq!(api.uid(), "api");

        let oidc = extract(&state, false, Some("Bearer external")).await;
        assert_eq!(oidc.uid(), "oidc");
    }
}
