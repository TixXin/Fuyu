//! The codes of a [`Failure`](fuyu_api::Failure) of `ai/v1` and `translator/v1`. The message that
//! comes along is already in the user's language and never holds a key.

/// There is no text.
pub const EMPTY: &str = "translation.empty";
/// The text is longer than the contract allows.
pub const TOO_LONG: &str = "translation.tooLong";
/// The direction is not one of the known pairs.
pub const DIRECTION: &str = "translation.direction";
/// The instruction of a custom task is empty or too long.
pub const PROMPT: &str = "translation.prompt";
/// No key is saved for the service.
pub const NO_KEY: &str = "translation.noKey";
/// No address is saved for the custom service.
pub const NO_ADDRESS: &str = "translation.noAddress";
/// No model is named and the service has no default.
pub const NO_MODEL: &str = "translation.noModel";
/// The name of the model is too long.
pub const MODEL_LONG: &str = "translation.modelLong";
/// The address was changed after the key was saved: the key has to be typed again.
pub const KEY_ADDRESS_CHANGED: &str = "translation.keyAddressChanged";
/// The key was saved before addresses were remembered: the user has to say which address it is for.
pub const KEY_ADDRESS_UNKNOWN: &str = "translation.keyAddressUnknown";
/// The address is empty.
pub const URL_EMPTY: &str = "translation.urlEmpty";
/// The address is too long.
pub const URL_LONG: &str = "translation.urlLong";
/// The address is not a full one.
pub const URL_FULL: &str = "translation.urlFull";
/// The address holds a name or a password.
pub const URL_CREDENTIALS: &str = "translation.urlCredentials";
/// Only addresses on this computer may use `http`.
pub const URL_SCHEME: &str = "translation.urlScheme";
/// The address holds a query or a fragment.
pub const URL_QUERY: &str = "translation.urlQuery";
/// The service refused the key.
pub const KEY_REJECTED: &str = "translation.keyRejected";
/// Too many requests, or no credit left.
pub const RATE_LIMITED: &str = "translation.rateLimited";
/// The service finds the text too long for the model.
pub const INPUT_TOO_LONG: &str = "translation.inputTooLong";
/// The service has trouble of its own.
pub const SERVICE_DOWN: &str = "translation.serviceDown";
/// The service refused for a reason of its own; the message says which.
pub const REFUSED: &str = "translation.refused";
/// The service answered with a status that says nothing more.
pub const STATUS: &str = "translation.status";
/// The answer came back empty.
pub const NO_RESULT: &str = "translation.noResult";
/// The answer reached the length limit of the model, or ended too early.
pub const CUT_OFF: &str = "translation.cutOff";
/// The model stopped for another reason, such as a content filter.
pub const UNFINISHED: &str = "translation.unfinished";
/// An engine of another plugin could not do it.
pub const ENGINE_FAILED: &str = "translation.engineFailed";
/// The engine is not there: its plugin is off, or it was never added.
pub const ENGINE_GONE: &str = "translation.engineGone";
/// The id of an engine is built in or belongs to another plugin.
pub const ENGINE_TAKEN: &str = "translation.engineTaken";
/// There is no question.
pub const ASK_EMPTY: &str = "ai.empty";
/// The messages are out of order or too many.
pub const ASK_MESSAGES: &str = "ai.messages";
/// The conversation is longer than the contract allows.
pub const ASK_TOO_LONG: &str = "ai.tooLong";
/// A picture is missing, too large, or one too many.
pub const ASK_PICTURE: &str = "ai.image";
/// The model said nothing.
pub const NO_ANSWER: &str = "ai.noAnswer";
/// The answer reached the length limit of the model, or ended too early.
pub const ASK_CUT_OFF: &str = "ai.cutOff";
/// The service could not be reached.
pub const UNREACHABLE: &str = "net.unreachable";
/// The service took too long.
pub const NET_TIMEOUT: &str = "net.timeout";
/// The connection broke halfway.
pub const INTERRUPTED: &str = "net.interrupted";
/// The answer made no sense.
pub const UNREADABLE: &str = "net.unreadable";

/// The kinds of failure most callers tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// The user has to set something up first, or type the key again: offer the way to the settings.
    Setup,
    /// There is nothing to work on.
    Empty,
    /// The caller asked for something that cannot be: too long, out of order, an unknown direction.
    Caller,
    /// The chosen service cannot do this at all.
    Unsupported,
    /// The service or the network failed; trying again may help.
    Service,
    Unknown,
}

/// What kind of failure a code is. Codes this version does not know are [`Kind::Service`].
pub fn kind(code: &str) -> Kind {
    match code {
        NO_KEY | NO_ADDRESS | NO_MODEL | KEY_ADDRESS_CHANGED | KEY_REJECTED | MODEL_LONG => Kind::Setup,
        KEY_ADDRESS_UNKNOWN | URL_EMPTY | URL_LONG | URL_FULL | URL_CREDENTIALS | URL_SCHEME | URL_QUERY => Kind::Setup,
        EMPTY | ASK_EMPTY => Kind::Empty,
        TOO_LONG | DIRECTION | PROMPT | ASK_MESSAGES | ASK_TOO_LONG | ASK_PICTURE => Kind::Caller,
        fuyu_api::Failure::BAD_PARAMS => Kind::Caller,
        fuyu_api::Failure::UNSUPPORTED | fuyu_api::Failure::NO_METHOD | ENGINE_GONE => Kind::Unsupported,
        _ => Kind::Service,
    }
}
