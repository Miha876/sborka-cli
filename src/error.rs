use std::fmt;

use crate::i18n::Lang;

/// Friendly, localized error type for sborka-cli.
#[derive(Debug)]
pub enum SborkaError {
    NotARepository,
    AlreadyInitialized,
    CommitNotFound(String),
    AmbiguousCommit(String),
    NoCommitsYet,
    UnsavedChanges,
    NotLoggedIn,
    InvalidUrl(String),
    EmptyToken,
    EmptyMessage,
    MissingObject(String),
    HttpFailed(String),
    AuthFailed(String),
    UpdateFailed(String),
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl SborkaError {
    pub fn localized(&self, lang: Lang) -> String {
        match self {
            Self::NotARepository => lang
                .t(
                    "Папка не является проектом СБОРКИ (не найдена папка .sborka).\nПодсказка: выполни `sborka init`, чтобы начать отслеживать проект.",
                    "This directory is not a SBORKA project (.sborka folder not found).\nHint: run `sborka init` to start tracking this project.",
                )
                .to_string(),
            Self::AlreadyInitialized => lang
                .t(
                    "Проект СБОРКИ уже инициализирован в этой папке (.sborka уже существует).",
                    "A SBORKA project is already initialized in this directory (.sborka already exists).",
                )
                .to_string(),
            Self::CommitNotFound(hash) => match lang {
                Lang::Ru => format!(
                    "Коммит `{hash}` не найден.\nПодсказка: посмотри список доступных коммитов командой `sborka log`."
                ),
                Lang::En => format!(
                    "Commit `{hash}` not found.\nHint: view available commits with `sborka log`."
                ),
            },
            Self::AmbiguousCommit(prefix) => match lang {
                Lang::Ru => format!(
                    "Префикс `{prefix}` подходит сразу к нескольким коммитам. Укажи больше символов хэша."
                ),
                Lang::En => format!(
                    "Prefix `{prefix}` matches multiple commits. Please provide more characters of the hash."
                ),
            },
            Self::NoCommitsYet => lang
                .t(
                    "В проекте пока нет ни одного коммита.\nПодсказка: сделай первый снимок командой `sborka commit -m \"Первый коммит\"`.",
                    "There are no commits in this project yet.\nHint: create your first snapshot with `sborka commit -m \"Initial commit\"`.",
                )
                .to_string(),
            Self::UnsavedChanges => lang
                .t(
                    "В рабочей папке есть несохранённые изменения — откат отменён, чтобы ты не потерял работу.\nПодсказка: сохрани изменения через `sborka commit -m \"...\"` или добавь флаг `--force`.",
                    "You have unsaved changes in your working directory — restore cancelled so you don't lose your work.\nHint: save your work with `sborka commit -m \"...\"` or pass `--force`.",
                )
                .to_string(),
            Self::NotLoggedIn => lang
                .t(
                    "Синхронизация ещё не настроена.\nПодсказка: выполни `sborka login` (или `sborka login --token <токен>`).",
                    "Sync is not configured yet.\nHint: run `sborka login` (or `sborka login --token <token>`).",
                )
                .to_string(),
            Self::InvalidUrl(url) => match lang {
                Lang::Ru => format!(
                    "Некорректный адрес сервера: `{url}`. Адрес должен начинаться с `http://` или `https://`."
                ),
                Lang::En => format!(
                    "Invalid server URL: `{url}`. URL must start with `http://` or `https://`."
                ),
            },
            Self::EmptyToken => lang
                .t(
                    "Токен не может быть пустым.",
                    "Token cannot be empty.",
                )
                .to_string(),
            Self::EmptyMessage => lang
                .t(
                    "Сообщение коммита не может быть пустым. Опиши коротко, что ты сделал.",
                    "Commit message cannot be empty. Briefly describe what you changed.",
                )
                .to_string(),
            Self::MissingObject(hash) => match lang {
                Lang::Ru => format!(
                    "Объект хранилища `{hash}` повреждён или отсутствует в `.sborka/objects/`."
                ),
                Lang::En => format!(
                    "Storage object `{hash}` is missing or corrupted in `.sborka/objects/`."
                ),
            },
            Self::HttpFailed(details) => match lang {
                Lang::Ru => format!("Не удалось отправить коммит на сервер: {details}"),
                Lang::En => format!("Failed to push commit to server: {details}"),
            },
            Self::AuthFailed(details) => match lang {
                Lang::Ru => format!("Ошибка авторизации: {details}"),
                Lang::En => format!("Authentication failed: {details}"),
            },
            Self::UpdateFailed(details) => match lang {
                Lang::Ru => format!("Не удалось обновить sborka: {details}"),
                Lang::En => format!("Failed to update sborka: {details}"),
            },
            Self::Io(err) => match lang {
                Lang::Ru => format!("Ошибка работы с файлами: {err}"),
                Lang::En => format!("File I/O error: {err}"),
            },
            Self::Json(err) => match lang {
                Lang::Ru => format!("Ошибка чтения данных проекта (JSON): {err}"),
                Lang::En => format!("Project data (JSON) error: {err}"),
            },
        }
    }
}

impl fmt::Display for SborkaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.localized(Lang::Ru))
    }
}

impl std::error::Error for SborkaError {}

impl From<std::io::Error> for SborkaError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for SborkaError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

pub type Result<T> = std::result::Result<T, SborkaError>;
