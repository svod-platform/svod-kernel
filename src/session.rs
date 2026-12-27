//! SessionLayer sets the session identity after validating the server-side session.
//!
//! The core defines the session contracts and the current-user extractor (`CurrentUser`). The auth
//! plugin implements sign-in and session validation.
use std::convert::Infallible;

use axum::extract::FromRequestParts;
use axum::http::{HeaderName, request::Parts};

use crate::domain::access::AuthUser;

/// Our session cookie name.
pub const COOKIE: &str = "session";

/// Application key for signing intermediate tokens.
pub trait Session: Send + Sync {
    /// Signing secret for application tokens (for example, the auth plugin's intermediate pre-2FA
    /// token).
    fn signing_secret(&self) -> &str;

    /// Whether the secret matches the provided value (used to check that the secret is not the
    /// default on the initial setup screen; the value itself is not exposed).
    fn is_dev_secret(&self, dev: &str) -> bool {
        self.signing_secret() == dev
    }
}

crate::port!(dyn Session, "Session");

/// Identity from the validated session, passed through [`SessionUser`].
pub trait SessionLayer: Send + Sync {
    fn wrap(&self, app: axum::Router, state: &crate::AppState) -> axum::Router;

    /// Cookie and header names for requests from the host shell.
    fn csrf_transport(&self) -> Option<(&str, &str)> {
        None
    }

    /// Additional request headers allowed by CORS.
    fn request_headers(&self) -> Vec<HeaderName> {
        Vec::new()
    }
}

crate::port!(dyn SessionLayer, "SessionLayer");

/// The host registers this marker when attaching [`SessionLayer`] to the router.
pub struct SessionLayerHost;

crate::port!(SessionLayerHost, "SessionLayerHost");

/// Identity from the validated session, which the middleware places in the request extensions.
#[derive(Clone)]
pub struct SessionUser(pub AuthUser);

/// Resolver for long-lived API tokens (`svod_*`). The auth plugin stores tokens (SHA-256) and
/// returns an identity for a presented plaintext token. The core does not know where they are
/// stored — only the contract. If the service is absent from the registry, Bearer authentication is
/// simply disabled (cookie sessions remain available).
#[async_trait::async_trait]
pub trait ApiTokenResolver: Send + Sync {
    /// Resolve a plaintext token to an identity. `model` is the application's role model (included
    /// in the identity). `None` means the token is unknown, revoked, or expired.
    async fn resolve(
        &self,
        plaintext: &str,
        model: Option<std::sync::Arc<crate::authz::RoleModel>>,
    ) -> Option<AuthUser>;
}

crate::port!(dyn ApiTokenResolver, "ApiTokenResolver");

/// Resolve a Bearer token from an external identity provider (OIDC/Keycloak) to an identity.
///
/// Why use a separate port instead of extending [`ApiTokenResolver`]? These are fundamentally
/// different: we issue API tokens and store them ourselves; a token can be revoked with one
/// database row. OIDC tokens are issued by an external server and validated by signature, expiry,
/// and issuer. Combining them in one resolver could eventually lead to confusion about who trusts
/// whom.
#[async_trait::async_trait]
pub trait OidcTokenResolver: Send + Sync {
    /// Validate a token and return an identity. `None` means the signature is invalid, the token
    /// has expired, the issuer is foreign, OR the person has no account in our system.
    ///
    /// The last case is intentional: a provider can issue a token to anyone in its directory, while
    /// we have nine employees. A stranger with a technically valid token must remain a guest.
    async fn resolve(
        &self,
        bearer: &str,
        model: Option<std::sync::Arc<crate::authz::RoleModel>>,
    ) -> Option<AuthUser>;
}

crate::port!(dyn OidcTokenResolver, "OidcTokenResolver");

pub const API_TOKEN_PREFIX: &str = "svod_";

/// Recognize previously issued opaque tokens without sending them to an OIDC provider.
pub fn is_api_token(token: &str) -> bool {
    token.starts_with(API_TOKEN_PREFIX) || token.starts_with("mytask_")
}

/// Bearer token from the `Authorization` header (without the `Bearer ` prefix). None if the header
/// is missing or is not Bearer.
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

/// Current user from a cookie session or API token (`Authorization: Bearer svod_…`). No valid
/// session or token means guest (can read public information).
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
        // 1) Session (the primary UI path).
        if let Some(user) = parts.extensions.get::<SessionUser>() {
            return Ok(CurrentUser(user.0.clone()));
        }

        let model = platform.get::<crate::authz::RoleModel>();
        let mut user = None;
        // 2) Without a valid session, try the API token.
        //    The authentication plugin provides the resolver.
        if user.is_none()
            && let Some(tok) = bearer_token(&parts.headers)
            && is_api_token(tok)
            && let Some(resolver) = platform.get::<dyn ApiTokenResolver>()
        {
            user = resolver.resolve(tok, model.clone()).await;
        }
        // 3) The auth plugin validates the external provider's Bearer token.
        //    It also links the token to an active account.
        if user.is_none()
            && let Some(tok) = bearer_token(&parts.headers)
            && !is_api_token(tok)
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
            matches!(token, "svod_valid" | "mytask_valid").then(|| auth_user("api", model))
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
        let user = extract(&state, true, Some("Bearer svod_valid")).await;
        assert_eq!(user.uid(), "managed");
    }

    #[tokio::test]
    async fn missing_managed_session_skips_legacy_cookie() {
        let state = state();
        let guest = extract(&state, false, None).await;
        assert!(guest.is_guest());
        assert_eq!(guest.uid(), "");

        for header in ["Bearer svod_valid", "Bearer mytask_valid"] {
            let api = extract(&state, false, Some(header)).await;
            assert_eq!(api.uid(), "api");
        }

        let oidc = extract(&state, false, Some("Bearer external")).await;
        assert_eq!(oidc.uid(), "oidc");
    }
}
