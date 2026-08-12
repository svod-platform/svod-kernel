//! Ошибки API и их представление в HTTP-ответах.
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("не найдено")]
    NotFound,
    #[error("требуется вход")]
    Unauthorized,
    #[error("недостаточно прав для действия")]
    Forbidden,
    #[error("{0}")]
    BadRequest(String),
    /// Неверный запрос с технической подробностью: понятная фраза человеку,
    /// исходный текст — тому, кто пишет клиент. Так отвечают экстракторы
    /// (см. `crate::extract`): их собственный отказ служебен и по-английски.
    #[error("{0}")]
    BadRequestWithDetails(String, Vec<String>),
    #[error("{0}")]
    Conflict(String),
    /// Ошибка обращения к внешнему сервису (например, SMTP).
    #[error("{0}")]
    BadGateway(String),
    /// Серверная валидация обязательных полей не пройдена.
    #[error("не заполнены обязательные поля")]
    Validation(Vec<String>),
    /// Возможность в этой установке не настроена — например, поиск без
    /// поискового движка. Это не поломка: система работает, просто часть её
    /// выключена настройкой. Прежде такой отказ отдавали как внутреннюю
    /// ошибку, и пользователь видел «Внутренняя ошибка сервера» там, где
    /// правильный ответ — «поиск не настроен».
    #[error("{0}")]
    NotConfigured(String),
    #[error("внутренняя ошибка: {0}")]
    Internal(String),
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Vec<String>>,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            AppError::NotFound => (
                StatusCode::NOT_FOUND,
                ErrorBody {
                    error: "Объект не найден".into(),
                    details: None,
                },
            ),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                ErrorBody {
                    error: "Требуется вход".into(),
                    details: None,
                },
            ),
            AppError::Forbidden => (
                StatusCode::FORBIDDEN,
                ErrorBody {
                    error: self.to_string(),
                    details: None,
                },
            ),
            AppError::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::BadRequestWithDetails(msg, details) => (
                StatusCode::BAD_REQUEST,
                ErrorBody {
                    error: msg,
                    details: Some(details),
                },
            ),
            AppError::Conflict(msg) => (
                StatusCode::CONFLICT,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::NotConfigured(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::BadGateway(msg) => (
                StatusCode::BAD_GATEWAY,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::Validation(fields) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorBody {
                    error: "Не заполнены обязательные поля".into(),
                    details: Some(fields),
                },
            ),
            AppError::Internal(msg) => {
                tracing::error!("internal error: {msg}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorBody {
                        error: "Внутренняя ошибка сервера".into(),
                        details: None,
                    },
                )
            }
        };
        (status, Json(body)).into_response()
    }
}

pub type ApiResult<T> = Result<T, AppError>;
